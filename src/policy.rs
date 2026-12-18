use super::*;
use serde::{Deserialize, Serialize};
#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum Mode {
    Eco,
    #[default]
    Balanced,
    #[serde(alias = "Turbo")]
    Fast,
    Gaming,
}
impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Eco => "Экономия",
            Self::Balanced => "Баланс",
            Self::Fast => "Турбо",
            Self::Gaming => "Игровой",
        }
    }
    pub fn saves_memory(self) -> bool {
        self != Self::Fast
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pressure {
    Normal,
    Elevated,
    Critical,
}

pub fn host(url: &str) -> Option<String> {
    url::Url::parse(url).ok()?.host_str().map(str::to_owned)
}

pub fn classify_memory(load_pct: u32, avail_bytes: u64, budget: Option<(u64, u64)>) -> Pressure {
    if load_pct >= 85
        || avail_bytes < 1024 * 1024 * 1024
        || budget.is_some_and(|(used, limit)| limit > 0 && used >= limit * 8 / 10)
    {
        Pressure::Critical
    } else if load_pct >= 75
        || avail_bytes < 2 * 1024 * 1024 * 1024
        || budget.is_some_and(|(used, limit)| limit > 0 && used >= limit * 65 / 100)
    {
        Pressure::Elevated
    } else {
        Pressure::Normal
    }
}

pub fn pressure_level(budget: Option<(u64, u64)>) -> Pressure {
    let mut s = MEMORYSTATUSEX::default();
    s.dwLength = std::mem::size_of_val(&s) as u32;
    if unsafe { GlobalMemoryStatusEx(&mut s) } == 0 {
        return Pressure::Normal;
    }
    classify_memory(s.dwMemoryLoad, s.ullAvailPhys, budget)
}

#[allow(dead_code)]
pub fn pressure() -> bool {
    pressure_level(None) == Pressure::Critical
}

impl Prefs {
    pub fn protected(&self, url: &str) -> bool {
        !self.exceptions.is_empty() && host(url).is_some_and(|h| self.exceptions.contains(&h))
    }
    pub fn limits_for_mode(&self, mode: Mode, pressure: Pressure) -> (u64, u64) {
        let normal = self.delay() * 60;
        match (mode, pressure) {
            (Mode::Fast, _) => (u64::MAX, u64::MAX),
            (Mode::Gaming, _) => (20, u64::MAX),
            (Mode::Eco, Pressure::Critical) => (20, 35),
            (Mode::Eco, Pressure::Elevated) => (normal.min(35), 55),
            (Mode::Eco, Pressure::Normal) => (normal.min(60), 75),
            (Mode::Balanced, Pressure::Critical) => (normal.min(60), 90),
            (Mode::Balanced, Pressure::Elevated) => (normal.min(120), 300),
            (Mode::Balanced, Pressure::Normal) => (normal, normal + 900),
        }
    }
    #[cfg(test)]
    pub fn limits(&self, low: bool) -> (u64, u64) {
        self.limits_for_mode(
            self.mode,
            if low {
                Pressure::Critical
            } else {
                Pressure::Normal
            },
        )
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
        assert_eq!(
            p.limits_for_mode(p.mode, Pressure::Elevated),
            (35, 55)
        );
        p.mode = Mode::Balanced;
        assert_eq!(
            p.limits_for_mode(p.mode, Pressure::Elevated),
            (120, 300)
        );
        p.mode = Mode::Gaming;
        assert_eq!(p.limits(false), (20, u64::MAX));
        assert_eq!(p.limits(true), (20, u64::MAX));
        assert_eq!(
            classify_memory(76, 4 << 30, None),
            Pressure::Elevated
        );
        assert_eq!(
            classify_memory(50, 1500 << 20, None),
            Pressure::Elevated
        );
        assert_eq!(
            classify_memory(50, 4 << 30, Some((70, 100))),
            Pressure::Elevated
        );
        assert_eq!(
            classify_memory(86, 4 << 30, None),
            Pressure::Critical
        );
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
