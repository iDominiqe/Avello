//! One timer per browser window. Only completed work intervals enter the profile.
use super::*;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Command {
    Show,
    Back,
    Set(u32),
    Toggle,
    Extend,
    Reset,
    Dial,
    Day(usize),
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct History {
    days: [(u32, u32); 7],
    preset: u32,
}

impl History {
    pub fn minutes(&self, day: u32) -> u32 {
        let (date, minutes) = self.days[day as usize % 7];
        if day == date {
            minutes
        } else {
            0
        }
    }

    fn record(&mut self, day: u32, minutes: u32) {
        self.days[day as usize % 7] = (day, self.minutes(day).saturating_add(minutes));
    }
}

// Gregorian day number; local calendar dates remain consecutive across DST.
fn day_number(year: u32, month: u32, day: u32) -> u32 {
    let y = year - u32::from(month <= 2);
    let m = (month + 9) % 12;
    365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + day
}

pub fn today() -> (u32, usize) {
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    (
        day_number(t.wYear.into(), t.wMonth.into(), t.wDay.into()),
        t.wDayOfWeek as usize,
    )
}

#[derive(Default)]
pub struct Timer {
    pub tab: Option<u64>,
    pub compact: bool,
    pub completed: bool,
    pub day: Option<usize>,
    source: Option<u64>,
    pub rest: bool,
    pub total: u32,
    remaining: Duration,
    deadline: Option<Instant>,
}

impl Timer {
    pub fn running(&self) -> bool {
        self.deadline.is_some()
    }
    pub fn active(&self) -> bool {
        self.running() || self.remaining != Duration::ZERO
    }
    pub fn seconds(&self, now: Instant) -> u32 {
        let d = self
            .deadline
            .map(|end| end.saturating_duration_since(now))
            .unwrap_or(self.remaining);
        if !self.active() {
            self.total * 60
        } else {
            d.as_secs() as u32 + u32::from(d.subsec_nanos() > 0)
        }
    }
    pub fn label(&self) -> String {
        let sec = self.seconds(Instant::now());
        format!("{:02}:{:02}", sec / 60, sec % 60)
    }
    fn reset(&mut self, history: &History) {
        self.deadline = None;
        self.remaining = Duration::ZERO;
        self.total = if self.rest {
            5
        } else {
            match history.preset {
                15 | 50 => history.preset,
                _ => 25,
            }
        };
    }
    fn apply(&mut self, cmd: Command, history: &mut History, now: Instant) {
        match cmd {
            Command::Dial => self.compact = !self.compact,
            Command::Day(i) if i < 7 => self.day = (self.day != Some(i)).then_some(i),
            Command::Toggle => {
                if let Some(end) = self.deadline.take() {
                    self.remaining = end.saturating_duration_since(now);
                } else {
                    if self.remaining.is_zero() {
                        self.remaining = Duration::from_secs(self.total as u64 * 60);
                    }
                    self.deadline = Some(now + self.remaining);
                }
            }
            Command::Set(n @ (5 | 15 | 25 | 50)) if !self.active() => {
                self.rest = n == 5;
                if !self.rest {
                    history.preset = n;
                }
                self.reset(history);
            }
            Command::Extend if self.active() && self.total < 90 => {
                let extra = Duration::from_secs(300);
                self.total += 5;
                self.remaining += extra;
                if let Some(end) = &mut self.deadline {
                    *end += extra;
                }
            }
            Command::Reset => self.reset(history),
            _ => {}
        }
    }
    fn finish(&mut self, history: &mut History, now: Instant, day: u32) -> bool {
        if !self.deadline.is_some_and(|end| end <= now) {
            return false;
        }
        if !self.rest {
            history.record(day, self.total);
        }
        self.rest = !self.rest;
        self.completed = true;
        self.day = None;
        self.compact = false;
        self.reset(history);
        true
    }
}

impl Browser {
    pub fn in_focus(&self) -> bool {
        self.focus.tab == Some(self.current().id)
            && self.current().url.is_empty()
            && self.current().web.is_none()
            && self.internal_page == 0
    }

    pub fn focus_action(&mut self, cmd: Command) {
        let now = Instant::now();
        self.focus.completed = false;
        if cmd == Command::Back || (cmd == Command::Show && self.in_focus()) {
            self.focus.tab = None;
            if let Some(i) = self
                .focus
                .source
                .take()
                .and_then(|id| self.tabs.iter().position(|t| t.id == id))
            {
                self.activate(i);
            }
            return;
        }
        if cmd == Command::Show {
            self.launching = false;
            self.studio.open = None;
            self.focus.day = None;
            self.focus.source = None;
            if !self.current().url.is_empty() || self.current().web.is_some() {
                self.focus.source = Some(self.current().id);
                let available = |t: &Tab| t.url.is_empty() && t.web.is_none() && !t.pinned;
                if let Some(i) = self
                    .tabs
                    .iter()
                    .position(|t| Some(t.id) == self.focus.tab && available(t))
                    .or_else(|| self.tabs.iter().position(available))
                {
                    self.activate(i);
                } else {
                    self.new_tab();
                }
                self.dirty = true;
            }
            self.focus.tab = Some(self.current().id);
            if self.focus.total == 0 {
                self.focus.reset(&self.prefs.focus);
            }
            unsafe {
                SetFocus(self.h);
            }
            if std::mem::take(&mut self.home_input) {
                self.layout(true);
            }
        } else if self.in_focus() {
            if self.finish_focus(now) {
                return;
            }
            self.focus.apply(cmd, &mut self.prefs.focus, now);
            if matches!(cmd, Command::Set(_)) {
                self.dirty = true;
            }
        }
    }

    fn finish_focus(&mut self, now: Instant) -> bool {
        if !self.focus.running() || !self.focus.finish(&mut self.prefs.focus, now, today().0) {
            return false;
        }
        self.dirty = true;
        self.notify(if self.focus.rest {
            "Фокус завершён. Время отдохнуть!"
        } else {
            "Перерыв завершён"
        });
        self.redraw();
        true
    }

    pub fn tick_focus(&mut self) {
        if !self.focus.running() || self.finish_focus(Instant::now()) {
            return;
        }
        if unsafe { IsIconic(self.h) } != 0 {
            return;
        }
        let r = RECT {
            left: 0,
            top: 0,
            right: self.px(106),
            bottom: self.px(38),
        };
        unsafe {
            InvalidateRect(self.h, &r, 0);
        }
        if self.in_focus() {
            let R(x, y, w, h) = self.geometry().page;
            let cx = x + w / 2 - if self.focus.compact { 0 } else { 176 };
            let cy = y + h / 2 - 16;
            let dial = RECT {
                left: self.px(cx - 136),
                top: self.px(cy - 136),
                right: self.px(cx + 136),
                bottom: self.px(cy + 136),
            };
            unsafe {
                InvalidateRect(self.h, &dial, 0);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Command::*;

    #[test]
    fn compact_and_history_views_do_not_interrupt_a_running_interval() {
        let mut s = Timer::default();
        let mut h = History::default();
        let now = Instant::now();
        s.reset(&h);
        s.apply(Toggle, &mut h, now);
        s.apply(Day(2), &mut h, now);
        s.apply(Dial, &mut h, now);
        assert!(s.compact && s.running());
        assert_eq!(s.day, Some(2));
        assert!(s.finish(&mut h, now + Duration::from_secs(1500), 100));
        assert!(s.completed && !s.compact && s.rest);
        assert_eq!(s.day, None);
        assert_eq!(h.minutes(100), 25);
    }

    #[test]
    fn pause_preserves_subseconds_and_extend_works_in_both_states() {
        let mut h = History::default();
        let mut s = Timer::default();
        let now = Instant::now();
        s.apply(Set(15), &mut h, now);
        s.apply(Toggle, &mut h, now);
        let pause = now + Duration::from_millis(1501);
        s.apply(Toggle, &mut h, pause);
        let later = pause + Duration::from_secs(1800);
        assert_eq!(s.seconds(later), 899);
        s.apply(Extend, &mut h, later);
        s.apply(Toggle, &mut h, later);
        s.apply(Extend, &mut h, later);
        assert_eq!(s.seconds(later), 1499);
        assert_eq!(s.seconds(later + Duration::from_millis(500)), 1498);
        s.apply(Reset, &mut h, later);
        assert_eq!(s.total, 15);
        assert!(!s.active());
        assert!(!s.finish(&mut h, later, 80));
    }

    #[test]
    fn delayed_tick_credits_once_and_rest_is_not_work() {
        let mut h = History::default();
        let mut s = Timer::default();
        let now = Instant::now();
        s.apply(Set(50), &mut h, now);
        s.apply(Toggle, &mut h, now);
        s.apply(Set(5), &mut h, now);
        assert!(!s.finish(&mut h, now + Duration::from_secs(2999), 90));
        let end = now + Duration::from_secs(3002);
        assert!(s.finish(&mut h, end, 90));
        assert!(!s.finish(&mut h, end, 90));
        assert!(s.rest && !s.running());
        s.apply(Toggle, &mut h, end);
        assert!(s.finish(&mut h, end + Duration::from_secs(300), 90));
        assert_eq!(h.minutes(90), 50);
        assert_eq!(s.total, 50);
        assert!(!s.rest);
    }

    #[test]
    fn local_week_handles_leap_day_year_rollover_and_old_slots() {
        let mut h = History::default();
        let today = day_number(2024, 3, 1);
        assert_eq!(today - day_number(2024, 2, 28), 2);
        assert_eq!(day_number(2026, 1, 1) - day_number(2025, 12, 31), 1);
        h.record(today - 7, 50);
        h.record(today, 15);
        h.record(today, 25);
        assert_eq!(h.minutes(today), 40);
        assert_eq!(h.minutes(today - 7), 0);
        assert_eq!(h.minutes(today + 7), 0);
    }

    #[test]
    fn profile_roundtrip_and_extension_limit() {
        let mut h = History::default();
        let mut s = Timer::default();
        let now = Instant::now();
        s.apply(Set(25), &mut h, now);
        s.apply(Toggle, &mut h, now);
        for _ in 0..25 {
            s.apply(Extend, &mut h, now);
        }
        assert_eq!(s.total, 90);
        assert!(s.finish(&mut h, now + Duration::from_secs(5400), 100));
        let saved: History = serde_json::from_str(&serde_json::to_string(&h).unwrap()).unwrap();
        assert_eq!(saved.minutes(100), 90);
        assert_eq!(saved.preset, 25);
        let old: Prefs = serde_json::from_str("{}").unwrap();
        assert_eq!(old.focus.minutes(100), 0);
    }
}
