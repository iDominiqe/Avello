use super::*;
use serde::{Deserialize, Serialize};
#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub enum Mode {
    Eco,
    #[default]
    Balanced,
    Fast,
}
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Eco => "Экономия",
            Self::Balanced => "Баланс",
            Self::Fast => "Максимум",
        }
    }
    pub fn next(self) -> Self {
        match self {
            Self::Balanced => Self::Eco,
            Self::Eco => Self::Fast,
            Self::Fast => Self::Balanced,
        }
    }
}
pub fn host(url: &str) -> Option<String> {
    url::Url::parse(url).ok()?.host_str().map(str::to_owned)
}
pub fn pressure() -> bool {
    let mut s = MEMORYSTATUSEX::default();
    s.dwLength = std::mem::size_of_val(&s) as u32;
    unsafe {
        GlobalMemoryStatusEx(&mut s) != 0
            && (s.dwMemoryLoad >= 85 || s.ullAvailPhys < 1024 * 1024 * 1024)
    }
}
impl Prefs {
    pub fn protected(&self, url: &str) -> bool {
        !self.exceptions.is_empty() && host(url).is_some_and(|h| self.exceptions.contains(&h))
    }
    pub fn limits(&self, low: bool) -> (u64, u64) {
        let normal = self.delay() * 60;
        match (self.mode, low) {
            (Mode::Fast, _) => (u64::MAX, u64::MAX),
            (Mode::Eco, true) => (20, 35),
            (Mode::Eco, false) => (normal.min(60), 75),
            (Mode::Balanced, true) => (normal.min(60), 90),
            (Mode::Balanced, false) => (normal, normal + 900),
        }
    }
}
impl Tab {
    pub fn check_sleep(&mut self, h: HWND) {
        let Some(v) = &self.web else { return };
        let id = self.id;
        let epoch = self.idle;
        let hwnd = h as usize;
        self.probe = Some(Instant::now());
        if v.evaluate_script_with_callback("window.__avelloCanSleep?.() === true", move |value| {
            send(hwnd as HWND, Event::Checked(id, epoch, value == "true"))
        })
        .is_err()
        {
            self.probe = None;
            self.idle = Instant::now();
        }
    }
    pub fn can_discard(&self, limit: u64) -> bool {
        !self.visited
            && self.asleep
            && !self.pending
            && !self.busy
            && !self.pinned
            && self.idle.elapsed().as_secs() >= limit
            && allowed(&self.url)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn adaptive() {
        let mut p = Prefs::default();
        assert_eq!(p.limits(false), (300, 1200));
        assert_eq!(p.limits(true), (60, 90));
        p.mode = Mode::Eco;
        assert_eq!(p.limits(false), (60, 75));
        p.mode = Mode::Fast;
        assert_eq!(p.limits(true).0, u64::MAX);
    }
    #[test]
    fn protection() {
        let mut p = Prefs::default();
        p.exceptions.push("example.com".into());
        assert!(p.protected("https://EXAMPLE.COM/path"));
        assert!(!p.protected("https://example.com.evil/"));
        let mut t = Tab::blank(1);
        t.url = "https://example.com/".into();
        t.asleep = true;
        assert!(t.can_discard(0));
        t.visited = true;
        assert!(!t.can_discard(0));
    }
}
