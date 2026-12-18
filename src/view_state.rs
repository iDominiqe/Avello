//! State belongs to a single WebView, and moves with its tab on reorder.
use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static SET_VISIBLE_CALLS: AtomicUsize = AtomicUsize::new(0);
static SET_BOUNDS_CALLS: AtomicUsize = AtomicUsize::new(0);
static SET_MEMORY_CALLS: AtomicUsize = AtomicUsize::new(0);
static ACTIVATE_CALLS: AtomicUsize = AtomicUsize::new(0);

pub fn count_activate() {
    ACTIVATE_CALLS.fetch_add(1, Ordering::Relaxed);
}

pub fn trace_snapshot() -> [usize; 4] {
    [
        SET_VISIBLE_CALLS.load(Ordering::Relaxed),
        SET_BOUNDS_CALLS.load(Ordering::Relaxed),
        SET_MEMORY_CALLS.load(Ordering::Relaxed),
        ACTIVATE_CALLS.load(Ordering::Relaxed),
    ]
}

pub fn write_trace_if_requested() {
    let Ok(dest) = std::env::var("AVELLO_VIEW_TRACE") else {
        return;
    };
    let [vis, bounds, mem, act] = trace_snapshot();
    let _ = std::fs::write(
        dest,
        format!("set_visible={vis}\nset_bounds={bounds}\nset_memory={mem}\nactivates={act}\n"),
    );
}

#[derive(Default)]
pub(crate) struct ViewState {
    visible: Option<bool>,
    low: Option<bool>,
    bounds: Option<R>,
}

// An error can mean that only part of a native operation succeeded. Invalidate
// the entry so even a request for the old value will be sent again.
fn apply<T: Copy + Eq>(last: &mut Option<T>, value: T, update: impl FnOnce() -> bool) {
    if *last != Some(value) {
        *last = update().then_some(value);
    }
}

impl ViewState {
    pub fn hidden(area: R) -> Self {
        Self {
            visible: Some(false),
            // Newly constructed WebView2 instances start with Normal memory usage level.
            low: Some(false),
            bounds: Some(area),
        }
    }
    fn show(&mut self, v: &WebView, visible: bool) {
        apply(&mut self.visible, visible, || {
            SET_VISIBLE_CALLS.fetch_add(1, Ordering::Relaxed);
            v.set_visible(visible).is_ok()
        });
    }
    fn memory(&mut self, v: &WebView, low: bool) {
        apply(&mut self.low, low, || {
            SET_MEMORY_CALLS.fetch_add(1, Ordering::Relaxed);
            v.set_memory_usage_level(if low {
                wry::MemoryUsageLevel::Low
            } else {
                wry::MemoryUsageLevel::Normal
            })
            .is_ok()
        });
    }
}

impl Tab {
    pub fn resize_view(&mut self, area: R) {
        if let Some(v) = &self.web {
            apply(&mut self.view_state.bounds, area, || {
                SET_BOUNDS_CALLS.fetch_add(1, Ordering::Relaxed);
                v.set_bounds(area.bounds()).is_ok()
            });
        }
    }

    pub fn memory_target(&mut self, low: bool) {
        if let Some(v) = &self.web {
            self.view_state.memory(v, low);
        }
    }

    pub fn reveal(&mut self) {
        if let Some(v) = &self.web {
            self.view_state.memory(v, false);
            self.view_state.show(v, true);
        }
    }

    pub fn hide(&mut self, saver: bool, prefs: &Prefs) {
        if self.view_state.visible == Some(false) && (!saver || self.view_state.low == Some(true)) {
            return;
        }
        if let Some(v) = &self.web {
            self.view_state.show(v, false);
            let want_low = saver && !prefs.protected(&self.url);
            self.view_state.memory(v, want_low);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_two_tabs_does_not_reapply_background_settings() {
        for n in [2, 10, 30] {
            let area = R(6, 76, 1024, 640);
            let mut states: Vec<_> = (0..n).map(|_| ViewState::hidden(area)).collect();
            for (i, state) in states.iter_mut().enumerate() {
                state.visible = Some(i == 0);
                state.low = Some(i != 0);
            }
            let mut calls = [0; 3];
            for (i, state) in states.iter_mut().enumerate() {
                apply(&mut state.visible, i == 1, || {
                    calls[0] += 1;
                    true
                });
                apply(&mut state.low, i != 1, || {
                    calls[1] += 1;
                    true
                });
                apply(&mut state.bounds, area, || {
                    calls[2] += 1;
                    true
                });
            }
            assert_eq!(calls, [2, 2, 0]);
        }
    }

    #[test]
    fn fresh_hidden_view_reveal_skips_redundant_memory_and_bounds() {
        let area = R(6, 76, 1280, 720);
        let mut state = ViewState::hidden(area);
        let mut calls = [0; 3];
        apply(&mut state.visible, true, || {
            calls[0] += 1;
            true
        });
        apply(&mut state.low, false, || {
            calls[1] += 1;
            true
        });
        apply(&mut state.bounds, area, || {
            calls[2] += 1;
            true
        });
        assert_eq!(calls, [1, 0, 0]);
    }

    #[test]
    fn retry_after_failure_and_restore_full_width() {
        let full = R(6, 76, 1024, 640);
        let half = R(6, 76, 507, 640);
        let mut state = ViewState::hidden(full);
        apply(&mut state.bounds, half, || false);
        assert!(state.bounds.is_none());
        apply(&mut state.bounds, half, || true);
        apply(&mut state.bounds, half, || panic!("unchanged split"));
        apply(&mut state.bounds, full, || true);
        assert_eq!(state.bounds, Some(full));
        apply(&mut state.visible, true, || false);
        assert!(state.visible.is_none());
        apply(&mut state.visible, false, || true);
        assert_eq!(state.visible, Some(false));
    }

    #[test]
    fn reorder_keeps_view_state_with_tab() {
        let a = R(6, 76, 1000, 600);
        let mut tabs = vec![Tab::blank(1), Tab::blank(2), Tab::blank(3)];
        tabs[0].view_state = ViewState {
            visible: Some(true),
            low: Some(false),
            bounds: Some(a),
        };
        tabs[1].view_state = ViewState {
            visible: Some(false),
            low: Some(true),
            bounds: Some(a),
        };
        tabs[2].view_state = ViewState {
            visible: Some(false),
            low: Some(true),
            bounds: Some(a),
        };
        let mut active = 0usize;
        profile::reorder(&mut tabs, &mut active, 2, 0);
        assert_eq!(tabs[active].id, 1);
        assert_eq!(tabs[active].view_state.visible, Some(true));
        assert_eq!(tabs[0].id, 3);
        assert_eq!(tabs[0].view_state.visible, Some(false));
        assert_eq!(tabs[0].view_state.low, Some(true));
    }
}
