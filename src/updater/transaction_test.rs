use super::*;

// No installed binaries, user profiles or registry entries are touched.
fn fixture(dir: &Path, version: &str, code: i32) -> Package {
    fs::create_dir_all(dir).unwrap();
    let source = dir.join("fixture.cs");
    fs::write(
        &source,
        format!(
            r#"using System.IO;
        [assembly: System.Reflection.AssemblyInformationalVersion("{version}")]
        class Stub {{
            static int Main(string[] args) {{
                File.WriteAllText("started.txt", "{version} " + string.Join(" ",args));
                return {code};
            }}
        }}"#
        ),
    )
    .unwrap();
    let csc = PathBuf::from(std::env::var_os("WINDIR").unwrap())
        .join(r"Microsoft.NET\Framework64\v4.0.30319\csc.exe");
    assert!(Command::new(csc)
        .current_dir(dir)
        .args([
            "/nologo",
            "/target:winexe",
            "/out:AvelloNative.exe",
            "fixture.cs"
        ])
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .unwrap()
        .success());
    fs::write(dir.join("WebView2Loader.dll"), version).unwrap();
    Package::inspect(dir.to_owned()).unwrap()
}

fn run(directory: &Path, target: &Path, pkg: &Package, from: &str, to: &str, undo: bool) -> i32 {
    let text = build_apply_script(i32::MAX as u32, pkg, target, to, Some("work"), undo).replace(
        &format!("$currentVersion = '{CURRENT_VERSION}'"),
        &format!("$currentVersion = '{from}'"),
    );
    let file = directory.join("apply.ps1");
    fs::write(&file, format!("\u{feff}{text}")).unwrap();
    let status = Command::new(r"C:\Windows\System32\WindowsPowerShell\v1.0\powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-File",
        ])
        .arg(file)
        .env("LOCALAPPDATA", directory)
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .unwrap();
    status.code().unwrap()
}

#[test]
#[ignore = "Windows PowerShell and .NET Framework integration test in a temporary folder"]
fn upgrade_downgrade_and_failed_launch() {
    let directory = std::env::temp_dir().join(format!("Avello-Transaction-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let target = directory.join("Avello's test");
    let stage = directory.join("Updates").join("2.0.0");
    let old = fixture(&target, "1.9.0", 0);
    let next = fixture(&stage, "2.0.0", 0);
    let hashes = || Package::inspect(target.clone()).unwrap().hashes;
    let launch = || fs::read_to_string(target.join("started.txt")).unwrap_or_default();
    assert_eq!(run(&directory, &target, &next, "1.9.0", "2.0.0", false), 0);
    assert_eq!(hashes(), next.hashes);
    assert!(launch().contains("2.0.0 --profile work"));
    let backup = target.join(".avello-previous");
    let stored = Package::inspect(backup.clone()).unwrap();
    assert_eq!(stored.hashes, old.hashes);
    assert_eq!(run(&directory, &target, &stored, "2.0.0", "1.9.0", true), 0);
    assert_eq!(hashes(), old.hashes);
    assert!(launch().contains("1.9.0 --profile work"));
    let broken = fixture(&stage, "2.0.0", 23);
    assert_eq!(
        run(&directory, &target, &broken, "1.9.0", "2.0.0", false),
        1
    );
    assert_eq!(hashes(), old.hashes);
    for _ in 0..40 {
        if launch().contains("--update-reverted") {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    assert!(launch().contains("1.9.0 --profile work --update-reverted"));
    fs::remove_dir_all(directory).unwrap();
}
