//! On-demand samples for the performance panel. No process details leave the backend.
use crate::AppState;
use parking_lot::Mutex;
use std::collections::HashSet;
use std::sync::LazyLock;
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::State;

#[tauri::command]
pub(crate) async fn memory_pressure() -> bool {
    tokio::task::spawn_blocking(|| {
        let mut system = System::new();
        system.refresh_memory();
        let total = system.total_memory();
        total > 0 && system.available_memory() < (total / 8).min(2 * 1024 * 1024 * 1024)
    })
    .await
    .unwrap_or(false)
}

#[tauri::command]
pub(crate) async fn resource_usage(
    state: State<'_, AppState<tauri::Wry>>,
) -> Result<serde_json::Value, String> {
    let loaded = state.tab_webviews.len();
    tokio::task::spawn_blocking(move || {
        static SYSTEM: LazyLock<Mutex<System>> = LazyLock::new(|| Mutex::new(System::new()));
        let mut sys = SYSTEM.lock();
        sys.refresh_memory();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_memory().with_cpu(),
        );
        let mut family = HashSet::from([Pid::from_u32(std::process::id())]);
        loop {
            let prev = family.len();
            for (&pid, proc) in sys.processes() {
                if proc.parent().is_some_and(|id| family.contains(&id)) {
                    family.insert(pid);
                }
            }
            if family.len() == prev {
                break;
            }
        }
        let mut bytes = 0_u64;
        let mut cpu = 0.0;
        for id in family {
            if let Some(p) = sys.process(id) {
                bytes += p.memory();
                cpu += p.cpu_usage();
            }
        }
        let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
        serde_json::json!({
            "cpu": (cpu / cores as f32).clamp(0.0,100.0),
            "memory": bytes / 1_048_576, "loaded":loaded,
            "available":sys.available_memory()/1_048_576, "total":sys.total_memory()/1_048_576
        })
    })
    .await
    .map_err(|e| e.to_string())
}
