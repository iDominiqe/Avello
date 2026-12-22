use super::*;
use std::collections::HashMap;
use windows::core::Interface;
use windows_sys::Win32::System::{ProcessStatus::*, Threading::*};

#[derive(Default)]
pub struct Health {
    loading_since: Option<Instant>,
    stalled: Option<Instant>,
}

impl Health {
    pub fn loading(&mut self, active: bool) {
        self.loading_since = active.then(Instant::now);
        self.stalled = None;
    }

    pub fn responded(&mut self, epoch: Instant) -> bool {
        if self.stalled != Some(epoch) {
            return false;
        }
        self.stalled = None;
        true
    }

    pub fn warning(&self) -> Option<&'static str> {
        if self.stalled.is_some() {
            Some("Не отвечает · выберите вкладку и нажмите F5")
        } else if self.loading_since.is_some_and(|t| t.elapsed().as_secs() >= 30) {
            Some("Долгая загрузка · более 30 секунд")
        } else {
            None
        }
    }
}

impl Browser {
    // WebView2 reports unresponsive renderers. Only then queue one asynchronous
    // round trip, so normal browsing never requires periodic script probes.
    pub fn check_stalled_renderer(&mut self, id: u64) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == id) else { return };
        let Some(view) = &t.web else { return };
        if t.asleep || t.pending || t.health.stalled.is_some() {
            return;
        }
        let hwnd = self.h as usize;
        let epoch = Instant::now();
        t.health.stalled = Some(epoch);
        let _ = view.evaluate_script_with_callback("1", move |value| {
            if value == "1" {
                send(hwnd as HWND, Event::RendererResponsive(id, epoch));
            }
        });
        if self.current().id == id || self.split.is_some_and(|p| p.has(id)) {
            self.notify("Страница не отвечает · подождите или нажмите F5");
        }
    }
}

pub fn trim_working_set() {
    unsafe {
        let proc = GetCurrentProcess();
        let _ = SetProcessWorkingSetSize(proc, usize::MAX, usize::MAX);
    }
}

#[derive(Default)]
pub struct Monitor {
    previous: HashMap<u32, (u64, u64)>,
    last: Option<Instant>,
    pub rows: [String; 3],
}
fn ticks(t: FILETIME) -> u64 {
    (t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64
}
fn sample(pid: u32) -> Option<(u64, u64, usize)> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut mem = PROCESS_MEMORY_COUNTERS::default();
        let mut created = FILETIME::default();
        let mut exit = FILETIME::default();
        let mut kernel = FILETIME::default();
        let mut user = FILETIME::default();
        let ok = GetProcessMemoryInfo(h, &mut mem, std::mem::size_of_val(&mem) as u32) != 0
            && GetProcessTimes(h, &mut created, &mut exit, &mut kernel, &mut user) != 0;
        CloseHandle(h);
        ok.then(|| {
            (
                ticks(created),
                ticks(kernel) + ticks(user),
                mem.WorkingSetSize,
            )
        })
    }
}
fn web_pids(v: &WebView) -> windows::core::Result<Vec<u32>> {
    unsafe {
        let list = v
            .environment()
            .cast::<ICoreWebView2Environment8>()?
            .GetProcessInfos()?;
        let mut n = 0;
        list.Count(&mut n)?;
        let mut ids = vec![];
        for i in 0..n {
            let mut pid = 0;
            list.GetValueAtIndex(i)?.ProcessId(&mut pid)?;
            if pid > 0 {
                ids.push(pid as u32)
            }
        }
        ids.sort_unstable();
        ids.dedup();
        Ok(ids)
    }
}
fn usage(delta: u64, seconds: f64, cores: usize) -> f64 {
    (delta as f64 / 100000. / seconds / cores as f64).min(100.)
}
impl Monitor {
    pub fn update(&mut self, tabs: &[Tab]) {
        let now = Instant::now();
        let elapsed = self
            .last
            .replace(now)
            .map(|t| now.duration_since(t).as_secs_f64());
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        let mut next = HashMap::new();
        let mut partial = [false; 2];
        let mut ram = [0usize; 2];
        let mut cpu = [0u64; 2];
        let mut ids = vec![std::process::id()];
        if let Some(v) = tabs.iter().find_map(|t| t.web.as_ref()) {
            match web_pids(v) {
                Ok(web) => ids.extend(web),
                Err(_) => partial[1] = true,
            }
        }
        for (index, pid) in ids.into_iter().enumerate() {
            let group = index.min(1);
            if let Some((created, time, bytes)) = sample(pid) {
                ram[group] += bytes;
                if let Some(&(start, prev)) = self.previous.get(&pid) {
                    if start == created {
                        cpu[group] += time.saturating_sub(prev)
                    }
                }
                next.insert(pid, (created, time));
            } else {
                partial[group] = true
            }
        }
        self.previous = next;
        let line = |bytes: usize, time: u64, incomplete: bool| {
            let percent =
                elapsed.map_or("…".into(), |s| format!("{:.1}%", usage(time, s, cores)));
            format!(
                "{}{:.1} МБ   ·   CPU {}",
                if incomplete { "≥ " } else { "" },
                bytes as f64 / 1048576.,
                percent
            )
        };
        self.rows = [
            line(ram[0] + ram[1], cpu[0] + cpu[1], partial[0] || partial[1]),
            line(ram[0], cpu[0], partial[0]),
            line(ram[1], cpu[1], partial[1]),
        ];
    }
}

impl Tab {
    pub fn can_retry(&mut self) -> bool {
        self.last_crash
            .replace(Instant::now())
            .is_none_or(|last| last.elapsed().as_secs() >= 60)
    }
    pub fn wake(&mut self) {
        self.probe = None;
        self.idle = Instant::now();
        if let Some(v) = &self.web {
            if let Ok(core) = v.webview().cast::<ICoreWebView2_3>() {
                unsafe {
                    let _ = core.Resume();
                }
            }
        }
        self.asleep = false;
    }
    pub fn silent(&self) -> bool {
        if self.media.protected() || self.audible {return false;}
        let Some(v) = &self.web else { return false };
        let Ok(core) = v.webview().cast::<ICoreWebView2_8>() else {
            return false;
        };
        let mut playing = Default::default();
        unsafe { core.IsDocumentPlayingAudio(&mut playing).is_ok() && !playing.as_bool() }
    }
    pub fn suspend(&mut self, h: HWND) -> bool {
        if self.capture || self.pending || self.asleep || self.busy || self.health.stalled.is_some() || self.pinned || !self.silent()
        {
            return false;
        }
        let Some(v) = &self.web else { return false };
        let Ok(core) = v.webview().cast::<ICoreWebView2_3>() else {
            return false;
        };
        let id = self.id;
        self.pending = unsafe {
            core.TrySuspend(&webview2_com::TrySuspendCompletedHandler::create(Box::new(
                move |_, _| {
                    send(h, Event::Suspended(id));
                    Ok(())
                },
            )))
            .is_ok()
        };
        self.pending
    }
    pub fn sleeping(&self) -> bool {
        let Some(v) = &self.web else { return false };
        let Ok(core) = v.webview().cast::<ICoreWebView2_3>() else {
            return false;
        };
        let mut value = Default::default();
        unsafe { core.IsSuspended(&mut value).is_ok() && value.as_bool() }
    }
    pub fn state(&self, active: bool) -> &'static str {
        if let Some(warning) = self.health.warning() {
            warning
        } else if active {
            "Активна"
        } else if self.url.is_empty() {
            "Стартовая"
        } else if pages::route(&self.url)!=0 {
            "Внутренняя страница"
        } else if matches!(self.batch,batch::State::Waiting) {
            "В очереди"
        } else if self.web.is_none() {
            "Выгружена"
        } else if self.busy {
            "Загрузка"
        } else if self.asleep {
            "Спит"
        } else if self.media.floating.is_some() {
            "Мини-плеер"
        } else if self.media.video() {
            "Видео"
        } else if self.muted {
            "Без звука"
        } else if self.audible {
            "Звук"
        } else if self.pending {
            "Засыпает…"
        } else if self.capture {
            "Защищена"
        } else if self.pinned {
            "Закреплена"
        } else {
            "В фоне"
        }
    }

    pub fn sleep_reason(
        &self,
        active: bool,
        visible_in_split: bool,
        site_protected: bool,
        saving_mode: bool,
        download_running: bool,
    ) -> &'static str {
        if let Some(warning) = self.health.warning() {
            warning
        } else if active {
            "Выбрана · не усыпляется"
        } else if visible_in_split {
            "Отображается рядом"
        } else if !saving_mode {
            "Профиль не усыпляет вкладки"
        } else if download_running {
            "Загрузка приостанавливает сон"
        } else if self.capture {
            "Защищена · захват экрана"
        } else if self.busy {
            "Загружает страницу"
        } else if self.pinned {
            "Закреплена · сон отключён"
        } else if self.pending {
            "Переходит в сон"
        } else if site_protected {
            "Исключение для сайта"
        } else if self.media.floating.is_some() {
            "Открыт мини-плеер"
        } else if self.media.video() {
            "Воспроизводит видео"
        } else if self.media.playing() || self.audible {
            "Воспроизводит звук"
        } else if self.asleep {
            "Спит"
        } else if self.probe.is_some() {
            "Проверка активности"
        } else {
            "В фоне · ждёт таймер сна"
        }
    }
}
impl Browser {
    pub fn effective_mode(&self) -> policy::Mode {
        if self.game_active {
            policy::Mode::Gaming
        } else {
            self.prefs.mode
        }
    }
    pub fn is_gaming_throttled(&self) -> bool {
        self.effective_mode() == policy::Mode::Gaming
    }
    pub fn sync_game_mode(&mut self) {
        use windows_sys::Win32::UI::Shell::{
            SHQueryUserNotificationState, QUNS_RUNNING_D3D_FULL_SCREEN,
        };
        let mut state = 0;
        let active = self.prefs.gaming
            && unsafe {
                IsIconic(self.h) != 0
                    || (GetForegroundWindow() != self.h
                        && SHQueryUserNotificationState(&mut state) >= 0
                        && state == QUNS_RUNNING_D3D_FULL_SCREEN)
            };
        if active != self.game_active {
            self.game_active = active;
            self.apply_policy();
            if active {
                self.preview.images.clear();
                self.preview.capture = None;
                resources::trim_working_set();
            }
        }
    }
    pub fn manage(&mut self) {
        self.sync_game_mode();
        self.expire_recent();
        let widget = self.internal_page == 0 && self.prefs.resource_widget
            && self.current().web.is_none()
            && unsafe { IsIconic(self.h) == 0 };
        if widget || self.internal_page == 6 {
            self.monitor.update(&self.tabs);
        }
        if widget {
            let R(x, y, w, h) = self.area;
            let rect = RECT {
                left: x,
                top: y,
                right: (x + self.px(268)).min(x + w),
                bottom: (y + self.px(60)).min(y + h),
            };
            unsafe {
                InvalidateRect(self.h, &rect, 0);
            }
        }
        if self.internal_page == 6 {
            unsafe {
                let rect = RECT {
                    left: self.px(self.geometry().content.0),
                    top: self.px(self.geometry().content.1),
                    right: self.px(self.geometry().content.0 + self.geometry().content.2),
                    bottom: self.px(self.hgt),
                };
                InvalidateRect(self.h, &rect, 0);
            }
        }
        let mode = self.effective_mode();
        if !mode.saves_memory()
            || self.downloads.iter().any(|d| d.running)
            || web::has_pending_downloads()
        {
            return;
        }
        let pressure = if mode == policy::Mode::Gaming {
            policy::Pressure::Critical
        } else {
            policy::pressure_level(self.budget.usage_ratio())
        };
        let (sleep, deep) = self.prefs.limits_for_mode(mode, pressure);
        if sleep == u64::MAX && deep == u64::MAX {
            return;
        }
        let mut discarded = 0;
        for (i, t) in self.tabs.iter_mut().enumerate() {
            if i == self.active
                || self.split.is_some_and(|p| p.has(t.id))
                || t.capture
                || t.web.is_none()
                || t.busy
                || t.health.stalled.is_some()
                || t.pinned
                || t.pending
                || self.prefs.protected(&t.url)
            {
                continue;
            }
            // Audio events keep idle time current. A synchronous COM check is
            // only required when a tab actually becomes eligible for sleep.
            if t.audible || t.media.protected() {
                t.idle = Instant::now();
                continue;
            }
            if t.asleep {
                if t.can_discard(deep) && discarded < 3 && t.sleeping() && t.silent() {
                    self.next += 1;
                    t.id = self.next;
                    t.media=Default::default();
                    t.translate.reset();
                    t.web = None;
                    t.asleep = false;
                    discarded += 1;
                } else if self.internal_page == 6 {
                    t.asleep = t.sleeping()
                }
            } else if t.idle.elapsed().as_secs() >= sleep {
                if let Some(start) = t.probe {
                    if start.elapsed().as_secs() > 10 {
                        t.probe = None;
                        t.idle = Instant::now();
                    }
                } else if t.silent() {
                    t.check_sleep(self.h);
                } else {
                    t.idle = Instant::now();
                }
            }
        }
        // Gaming mode already trims on entry. An unchanged sleeping tab
        // must not evict the foreground working set every second.
        if discarded > 0 {
            trim_working_set();
        }
    }
    pub fn apply_policy(&mut self) {
        self.recent_view = None;
        let saves = self.effective_mode().saves_memory();
        if self.is_gaming_throttled() {
            self.preview.images.clear();
            self.preview.capture = None;
        }
        for (i, t) in self.tabs.iter_mut().enumerate() {
            if i == self.active || self.split.is_some_and(|p| p.has(t.id)) {
                continue;
            }
            let low = saves && !self.prefs.protected(&t.url);
            if !low {
                t.wake()
            }
            t.memory_target(low);
        }
    }
    pub fn release_tab(&mut self, j: usize, discard: bool) {
        let Some(t) = self.tabs.get_mut(j) else {
            return;
        };
        if j == self.active || self.split.is_some_and(|p|p.has(t.id))
            || t.capture
            || t.pinned
            || t.busy
            || t.health.stalled.is_some()
            || t.pending
            || !t.silent()
            || self.downloads.iter().any(|d| d.running)
            || web::has_pending_downloads()
        {
            self.notify("Вкладка сейчас недоступна");
            return;
        }
        if !discard {
            if !t.suspend(self.h) {
                self.notify("Не удалось приостановить вкладку")
            }
            return;
        }
        if !allowed(&t.url) {
            return;
        }
        unsafe {
            if MessageBoxW(self.h,wide("При возврате страница загрузится заново. Данные форм и переходы внутри вкладки могут потеряться.").as_ptr(),wide("Выгрузить вкладку?").as_ptr(),MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION)!=IDYES{return}
        }
        self.next += 1;
        t.id = self.next;
        t.media=Default::default();
        t.translate.reset();
        t.web = None;
        t.asleep = false;
        trim_working_set();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn task_manager_explains_the_first_sleep_blocker() {
        let mut tab = Tab::blank(1);
        assert_eq!(
            tab.sleep_reason(true, false, false, true, false),
            "Выбрана · не усыпляется"
        );
        assert_eq!(
            tab.sleep_reason(false, true, false, true, false),
            "Отображается рядом"
        );
        assert_eq!(
            tab.sleep_reason(false, false, false, false, true),
            "Профиль не усыпляет вкладки"
        );
        assert_eq!(
            tab.sleep_reason(false, false, false, true, true),
            "Загрузка приостанавливает сон"
        );

        tab.capture = true;
        assert_eq!(
            tab.sleep_reason(false, false, true, true, false),
            "Защищена · захват экрана"
        );
        tab.capture = false;
        tab.busy = true;
        assert_eq!(
            tab.sleep_reason(false, false, false, true, false),
            "Загружает страницу"
        );
        tab.busy = false;
        tab.pinned = true;
        assert_eq!(
            tab.sleep_reason(false, false, true, true, false),
            "Закреплена · сон отключён"
        );
        tab.pinned = false;
        tab.pending = true;
        assert_eq!(
            tab.sleep_reason(false, false, true, true, false),
            "Переходит в сон"
        );
        tab.pending = false;
        assert_eq!(
            tab.sleep_reason(false, false, true, true, false),
            "Исключение для сайта"
        );
        tab.audible = true;
        assert_eq!(
            tab.sleep_reason(false, false, false, true, false),
            "Воспроизводит звук"
        );
        tab.audible = false;
        tab.probe = Some(Instant::now());
        assert_eq!(
            tab.sleep_reason(false, false, false, true, false),
            "Проверка активности"
        );
        tab.probe = None;
        assert_eq!(
            tab.sleep_reason(false, false, false, true, false),
            "В фоне · ждёт таймер сна"
        );
    }

    #[test]
    fn renderer_warning_is_distinct_from_a_slow_load_and_ignores_late_replies() {
        let mut h = Health::default();
        h.loading(true);
        assert!(h.warning().is_none());
        let old = Instant::now() - std::time::Duration::from_secs(45);
        h.loading_since = Some(old);
        assert!(h.warning().unwrap().starts_with("Долгая"));
        let latest = Instant::now();
        h.stalled = Some(latest);
        assert!(!h.responded(old));
        assert!(h.warning().unwrap().starts_with("Не отвечает"));
        assert!(h.responded(latest));
        assert!(!h.responded(latest));
        h.loading(false);
        assert!(h.warning().is_none());
    }

    #[test]
    fn crash_loop_guard() {
        let mut tab = Tab::blank(1);
        assert!(tab.can_retry());
        assert!(!tab.can_retry());
    }
    #[test]
    fn old_settings() {
        let p: Prefs = serde_json::from_str("{}").unwrap();
        assert_eq!(p.delay(), 5);
        let p: Prefs = serde_json::from_str(r#"{"sleep_minutes":0}"#).unwrap();
        assert_eq!(p.delay(), 5);
    }
    #[test]
    fn cpu_is_normalized() {
        assert_eq!(usage(10000000, 1., 4), 25.);
        assert_eq!(usage(5000000, 2., 2), 12.5);
    }
    #[test]
    fn sample_shell() {
        let mut m = Monitor::default();
        m.update(&[]);
        assert!(m.previous.contains_key(&std::process::id()));
        m.update(&[]);
        assert!(m.rows[0].contains('%'));
    }
}
