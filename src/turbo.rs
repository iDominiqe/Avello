//! Optional warm-up. Web content always goes through the current WebView2 profile.
use super::*;
use serde::{Deserialize, Serialize};
use std::sync::atomic::Ordering;
use std::time::Duration;
use windows::Networking::Connectivity::NetworkStatusChangedEventHandler;
use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};

pub const HOVER_TIMER: usize = 11;
const DWELL: u32 = 320;
const HOLD: Duration = Duration::from_secs(20);
const STOP: &str = "window.dispatchEvent(new Event('avello:stop-preload'))";

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Preload {
    Standard,
    Extended,
    Turbo,
    #[default]
    #[serde(other)]
    Off,
}

impl Preload {
    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Выкл.",
            Self::Standard => "Стандартная",
            Self::Extended => "Расширенная",
            Self::Turbo => "Турбо",
        }
    }
}

pub fn choose_preload(h: HWND, current: Preload) -> Option<Preload> {
    let choices = [
        (Preload::Off, "Выкл.  ·  ждать клика"),
        (Preload::Standard, "Стандартная  ·  DNS и соединение"),
        (Preload::Extended, "Расширенная  ·  + статьи и справка"),
        (Preload::Turbo, "Турбо  ·  + прогрев на 20 с"),
    ];
    let labels = choices
        .map(|(mode, label)| format!("{}{label}", if current == mode { "✓  " } else { "     " }));
    let items: Vec<_> = labels
        .iter()
        .enumerate()
        .map(|(i, s)| (s.as_str(), A::Item(i)))
        .collect();
    if let A::Item(i) = actions::choose(h, &items) {
        return choices.get(i).map(|c| c.0);
    }
    None
}

fn permitted(setting: Preload, guest: bool, mode: policy::Mode, foreground: bool) -> bool {
    setting != Preload::Off
        && !guest
        && matches!(mode, policy::Mode::Balanced | policy::Mode::Fast)
        && foreground
}

fn resources_allow(pressure: policy::Pressure, unmetered: bool) -> bool {
    pressure == policy::Pressure::Normal && unmetered
}

fn unrestricted() -> windows::core::Result<bool> {
    let cost = NetworkInformation::GetInternetConnectionProfile()?.GetConnectionCost()?;
    Ok(cost.NetworkCostType()? == NetworkCostType::Unrestricted
        && !cost.Roaming()?
        && !cost.OverDataLimit()?
        && !cost.ApproachingDataLimit()?)
}

// Subscribe only after opt-in. A network change invalidates the sample
// immediately. A generation check discards a result from the previous network.
#[derive(Default)]
struct Network {
    cookie: Option<i64>,
    generation: Arc<AtomicUsize>,
    sample: Option<(usize, Instant, bool)>,
    pending: Option<std::sync::mpsc::Receiver<(usize, bool)>>,
}
impl Drop for Network {
    fn drop(&mut self) {
        if let Some(cookie) = self.cookie.take() {
            let _ = NetworkInformation::RemoveNetworkStatusChanged(cookie);
        }
    }
}
impl Network {
    fn poll(&mut self) -> bool {
        if self.cookie.is_none() {
            let epoch = self.generation.clone();
            let handler = NetworkStatusChangedEventHandler::new(move |_| {
                epoch.fetch_add(1, Ordering::SeqCst);
                Ok(())
            });
            self.cookie = NetworkInformation::NetworkStatusChanged(&handler).ok();
            if self.cookie.is_none() {
                return false;
            }
        }
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                result => {
                    self.sample = result.ok().map(|(id, ok)| (id, Instant::now(), ok));
                    self.pending = None;
                }
            }
        }
        let epoch = self.generation.load(Ordering::SeqCst);
        if let Some((id, t, ok)) = self.sample {
            if id == epoch && t.elapsed().as_secs() < 60 {
                return ok;
            }
        }
        if self.pending.is_none() {
            let (tx, rx) = std::sync::mpsc::channel();
            if std::thread::Builder::new()
                .name("avello-network-cost".into())
                .spawn(move || unsafe {
                    let mut ok = false;
                    if CoInitializeEx(null(), COINIT_MULTITHREADED as u32) >= 0 {
                        ok = unrestricted().unwrap_or(false);
                        CoUninitialize();
                    }
                    let _ = tx.send((epoch, ok));
                })
                .is_ok()
            {
                self.pending = Some(rx);
            }
        }
        false
    }
}

pub fn create_environment(
    dir: &std::path::Path,
    ready: impl FnOnce(Option<ICoreWebView2Environment>) + 'static,
) -> windows::core::Result<()> {
    let data_dir = windows::core::HSTRING::from(dir);
    let opts = webview2_com::CoreWebView2EnvironmentOptions::default();
    unsafe {
        opts.set_additional_browser_arguments(crate::web_args().into());
        opts.set_are_browser_extensions_enabled(true);
        opts.set_scroll_bar_style(COREWEBVIEW2_SCROLLBAR_STYLE_DEFAULT);
        let iopts: ICoreWebView2EnvironmentOptions = opts.into();
        CreateCoreWebView2EnvironmentWithOptions(
            windows::core::PCWSTR::null(),
            &data_dir,
            &iopts,
            &webview2_com::CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(
                move |status, env| {
                    ready(if status.is_ok() { env } else { None });
                    Ok(())
                },
            )),
        )
    }
}

// No IPC, navigation, credentials or scripts are installed on this blank controller.
pub struct Blank(ICoreWebView2Controller);
impl Drop for Blank {
    fn drop(&mut self) {
        unsafe {
            let _ = self.0.Close();
        }
    }
}

fn start_blank(
    h: HWND,
    env: &ICoreWebView2Environment,
    ready: impl FnOnce(Option<Blank>) + 'static,
) -> windows::core::Result<()> {
    unsafe {
        env.CreateCoreWebView2Controller(
            windows::Win32::Foundation::HWND(h),
            &webview2_com::CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
                move |status, controller| {
                    let blank = controller
                        .map(Blank)
                        .filter(|c| status.is_ok() && c.0.SetIsVisible(false).is_ok());
                    ready(blank);
                    Ok(())
                },
            )),
        )
    }
}

fn public_site(raw: &str) -> Option<(String, String)> {
    let u = url::Url::parse(raw).ok()?;
    if u.scheme() != "https"
        || !u.username().is_empty()
        || u.password().is_some()
        || u.port().is_some()
        || u.query().is_some()
        || u.fragment().is_some()
        || u.path().contains('%')
    {
        return None;
    }
    let host = u.domain()?;
    let domain = psl::domain_str(host)?;
    if !psl::suffix(host.as_bytes()).is_some_and(|suffix| suffix.is_known())
        || host.ends_with('.')
        || host.split('.').chain(u.path().split('/')).any(|part| {
            matches!(
                part.to_ascii_lowercase().as_str(),
                "auth"
                    | "oauth"
                    | "login"
                    | "logout"
                    | "signin"
                    | "signout"
                    | "account"
                    | "accounts"
                    | "checkout"
                    | "cart"
                    | "payment"
                    | "pay"
                    | "admin"
                    | "wp-admin"
                    | "wp-login.php"
                    | "bank"
                    | "banking"
                    | "private"
                    | "download"
                    | "delete"
                    | "reset"
            )
        })
    {
        return None;
    }
    Some((u.origin().ascii_serialization(), domain.to_owned()))
}

fn page_script(url: &str, mode: Preload) -> Option<String> {
    if mode == Preload::Off {
        return None;
    }
    let (origin, domain) = public_site(url)?;
    let config = serde_json::json!({"origin":origin,"domain":domain,"extended":mode!=Preload::Standard,"dwell":DWELL});
    Some(format!("({})({config})", include_str!("turbo.js")))
}

#[derive(Default)]
pub struct State {
    network: Network,
    hover: Option<(u64, usize, Instant)>,
    installed: Option<(u64, Preload)>,
    attempted: Option<u64>,
    requested: Option<(u64, Instant)>,
    blank: Option<Blank>,
    priority: Priority,
}

impl State {
    fn release(&mut self) {
        self.blank = None;
        self.requested = None;
    }
}

impl Browser {
    fn can_preload(&mut self) -> bool {
        self.internal_page == 0
            && permitted(
                self.prefs.preload,
                self.profiles.guest,
                self.effective_mode(),
                unsafe { IsIconic(self.h) == 0 && GetForegroundWindow() == self.h },
            )
            && resources_allow(
                policy::pressure_level(self.budget.usage_ratio()),
                self.turbo.network.poll(),
            )
    }
    fn warm_home(&self) -> bool {
        self.prefs.preload == Preload::Turbo
            && self.current().url.is_empty()
            && self.tabs.iter().all(|t| t.web.is_none())
    }
    pub fn turbo_ready(&mut self, id: u64, blank: Option<Blank>) {
        if self
            .turbo
            .requested
            .is_some_and(|(requested, start)| requested == id && start.elapsed() < HOLD)
            && self.current().id == id
            && self.warm_home()
            && self.can_preload()
        {
            self.turbo.blank = blank;
        }
    }
    pub fn turbo_hover(&mut self, a: A) {
        if self.turbo.hover.take().is_some() {
            unsafe {
                KillTimer(self.h, HOVER_TIMER);
            }
        }
        if let A::Link(i) = a {
            if self.prefs.preload != Preload::Off
                && self.prefs.tiles.get(i).is_some()
                && self.can_preload()
            {
                self.turbo.hover = Some((self.current().id, i, Instant::now()));
                unsafe {
                    SetTimer(self.h, HOVER_TIMER, DWELL, None);
                }
            }
        }
    }
    pub fn turbo_dwell(&mut self) {
        let Some((id, i, t)) = self.turbo.hover.take() else {
            return;
        };
        // A pending WM_TIMER from a previous tile must not cancel a newer dwell.
        if let Some(left) = Duration::from_millis(u64::from(DWELL)).checked_sub(t.elapsed()) {
            self.turbo.hover = Some((id, i, t));
            unsafe {
                SetTimer(self.h, HOVER_TIMER, (left.as_millis() as u32).max(10), None);
            }
            return;
        }
        if self.hover == A::Link(i)
            && self.current().id == id
            && self.current().url.is_empty()
            && self.current().web.is_none()
            && self.can_preload()
        {
            if let Some((origin, _)) = self
                .prefs
                .tiles
                .get(i)
                .and_then(|tile| public_site(&tile.url))
            {
                preconnect::warm_dns(&origin);
            }
        }
    }
    pub fn stop_hints(&mut self) {
        if let Some((id, _)) = self.turbo.installed.take() {
            if let Some(view) = self
                .tabs
                .iter()
                .find(|t| t.id == id)
                .and_then(|t| t.web.as_ref())
            {
                let _ = view.evaluate_script(STOP);
            }
        }
    }
    pub fn release_blank(&mut self) {
        self.turbo.release();
    }
    pub fn turbo_tick(&mut self) {
        self.update_priority();
        if self.prefs.preload == Preload::Off && self.turbo.network.cookie.is_some() {
            self.turbo.network = Network::default();
        }
        if !self.can_preload() {
            self.stop_hints();
            self.turbo.release();
            return;
        }
        let id = self.current().id;
        let home = self.warm_home();
        if self
            .turbo
            .requested
            .is_some_and(|(owner, start)| owner != id || start.elapsed() >= HOLD)
            || !home
        {
            self.turbo.release();
        }
        if home && self.turbo.attempted != Some(id) && self.turbo.requested.is_none() {
            if let Some(env) = self.webview_env() {
                let h = self.h;
                self.turbo.attempted = Some(id);
                self.turbo.requested = Some((id, Instant::now()));
                if start_blank(h, &env, move |c| send(h, Event::TurboReady(id, c))).is_err() {
                    self.turbo.release();
                }
            } else {
                self.start_env_warmup();
            }
        }
        let key = (id, self.prefs.preload);
        if self.turbo.installed == Some(key) {
            return;
        }
        self.stop_hints();
        let tab = self.current();
        if !tab.busy {
            if let Some(view) = tab.web.as_ref() {
                if let Some(script) = page_script(&tab.url, self.prefs.preload) {
                    let _ = view.evaluate_script(&script);
                }
                self.turbo.installed = Some(key);
            }
        }
    }

    pub fn update_priority(&mut self) {
        let enabled = self.prefs.page_priority && !self.profiles.guest;
        if !enabled && self.turbo.priority.since.is_none() && self.turbo.priority.baseline.is_none()
        {
            return;
        }
        let tab = self.current();
        let loading =
            if enabled && tab.busy && self.internal_page == 0 && unsafe { IsIconic(self.h) == 0 } {
                Some(tab.id)
            } else {
                None
            };
        let video = enabled && tab.media.playing() && tab.media.video();
        let mut bytes = 0;
        let mut running = false;
        if enabled && (loading.is_some() || video) {
            for d in &self.downloads {
                if d.running && matches!(d.kind, web::DownloadKind::Multi(_)) {
                    running = true;
                    bytes += d.speed();
                }
            }
        }
        let limit = self
            .turbo
            .priority
            .limit(Instant::now(), loading, video, running, bytes);
        self.transfers.limiter.prioritize(limit);
    }
}

#[derive(Default)]
struct Priority {
    since: Option<(u64, Instant)>,
    baseline: Option<u64>,
}
impl Priority {
    fn limit(
        &mut self,
        now: Instant,
        loading: Option<u64>,
        video: bool,
        running: bool,
        bytes: u64,
    ) -> usize {
        if self.since.map(|(id, _)| id) != loading {
            self.since = loading.map(|id| (id, now));
        }
        let burst = self
            .since
            .is_some_and(|(_, t)| now.duration_since(t) < Duration::from_secs(10));
        if !running || !(burst || video) {
            self.baseline = None;
            return 0;
        }
        // Freeze the pre-throttle estimate so each tick doesn't halve it again.
        if bytes == 0 && self.baseline.is_none() {
            return 0;
        }
        let baseline = *self.baseline.get_or_insert(bytes);
        let cap = if burst {
            baseline / 2
        } else {
            baseline / 4 * 3
        };
        cap.max(64 * 1024) as usize
    }
}

#[cfg(test)]
mod tests;
