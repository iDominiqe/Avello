//! Command-line batches only. Restored tabs remain lazy until selected.
use super::*;
use std::time::Duration;

pub const TIMER: usize = 10;
const STALL: Duration = Duration::from_secs(8);

#[derive(Default)]
pub enum State {
    #[default]
    Idle,
    Waiting,
    Loading(Instant),
}

#[derive(Debug, PartialEq)]
enum Step {
    Done,
    Wait,
    Open(usize),
}

// Limit concurrent loads separately from the number of views per UI turn.
// Tighten the limit while low on RAM, including pressure from a user-set cap.
fn limit(pressure: policy::Pressure) -> usize {
    match pressure {
        policy::Pressure::Normal => 18,
        policy::Pressure::Elevated => 4,
        policy::Pressure::Critical => 2,
    }
}

fn next(tabs: &[Tab], now: Instant, slots: usize) -> Step {
    let mut candidate = None;
    let mut loading = 0;
    for (i, t) in tabs.iter().enumerate() {
        match t.batch {
            State::Waiting if t.web.is_none() && candidate.is_none() => candidate = Some(i),
            State::Loading(start) if t.busy && now.saturating_duration_since(start) < STALL => {
                loading += 1
            }
            _ => {}
        }
    }
    match candidate {
        None => Step::Done,
        Some(_) if loading >= slots => Step::Wait,
        Some(i) => Step::Open(i),
    }
}

impl Browser {
    pub fn queue_background(&mut self, urls: Vec<String>) {
        for url in urls {
            self.next += 1;
            self.tabs.push(Tab {
                zoom: self.prefs.zoom,
                batch: State::Waiting,
                title: url.clone(),
                url,
                ..Tab::blank(self.next)
            });
        }
        self.dirty = true;
        self.advance_batch();
    }

    pub fn advance_batch(&mut self) {
        let slots = limit(policy::pressure_level(self.budget.usage_ratio()));
        let mut delay = 10;
        // Each subsequent slice yields to the Windows message loop. When a
        // tab closes or gets selected, its place in the queue disappears too.
        let pending = self
            .tabs
            .iter()
            .filter(|t| matches!(t.batch, State::Waiting))
            .count();
        let slice = if pending <= 9 { pending } else { 4 };
        for _ in 0..slice.min(slots) {
            match next(&self.tabs, Instant::now(), slots) {
                Step::Done => break,
                Step::Wait => {
                    delay = 50;
                    break;
                }
                Step::Open(i) => {
                    let url = self.tabs[i].url.clone();
                    self.create_view(i, url);
                    if self.tabs[i].web.is_some() {
                        self.tabs[i].batch = State::Loading(Instant::now());
                    }
                    if unsafe { GetQueueStatus(QS_INPUT) } & 0xffff0000 != 0 {
                        break;
                    }
                }
            }
        }
        if self.tabs.iter().any(|t| matches!(t.batch, State::Waiting)) {
            unsafe {
                SetTimer(self.h, TIMER, delay, None);
            }
        }
        self.redraw();
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn backlog_survives_reorder_close_and_stalls() {
        let now = Instant::now();
        let mut tabs: Vec<_> = (0..6).map(Tab::blank).collect();
        for t in &mut tabs[..3] {
            t.batch = State::Loading(now);
            t.busy = true;
        }
        tabs[3].batch = State::Waiting;
        tabs[4].batch = State::Waiting;
        assert_eq!(next(&tabs, now, 3), Step::Wait);
        assert_eq!(next(&tabs, now + STALL, 3), Step::Open(3));
        tabs[0].busy = false;
        tabs.remove(3);
        tabs.swap(3, 4);
        assert_eq!(next(&tabs, now, 3), Step::Open(4));
        tabs[4].batch = State::Idle;
        assert_eq!(next(&tabs, now, 3), Step::Done);
    }
    #[test]
    fn pressure_changes_concurrency_without_losing_pending_tabs() {
        use policy::Pressure::*;
        let now = Instant::now();
        let mut tabs: Vec<_> = (1..=6).map(Tab::blank).collect();
        for t in &mut tabs[..4] {
            t.batch = State::Loading(now);
            t.busy = true;
        }
        tabs[4].batch = State::Waiting;
        assert_eq!(next(&tabs, now, limit(Normal)), Step::Open(4));
        assert_eq!(next(&tabs, now, limit(Elevated)), Step::Wait);
        tabs[0].busy = false;
        assert_eq!(next(&tabs, now, limit(Elevated)), Step::Open(4));
        assert_eq!(next(&tabs, now, limit(Critical)), Step::Wait);
        tabs[4].batch = State::Idle;
        assert_eq!(next(&tabs, now, limit(Normal)), Step::Done);
    }
}
