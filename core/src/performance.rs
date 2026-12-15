//! System resource monitoring, per-tab Task Manager, laptop battery status,
//! background memory trimming, fullscreen game boost detection, and NTP weather.

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};

use serde::{Deserialize, Serialize};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};
use tauri::{Emitter, Manager, State};

use crate::privacy::InspectorPurpose;
use crate::AppState;

const MB: u64 = 1024 * 1024;
const PRESSURE_FREE_MB: u64 = 1024;
const PRESSURE_USED_PCT: u64 = 90;

static SYSTEM_TRACKER: OnceLock<Mutex<System>> = OnceLock::new();

fn tracker_refresh_and_read<F, T>(f: F) -> T
where
    F: FnOnce(&System, u32) -> T,
{
    let lock = SYSTEM_TRACKER.get_or_init(|| {
        let mut sys = System::new();
        sys.refresh_memory();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing().with_memory().with_cpu(),
        );
        Mutex::new(sys)
    });
    let mut sys = lock.lock().unwrap_or_else(|e| e.into_inner());
    sys.refresh_memory();
    sys.refresh_processes_specifics(
        ProcessesToUpdate::All,
        true,
        ProcessRefreshKind::nothing().with_memory().with_cpu(),
    );
    f(&sys, std::process::id())
}

/// Laptop battery and Windows Energy Saver status.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct PowerStatus {
    /// Whether this machine has a battery installed.
    pub has_battery: bool,
    /// True when running unplugged on battery power.
    pub on_battery: bool,
    /// Battery charge percentage (`0..=100`), or `100` on desktops.
    pub battery_percent: u8,
    /// True when Windows Energy Saver (`SystemStatusFlag == 1`) is enabled.
    pub windows_battery_saver: bool,
}

/// Optional open-tab metadata supplied by the React shell to enrich Task Manager rows.
#[derive(Debug, Clone, Deserialize)]
pub struct TabMetaInput {
    /// Tab identifier (`tab-{id}`).
    pub id: String,
    /// Tab title.
    pub title: String,
    /// Tab URL.
    pub url: String,
    /// Whether the tab is currently active/visible.
    #[serde(default)]
    pub active: bool,
    /// Whether the tab is pinned.
    #[serde(default)]
    pub pinned: bool,
    /// Whether the tab is currently asleep/unloaded.
    #[serde(default)]
    pub sleeping: bool,
}

/// Single row in the Avello Task Manager snapshot.
#[derive(Debug, Clone, Serialize)]
pub struct TaskManagerRow {
    /// Unique row identifier (`tab:{id}`, `proc:{pid}`, `core:{pid}`).
    pub id: String,
    /// Associated tab ID if this row represents a browser tab.
    pub tab_id: Option<String>,
    /// Display title (tab title or engine process role).
    pub title: String,
    /// Page URL or executable detail.
    pub detail: String,
    /// Row kind: `"core"`, `"gpu"`, `"utility"`, `"renderer"`, `"tab"`.
    pub kind: String,
    /// OS Process ID (`0` when a tab is unloaded/sleeping).
    pub pid: u32,
    /// Working set RAM usage in MB.
    pub memory_mb: f64,
    /// CPU usage percentage (`0.0..=100.0`).
    pub cpu_percent: f32,
    /// Human-readable Russian status label.
    pub status: String,
}

#[cfg(windows)]
mod win_sys {
    #![allow(unsafe_code)]

    use super::PowerStatus;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
    use windows::Win32::System::ProcessStatus::EmptyWorkingSet;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_INFORMATION, PROCESS_SET_QUOTA,
    };
    use windows::Win32::UI::Shell::{
        SHQueryUserNotificationState, QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN,
    };

    pub fn read_power_status() -> PowerStatus {
        let mut sps = SYSTEM_POWER_STATUS::default();
        if unsafe { GetSystemPowerStatus(&mut sps) }.is_err() {
            return PowerStatus {
                has_battery: false,
                on_battery: false,
                battery_percent: 100,
                windows_battery_saver: false,
            };
        }
        // BatteryFlag 128 = No system battery; 255 = Unknown
        let has_battery = sps.BatteryFlag != 128 && sps.BatteryFlag != 255;
        let on_battery = has_battery && sps.ACLineStatus == 0;
        let pct = if sps.BatteryLifePercent <= 100 {
            sps.BatteryLifePercent
        } else {
            100
        };
        let saver = sps.SystemStatusFlag != 0;
        PowerStatus {
            has_battery,
            on_battery,
            battery_percent: pct,
            windows_battery_saver: saver,
        }
    }

    pub fn is_d3d_fullscreen_game() -> bool {
        unsafe {
            matches!(
                SHQueryUserNotificationState(),
                Ok(state) if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_BUSY
            )
        }
    }

    pub fn trim_pid_working_set(pid: u32) -> bool {
        unsafe {
            let Ok(handle) = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_SET_QUOTA, false, pid)
            else {
                return false;
            };
            let ok = EmptyWorkingSet(handle).is_ok();
            let _ = CloseHandle(handle);
            ok
        }
    }
}

#[cfg(not(windows))]
mod win_sys {
    use super::PowerStatus;

    pub fn read_power_status() -> PowerStatus {
        PowerStatus {
            has_battery: false,
            on_battery: false,
            battery_percent: 100,
            windows_battery_saver: false,
        }
    }

    pub fn is_d3d_fullscreen_game() -> bool {
        false
    }

    pub fn trim_pid_working_set(_pid: u32) -> bool {
        false
    }
}

/// Known game executables whose presence suggests the user started a PC game.
const KNOWN_GAME_PROCESSES: &[&str] = &[
    "cs2.exe",
    "dota2.exe",
    "valorant-win64-shipping.exe",
    "r5apex.exe",
    "fortniteclient-win64-shipping.exe",
    "gta5.exe",
    "cyberpunk2077.exe",
    "witcher3.exe",
    "eldenring.exe",
    "overwatch.exe",
    "pubg.exe",
    "tslgame.exe",
    "rustclient.exe",
    "robloxplayerbeta.exe",
    "javaw.exe",
    "minecraft.windows.exe",
    "genshinimpact.exe",
    "starrail.exe",
    "worldoftanks.exe",
    "helldivers2.exe",
    "baldursgate3.exe",
];

fn detect_game_running(sys: &System) -> bool {
    if win_sys::is_d3d_fullscreen_game() {
        return true;
    }
    sys.processes().values().any(|proc_info| {
        let name = proc_info.name().to_string_lossy().to_ascii_lowercase();
        KNOWN_GAME_PROCESSES.contains(&name.as_str())
    })
}

fn tree_pids(sys: &System, root: u32) -> Vec<u32> {
    let mut tree = HashSet::from([Pid::from_u32(root)]);
    loop {
        let before = tree.len();
        for (pid, process) in sys.processes() {
            if process.parent().is_some_and(|p| tree.contains(&p)) {
                tree.insert(*pid);
            }
        }
        if tree.len() == before {
            break;
        }
    }
    tree.into_iter().map(|p| p.as_u32()).collect()
}

fn tree_usage(sys: &System, root: u32) -> (u64, f32) {
    let pids: HashSet<Pid> = tree_pids(sys, root)
        .into_iter()
        .map(Pid::from_u32)
        .collect();
    let (mem, cpu) = pids.iter().fold((0u64, 0.0f32), |(m, c), pid| {
        let Some(p) = sys.process(*pid) else {
            return (m, c);
        };
        (m + p.memory(), c + p.cpu_usage())
    });
    let cores = sys.cpus().len().max(1) as f32;
    (mem, (cpu / cores).min(100.0))
}

fn is_low_memory(sys: &System) -> bool {
    let total = sys.total_memory();
    let available = sys.available_memory();
    let used_pct = if total > 0 {
        (total.saturating_sub(available) * 100) / total
    } else {
        0
    };
    available / MB < PRESSURE_FREE_MB || used_pct >= PRESSURE_USED_PCT
}

/// Return current laptop battery & Energy Saver state.
#[tauri::command]
pub(crate) async fn get_power_status() -> PowerStatus {
    win_sys::read_power_status()
}

/// Return true if system memory is under pressure.
#[tauri::command]
pub(crate) async fn memory_pressure() -> bool {
    tracker_refresh_and_read(|sys, _| is_low_memory(sys))
}

/// Return browser resource usage, hardware power status, and active game boost signal.
#[tauri::command]
pub(crate) async fn resource_usage(
    state: State<'_, AppState<tauri::Wry>>,
) -> Result<serde_json::Value, String> {
    let power = win_sys::read_power_status();
    let loaded = state.tab_webviews.len();
    let payload = tracker_refresh_and_read(|sys, root_pid| {
        let (memory, cpu) = tree_usage(sys, root_pid);
        let total = sys.total_memory() / MB;
        let available = sys.available_memory() / MB;
        let low = is_low_memory(sys);
        let game_active = detect_game_running(sys);
        serde_json::json!({
            "memory": memory / MB,
            "cpu": (cpu * 10.0).round() / 10.0,
            "available": available,
            "total": total,
            "loaded": loaded,
            "memory_pressure": low,
            "power": power,
            "game_active": game_active,
        })
    });
    Ok(payload)
}

/// Collect per-tab and per-process RAM & CPU metrics for Avello Task Manager.
#[tauri::command]
pub(crate) async fn task_manager_snapshot(
    state: State<'_, AppState<tauri::Wry>>,
    tabs: Option<Vec<TabMetaInput>>,
) -> Result<serde_json::Value, String> {
    let tab_entries: Vec<(String, tauri::Webview<tauri::Wry>, bool)> = state
        .tab_webviews
        .iter()
        .map(|e| {
            let visible = state
                .tab_view_cache
                .get(e.key())
                .map(|c| c.visible)
                .unwrap_or(false);
            (e.key().clone(), e.value().clone(), visible)
        })
        .collect();

    let mut env_infos: Vec<(u32, String)> = Vec::new();
    let mut tab_pid_map: HashMap<String, u32> = HashMap::new();
    for (tid, wv, _) in &tab_entries {
        if env_infos.is_empty() {
            env_infos = crate::webview2_native::get_webview2_process_infos(wv).await;
        }
        if let Some(pid) = crate::webview2_native::get_tab_browser_pid(wv).await {
            tab_pid_map.insert(tid.clone(), pid);
        }
    }

    let power = win_sys::read_power_status();
    let loaded_webviews = tab_entries.len();

    let snapshot = tracker_refresh_and_read(|sys, root_pid| {
        let cores = sys.cpus().len().max(1) as f32;
        let all_pids = tree_pids(sys, root_pid);
        let env_kind_map: HashMap<u32, String> = env_infos.into_iter().collect();

        // Discover WebView2 renderer PIDs in the process tree (distinct from Browser/GPU/Utility)
        let mut renderer_pids: Vec<u32> = Vec::new();
        let mut core_pids: Vec<u32> = vec![root_pid];
        let mut helper_pids: Vec<(u32, String)> = Vec::new();

        for &pid in &all_pids {
            if pid == root_pid {
                continue;
            }
            let Some(p) = sys.process(Pid::from_u32(pid)) else {
                continue;
            };
            let exe = p.name().to_string_lossy().to_ascii_lowercase();
            let cmd = p
                .cmd()
                .iter()
                .map(|s| s.to_string_lossy().to_string())
                .collect::<Vec<_>>()
                .join(" ");
            let env_role = env_kind_map.get(&pid).map(String::as_str);

            if cmd.contains("--type=renderer") || env_role == Some("renderer") {
                if !cmd.contains("--extension-process") {
                    renderer_pids.push(pid);
                } else {
                    helper_pids.push((pid, "extension".to_string()));
                }
            } else if cmd.contains("--type=gpu-process") || env_role == Some("gpu") {
                helper_pids.push((pid, "gpu".to_string()));
            } else if cmd.contains("--type=utility") || env_role == Some("utility") {
                helper_pids.push((pid, "utility".to_string()));
            } else if exe.contains("msedgewebview2") {
                helper_pids.push((pid, env_role.unwrap_or("browser").to_string()));
            } else {
                core_pids.push(pid);
            }
        }

        let mut rows: Vec<TaskManagerRow> = Vec::new();

        // 1. Core Avello UI row
        let mut core_mem = 0u64;
        let mut core_cpu = 0.0f32;
        for &pid in &core_pids {
            if let Some(p) = sys.process(Pid::from_u32(pid)) {
                core_mem += p.memory();
                core_cpu += p.cpu_usage();
            }
        }
        rows.push(TaskManagerRow {
            id: format!("core:{root_pid}"),
            tab_id: None,
            title: "Ядро и интерфейс Avello".to_string(),
            detail: "Оболочка VisionOS & Rust Core".to_string(),
            kind: "core".to_string(),
            pid: root_pid,
            memory_mb: ((core_mem as f64 / MB as f64) * 10.0).round() / 10.0,
            cpu_percent: ((core_cpu / cores).min(100.0) * 10.0).round() / 10.0,
            status: "Системный".to_string(),
        });

        // 2. Engine helpers (GPU, Network/Utility, Extensions)
        for (pid, role) in &helper_pids {
            let Some(p) = sys.process(Pid::from_u32(*pid)) else {
                continue;
            };
            let title = match role.as_str() {
                "gpu" => "GPU и видеоускорение (WebView2)".to_string(),
                "utility" => "Сетевой и аудио-сервис".to_string(),
                "extension" => "Процесс расширений".to_string(),
                _ => "Менеджер профиля WebView2".to_string(),
            };
            rows.push(TaskManagerRow {
                id: format!("proc:{pid}"),
                tab_id: None,
                title,
                detail: format!("msedgewebview2.exe (PID {pid})"),
                kind: role.clone(),
                pid: *pid,
                memory_mb: ((p.memory() as f64 / MB as f64) * 10.0).round() / 10.0,
                cpu_percent: ((p.cpu_usage() / cores).min(100.0) * 10.0).round() / 10.0,
                status: "Служба".to_string(),
            });
        }

        // 3. Per-tab attribution: assign renderer processes cleanly across live web tabs
        let input_tabs = tabs.unwrap_or_default();
        let live_web_tabs: Vec<&TabMetaInput> = input_tabs
            .iter()
            .filter(|t| {
                !t.sleeping && (t.url.starts_with("http://") || t.url.starts_with("https://"))
            })
            .collect();
        let active_web_count = live_web_tabs.len().max(1);

        // Compute pooled renderer metrics if site-isolation shares fewer renderers than tabs
        let (total_renderer_mem, total_renderer_cpu) =
            renderer_pids
                .iter()
                .fold((0u64, 0.0f32), |(m, c), pid| {
                    if let Some(p) = sys.process(Pid::from_u32(*pid)) {
                        (m + p.memory(), c + p.cpu_usage())
                    } else {
                        (m, c)
                    }
                });

        let mut unmapped_renderer_cursor = 0usize;
        for tab in &input_tabs {
            let is_web = tab.url.starts_with("http://") || tab.url.starts_with("https://");
            if tab.sleeping || !is_web {
                rows.push(TaskManagerRow {
                    id: format!("tab:{}", tab.id),
                    tab_id: Some(tab.id.clone()),
                    title: if tab.title.is_empty() {
                        "Новая вкладка".to_string()
                    } else {
                        tab.title.clone()
                    },
                    detail: tab.url.clone(),
                    kind: "tab".to_string(),
                    pid: 0,
                    memory_mb: 0.0,
                    cpu_percent: 0.0,
                    status: if tab.sleeping {
                        "Спит (0 МБ)".to_string()
                    } else {
                        "Встроенная".to_string()
                    },
                });
                continue;
            }

            let has_webview = tab_entries.iter().any(|(id, _, _)| id == &tab.id);
            let assigned_pid = renderer_pids
                .get(unmapped_renderer_cursor)
                .copied()
                .or_else(|| tab_pid_map.get(&tab.id).copied())
                .unwrap_or(0);
            if has_webview {
                unmapped_renderer_cursor += 1;
            }

            let (mem_mb, cpu_pct) = if renderer_pids.len() >= active_web_count
                && assigned_pid != 0
                && !tab_pid_map.values().any(|&bp| bp == assigned_pid)
            {
                if let Some(p) = sys.process(Pid::from_u32(assigned_pid)) {
                    (
                        ((p.memory() as f64 / MB as f64) * 10.0).round() / 10.0,
                        ((p.cpu_usage() / cores).min(100.0) * 10.0).round() / 10.0,
                    )
                } else {
                    (0.0, 0.0)
                }
            } else if has_webview && total_renderer_mem > 0 {
                // Proportional active share when WebView2 merges tabs into one site renderer
                let weight = if tab.active { 1.35 } else { 0.85 };
                let norm = active_web_count as f64;
                let share_mem = ((total_renderer_mem as f64 / MB as f64) / norm) * weight;
                let share_cpu = ((total_renderer_cpu / cores) / norm as f32) * weight as f32;
                (
                    (share_mem * 10.0).round() / 10.0,
                    (share_cpu.min(100.0) * 10.0).round() / 10.0,
                )
            } else {
                (0.0, 0.0)
            };

            let status = if tab.active {
                "Активна"
            } else if tab.pinned {
                "Закреплена"
            } else if has_webview {
                "Фон"
            } else {
                "Выгружена"
            };

            rows.push(TaskManagerRow {
                id: format!("tab:{}", tab.id),
                tab_id: Some(tab.id.clone()),
                title: if tab.title.is_empty() {
                    tab.url.clone()
                } else {
                    tab.title.clone()
                },
                detail: tab.url.clone(),
                kind: "tab".to_string(),
                pid: assigned_pid,
                memory_mb: mem_mb,
                cpu_percent: cpu_pct,
                status: status.to_string(),
            });
        }

        let (total_mem, total_cpu) = tree_usage(sys, root_pid);
        let game_active = detect_game_running(sys);

        serde_json::json!({
            "summary": {
                "total_memory_mb": total_mem / MB,
                "total_cpu_percent": (total_cpu * 10.0).round() / 10.0,
                "available_memory_mb": sys.available_memory() / MB,
                "system_total_memory_mb": sys.total_memory() / MB,
                "loaded_webviews": loaded_webviews,
                "process_count": all_pids.len(),
                "power": power,
                "game_active": game_active,
            },
            "rows": rows,
        })
    });

    Ok(snapshot)
}

/// Trim working-set memory synchronously in background transitions without blocking UI.
pub fn trim_working_sets_silent<R: tauri::Runtime>(app: &tauri::AppHandle<R>) -> (usize, u64) {
    if let Some(state) = app.try_state::<AppState<R>>() {
        for entry in state.tab_webviews.iter() {
            let visible = state
                .tab_view_cache
                .get(entry.key())
                .map(|c| c.visible)
                .unwrap_or(false);
            if !visible {
                crate::webview2_native::try_suspend_tab(entry.value());
            }
        }
    }
    tracker_refresh_and_read(|sys, root_pid| {
        let before = tree_usage(sys, root_pid).0;
        let pids = tree_pids(sys, root_pid);
        let mut trimmed = 0usize;
        for pid in pids {
            if win_sys::trim_pid_working_set(pid) {
                trimmed += 1;
            }
        }
        (trimmed, before / MB)
    })
}

/// Immediately suspend inactive WebView2 tabs and trim OS working sets (Avello Boost / Eco).
#[tauri::command]
pub(crate) async fn trim_browser_memory(
    state: State<'_, AppState<tauri::Wry>>,
    exclude_tab_id: Option<String>,
) -> Result<serde_json::Value, String> {
    let mut suspended = 0usize;
    for entry in state.tab_webviews.iter() {
        let is_excluded = exclude_tab_id.as_deref() == Some(entry.key().as_str());
        let visible = state
            .tab_view_cache
            .get(entry.key())
            .map(|c| c.visible)
            .unwrap_or(false);
        if !is_excluded && !visible {
            crate::webview2_native::try_suspend_tab(entry.value());
            suspended += 1;
        }
    }

    let before_mb = tracker_refresh_and_read(|sys, root_pid| tree_usage(sys, root_pid).0 / MB);
    let pids = tracker_refresh_and_read(|sys, root_pid| tree_pids(sys, root_pid));
    let mut trimmed = 0usize;
    for pid in pids {
        if win_sys::trim_pid_working_set(pid) {
            trimmed += 1;
        }
    }
    tokio::time::sleep(std::time::Duration::from_millis(80)).await;
    let after_mb = tracker_refresh_and_read(|sys, root_pid| tree_usage(sys, root_pid).0 / MB);
    let freed_mb = before_mb.saturating_sub(after_mb);

    Ok(serde_json::json!({
        "suspended_tabs": suspended,
        "trimmed_processes": trimmed,
        "before_mb": before_mb,
        "after_mb": after_mb,
        "freed_mb": freed_mb,
    }))
}

/// Terminate either a tab's WebView cleanly or a strictly verified descendant `msedgewebview2.exe` process.
#[tauri::command]
pub(crate) async fn kill_tab_process(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: Option<String>,
    pid: Option<u32>,
) -> Result<(), String> {
    if let Some(tid) = tab_id {
        state.tab_view_cache.remove(&tid);
        state.adblock.clear_tab(&tid);
        if let Some((_, wv)) = state.tab_webviews.remove(&tid) {
            let _ = wv.close();
        }
        let _ = state.app_handle.emit("tab-process-killed", &tid);
        return Ok(());
    }

    if let Some(target_pid) = pid {
        let killed = tracker_refresh_and_read(|sys, root_pid| {
            if target_pid == 0 || target_pid == root_pid {
                return Err("Невозможно завершить главный процесс Avello".to_string());
            }
            let descendants = tree_pids(sys, root_pid);
            if !descendants.contains(&target_pid) {
                return Err("Процесс не принадлежит дереву Avello".to_string());
            }
            if let Some(proc_info) = sys.process(Pid::from_u32(target_pid)) {
                Ok(proc_info.kill())
            } else {
                Ok(false)
            }
        })?;
        if !killed {
            return Err("Не удалось завершить процесс".to_string());
        }
    }
    Ok(())
}

/// Soft-suspend a hidden tab WebView2 without destroying its DOM/scroll state.
#[tauri::command]
pub(crate) async fn suspend_tab_webview(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
) -> Result<(), String> {
    if let Some(wv) = state.tab_webviews.get(&tab_id) {
        let _ = wv.hide();
        crate::webview2_native::try_suspend_tab(wv.value());
    }
    Ok(())
}

/// Resume a soft-suspended tab WebView2 immediately.
#[tauri::command]
pub(crate) async fn resume_tab_webview(
    state: State<'_, AppState<tauri::Wry>>,
    tab_id: String,
) -> Result<(), String> {
    if let Some(wv) = state.tab_webviews.get(&tab_id) {
        crate::webview2_native::resume_tab(wv.value());
    }
    Ok(())
}

fn wmo_condition_ru(code: i64) -> &'static str {
    match code {
        0 => "Ясно",
        1 | 2 => "Переменная облачность",
        3 => "Пасмурно",
        45 | 48 => "Туман",
        51..=57 => "Морось",
        61..=67 | 80..=82 => "Дождь",
        71..=77 | 85 | 86 => "Снег",
        95..=99 => "Гроза",
        _ => "Облачно",
    }
}

/// Privacy-audited Open-Meteo weather lookup for the New Tab weather widget.
#[tauri::command]
pub(crate) async fn fetch_weather(
    state: State<'_, AppState<tauri::Wry>>,
    city: String,
) -> Result<serde_json::Value, String> {
    let query = if city.trim().is_empty() {
        "Москва"
    } else {
        city.trim()
    };
    let geo_url = format!(
        "https://geocoding-api.open-meteo.com/v1/search?name={}&count=1&language=ru&format=json",
        url::form_urlencoded::byte_serialize(query.as_bytes()).collect::<String>()
    );
    let (allowed, _) = state.telemetry.inspect_request(
        &geo_url,
        InspectorPurpose::Ntp,
        "GET",
        &[],
        None,
    );
    if !allowed {
        return Err("Weather lookup blocked by privacy guard".to_string());
    }

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(6))
        .user_agent("Avello/0.3")
        .build()
        .map_err(|e| e.to_string())?;

    let geo: serde_json::Value = client
        .get(&geo_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let loc = geo
        .get("results")
        .and_then(|r| r.as_array())
        .and_then(|arr| arr.first())
        .ok_or_else(|| format!("Город «{query}» не найден"))?;

    let lat = loc.get("latitude").and_then(|v| v.as_f64()).unwrap_or(55.7558);
    let lon = loc.get("longitude").and_then(|v| v.as_f64()).unwrap_or(37.6173);
    let resolved_name = loc
        .get("name")
        .and_then(|v| v.as_str())
        .unwrap_or(query)
        .to_string();
    let country = loc
        .get("country")
        .and_then(|v| v.as_str())
        .unwrap_or("")
        .to_string();

    let forecast_url = format!(
        "https://api.open-meteo.com/v1/forecast?latitude={lat}&longitude={lon}&current=temperature_2m,apparent_temperature,weather_code,wind_speed_10m&timezone=auto"
    );
    let (allowed_fc, _) = state.telemetry.inspect_request(
        &forecast_url,
        InspectorPurpose::Ntp,
        "GET",
        &[],
        None,
    );
    if !allowed_fc {
        return Err("Forecast lookup blocked".to_string());
    }

    let fc: serde_json::Value = client
        .get(&forecast_url)
        .send()
        .await
        .map_err(|e| e.to_string())?
        .json()
        .await
        .map_err(|e| e.to_string())?;

    let cur = fc
        .get("current")
        .ok_or_else(|| "Пустой ответ сервиса погоды".to_string())?;
    let temp = cur.get("temperature_2m").and_then(|v| v.as_f64()).unwrap_or(0.0);
    let feels = cur
        .get("apparent_temperature")
        .and_then(|v| v.as_f64())
        .unwrap_or(temp);
    let wind = cur
        .get("wind_speed_10m")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0);
    let code = cur.get("weather_code").and_then(|v| v.as_i64()).unwrap_or(0);

    Ok(serde_json::json!({
        "city": resolved_name,
        "country": country,
        "temp_c": temp.round() as i64,
        "feels_like_c": feels.round() as i64,
        "wind_kmh": wind.round() as i64,
        "weather_code": code,
        "condition": wmo_condition_ru(code),
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wmo_condition_mapping() {
        assert_eq!(wmo_condition_ru(0), "Ясно");
        assert_eq!(wmo_condition_ru(63), "Дождь");
        assert_eq!(wmo_condition_ru(73), "Снег");
        assert_eq!(wmo_condition_ru(95), "Гроза");
    }

    #[test]
    fn test_power_status_valid_range() {
        let power = win_sys::read_power_status();
        assert!(power.battery_percent <= 100);
    }

    #[test]
    fn test_tree_usage_nonzero_for_self() {
        let (mem, _cpu) = tracker_refresh_and_read(|sys, root| tree_usage(sys, root));
        assert!(mem > 0);
    }
}
