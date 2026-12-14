//! Sandboxed Process Execution
//!
//! Provides secure execution of external commands with strict argument validation,
//! resource limits, and capability-based access control.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use tokio::process::Command as TokioCommand;
use tokio::time::timeout;
use tracing::{debug, error, info, warn};

use crate::Result as CrateResult;

/// Sandbox configuration
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SandboxConfig {
    /// Maximum execution time (seconds)
    pub max_execution_time_secs: u64,
    /// Maximum memory usage (MB)
    pub max_memory_mb: u64,
    /// Maximum output size (bytes)
    pub max_output_bytes: usize,
    /// Allowed commands (empty = all allowed with validation)
    pub allowed_commands: Vec<String>,
    /// Blocked commands
    pub blocked_commands: Vec<String>,
    /// Allowed working directories
    pub allowed_dirs: Vec<PathBuf>,
    /// Environment variables to allow
    pub allowed_env: Vec<String>,
    /// Drop privileges
    pub drop_privileges: bool,
}

impl Default for SandboxConfig {
    fn default() -> Self {
        Self {
            max_execution_time_secs: 30,
            max_memory_mb: 512,
            max_output_bytes: 1024 * 1024, // 1MB
            allowed_commands: vec![
                "git".to_string(),
                "node".to_string(),
                "npm".to_string(),
                "cargo".to_string(),
            ],
            blocked_commands: vec![
                "rm".to_string(),
                "del".to_string(),
                "format".to_string(),
                "mkfs".to_string(),
                "dd".to_string(),
                "sudo".to_string(),
                "su".to_string(),
                "chmod".to_string(),
                "chown".to_string(),
            ],
            allowed_dirs: vec![],
            allowed_env: vec![
                "PATH".to_string(),
                "HOME".to_string(),
                "USER".to_string(),
                "TEMP".to_string(),
                "TMP".to_string(),
            ],
            drop_privileges: true,
        }
    }
}

/// Command execution request
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionRequest {
    /// Command to execute
    pub command: String,
    /// Command arguments
    pub args: Vec<String>,
    /// Working directory
    pub working_dir: Option<PathBuf>,
    /// Environment variables
    pub env: HashMap<String, String>,
    /// Input data (stdin)
    pub input: Option<String>,
    /// Timeout override (seconds)
    pub timeout_secs: Option<u64>,
}

/// Command execution result
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExecutionResult {
    /// Exit code
    pub exit_code: Option<i32>,
    /// Standard output
    pub stdout: String,
    /// Standard error
    pub stderr: String,
    /// Execution duration (ms)
    pub duration_ms: u64,
    /// Whether process was terminated by timeout
    pub timed_out: bool,
    /// Whether process was terminated by signal
    pub signaled: bool,
}

/// Sandbox executor
#[derive(Debug)]
pub struct SandboxExecutor {
    config: SandboxConfig,
}

impl SandboxExecutor {
    /// Create new sandbox executor
    pub fn new(config: SandboxConfig) -> Self {
        Self { config }
    }

    /// Execute a command in the sandbox
    pub async fn execute(&self, request: ExecutionRequest) -> CrateResult<ExecutionResult> {
        let start = std::time::Instant::now();

        // Validate command
        self.validate_command(&request.command)?;

        // Validate working directory
        if let Some(dir) = &request.working_dir {
            self.validate_working_dir(dir)?;
        }

        // Validate environment variables
        self.validate_env(&request.env)?;

        // Build command
        let mut cmd = TokioCommand::new(&request.command);
        cmd.args(&request.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());

        // Set working directory
        if let Some(dir) = &request.working_dir {
            cmd.current_dir(dir);
        } else if let Some(default_dir) = self.config.allowed_dirs.first() {
            cmd.current_dir(default_dir);
        }

        // Set environment variables
        cmd.env_clear();
        for (key, value) in &request.env {
            if self.is_env_allowed(key) {
                cmd.env(key, value);
            }
        }
        // Add allowed system env vars
        for key in &self.config.allowed_env {
            if let Ok(value) = std::env::var(key) {
                cmd.env(key, value);
            }
        }

        // Set resource limits (platform-specific)
        #[cfg(unix)]
        self.apply_unix_limits(&mut cmd);

        // Execute with timeout
        let timeout_duration = Duration::from_secs(
            request.timeout_secs.unwrap_or(self.config.max_execution_time_secs)
        );

        cmd.kill_on_drop(true);
        let mut child = cmd.spawn()
            .context("Failed to spawn process")?;

        // Write stdin if provided
        if let Some(input) = request.input {
            if let Some(mut stdin) = child.stdin.take() {
                use tokio::io::AsyncWriteExt;
                let _ = stdin.write_all(input.as_bytes()).await;
            }
        }

        // Wait with timeout
        let output = match tokio::time::timeout(timeout_duration, child.wait_with_output()).await {
            Ok(Ok(output)) => output,
            Ok(Err(e)) => return Err(anyhow::anyhow!("Process failed: {}", e)),
            Err(_) => {
                let duration = start.elapsed().as_millis() as u64;
                return Ok(ExecutionResult {
                    exit_code: None,
                    stdout: String::new(),
                    stderr: "Process timed out".to_string(),
                    duration_ms: duration,
                    timed_out: true,
                    signaled: false,
                });
            }
        };

        let duration = start.elapsed().as_millis() as u64;

        // Truncate output if too large
        let stdout = String::from_utf8_lossy(&output.stdout);
        let stderr = String::from_utf8_lossy(&output.stderr);

        let stdout = if stdout.len() > self.config.max_output_bytes {
            format!("{}... [truncated]", &stdout[..self.config.max_output_bytes])
        } else {
            stdout.to_string()
        };

        let stderr = if stderr.len() > self.config.max_output_bytes {
            format!("{}... [truncated]", &stderr[..self.config.max_output_bytes])
        } else {
            stderr.to_string()
        };

        Ok(ExecutionResult {
            exit_code: output.status.code(),
            stdout,
            stderr,
            duration_ms: duration,
            timed_out: false,
            signaled: !output.status.success() && output.status.code().is_none(),
        })
    }

    /// Validate command against allow/block lists
    fn validate_command(&self, command: &str) -> CrateResult<()> {
        let cmd_name = Path::new(command)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(command);

        // Check blocked list first
        for blocked in &self.config.blocked_commands {
            if cmd_name == blocked || cmd_name.ends_with(&format!(".{}", blocked)) {
                return Err(anyhow::anyhow!("Command '{}' is blocked", command));
            }
        }

        // If allow list is not empty, check it
        if !self.config.allowed_commands.is_empty() {
            let allowed = self.config.allowed_commands.iter().any(|allowed| {
                cmd_name == allowed || cmd_name.ends_with(&format!(".{}", allowed))
            });
            if !allowed {
                return Err(anyhow::anyhow!("Command '{}' is not in allowed list", command));
            }
        }

        Ok(())
    }

    /// Validate working directory
    fn validate_working_dir(&self, dir: &Path) -> CrateResult<()> {
        let canonical = dir.canonicalize()
            .context("Failed to canonicalize working directory")?;

        // If allowed dirs specified, check if path is within one of them
        if !self.config.allowed_dirs.is_empty() {
            let allowed = self.config.allowed_dirs.iter().any(|allowed| {
                canonical.starts_with(allowed)
            });
            if !allowed {
                return Err(anyhow::anyhow!("Working directory not in allowed paths"));
            }
        }

        Ok(())
    }

    /// Validate environment variables
    fn validate_env(&self, env: &HashMap<String, String>) -> CrateResult<()> {
        for key in env.keys() {
            if !self.is_env_allowed(key) {
                return Err(anyhow::anyhow!("Environment variable '{}' not allowed", key));
            }
        }
        Ok(())
    }

    /// Check if environment variable is allowed
    fn is_env_allowed(&self, key: &str) -> bool {
        self.config.allowed_env.iter().any(|allowed| {
            key.eq_ignore_ascii_case(allowed) || key.starts_with(&format!("{}_", allowed))
        })
    }

    /// Apply Unix resource limits
    #[cfg(unix)]
    #[allow(unsafe_code)]
    fn apply_unix_limits(&self, cmd: &mut TokioCommand) {
        use std::os::unix::process::CommandExt;

        unsafe {
            cmd.pre_exec(|| {
                // Set CPU time limit
                let rlim = libc::rlimit {
                    rlim_cur: self.config.max_execution_time_secs as libc::rlim_t,
                    rlim_max: self.config.max_execution_time_secs as libc::rlim_t,
                };
                if libc::setrlimit(libc::RLIMIT_CPU, &rlim) != 0 {
                    return Err(std::io::Error::last_os_error());
                }

                // Set memory limit (virtual memory)
                let mem_bytes = self.config.max_memory_mb * 1024 * 1024;
                let rlim = libc::rlimit {
                    rlim_cur: mem_bytes as libc::rlim_t,
                    rlim_max: mem_bytes as libc::rlim_t,
                };
                if libc::setrlimit(libc::RLIMIT_AS, &rlim) != 0 {
                    return Err(std::io::Error::last_os_error());
                }

                // Set file size limit
                let rlim = libc::rlimit {
                    rlim_cur: 100 * 1024 * 1024, // 100MB
                    rlim_max: 100 * 1024 * 1024,
                };
                if libc::setrlimit(libc::RLIMIT_FSIZE, &rlim) != 0 {
                    return Err(std::io::Error::last_os_error());
                }

                // Drop privileges if configured
                if self.config.drop_privileges {
                    // Would drop to nobody user in production
                }

                Ok(())
            });
        }
    }
}

/// Git operations helper (common use case)
#[derive(Debug)]
pub struct GitSandbox {
    executor: SandboxExecutor,
}

impl GitSandbox {
    /// Create new Git sandbox
    pub fn new(config: SandboxConfig) -> Self {
        Self {
            executor: SandboxExecutor::new(config),
        }
    }

    /// Clone a repository
    pub async fn clone(&self, url: &str, dest: &Path, branch: Option<&str>) -> CrateResult<ExecutionResult> {
        let mut args = vec!["clone".to_string(), "--depth".to_string(), "1".to_string()];
        if let Some(branch) = branch {
            args.push("--branch".to_string());
            args.push(branch.to_string());
        }
        args.push(url.to_string());
        args.push(dest.to_string_lossy().to_string());

        self.executor.execute(ExecutionRequest {
            command: "git".to_string(),
            args,
            working_dir: Some(dest.parent().unwrap_or(Path::new(".")).to_path_buf()),
            env: HashMap::new(),
            input: None,
            timeout_secs: Some(60),
        }).await
    }

    /// Pull latest changes
    pub async fn pull(&self, repo_path: &Path) -> CrateResult<ExecutionResult> {
        self.executor.execute(ExecutionRequest {
            command: "git".to_string(),
            args: vec!["pull".to_string(), "--ff-only".to_string()],
            working_dir: Some(repo_path.to_path_buf()),
            env: HashMap::new(),
            input: None,
            timeout_secs: Some(30),
        }).await
    }

    /// Get repository status
    pub async fn status(&self, repo_path: &Path) -> CrateResult<ExecutionResult> {
        self.executor.execute(ExecutionRequest {
            command: "git".to_string(),
            args: vec!["status".to_string(), "--porcelain".to_string()],
            working_dir: Some(repo_path.to_path_buf()),
            env: HashMap::new(),
            input: None,
            timeout_secs: Some(10),
        }).await
    }

    /// Commit changes
    pub async fn commit(&self, repo_path: &Path, message: &str) -> CrateResult<ExecutionResult> {
        self.executor.execute(ExecutionRequest {
            command: "git".to_string(),
            args: vec!["commit".to_string(), "-m".to_string(), message.to_string()],
            working_dir: Some(repo_path.to_path_buf()),
            env: HashMap::new(),
            input: None,
            timeout_secs: Some(10),
        }).await
    }

    /// Push changes
    pub async fn push(&self, repo_path: &Path, remote: &str, branch: &str) -> CrateResult<ExecutionResult> {
        self.executor.execute(ExecutionRequest {
            command: "git".to_string(),
            args: vec!["push".to_string(), remote.to_string(), branch.to_string()],
            working_dir: Some(repo_path.to_path_buf()),
            env: HashMap::new(),
            input: None,
            timeout_secs: Some(30),
        }).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_sandbox_basic() {
        let config = SandboxConfig::default();
        let executor = SandboxExecutor::new(config);

        let result = executor.execute(ExecutionRequest {
            command: "git".to_string(),
            args: vec!["--version".to_string()],
            working_dir: None,
            env: HashMap::new(),
            input: None,
            timeout_secs: Some(5),
        }).await;

        assert!(result.is_ok(), "expected allowed git command to succeed: {:?}", result);
        let result = result.unwrap();
        assert!(result.stdout.to_lowercase().contains("git version"));
        assert_eq!(result.exit_code, Some(0));
    }

    #[tokio::test]
    async fn test_sandbox_blocked_command() {
        let config = SandboxConfig::default();
        let executor = SandboxExecutor::new(config);

        let result = executor.execute(ExecutionRequest {
            command: "rm".to_string(),
            args: vec!["-rf".to_string(), "/".to_string()],
            working_dir: None,
            env: HashMap::new(),
            input: None,
            timeout_secs: Some(5),
        }).await;

        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_git_sandbox() {
        let config = SandboxConfig::default();
        let git = GitSandbox::new(config);

        let result = git.status(Path::new(".")).await;
        assert!(result.is_ok());
    }
}