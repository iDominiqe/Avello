//! Shared logical geometry for the native edit, suggestion window, tabs and hit targets.
use super::*;

#[derive(Clone, Copy)]
pub struct Toolbar {
    pub bar: R,
    pub edit: R,
    pub step: i32,
    pub tools: i32,
}

impl Toolbar {
    pub fn new(w: i32) -> Self {
        let step = if w >= 970 { 34 } else { 30 };
        let left = 10 + step * 4;
        let tools = w - 12 - step * 6 - 6;
        let width = (tools - left - 10).max(120);
        Self {
            bar: R(left, 41, width, 32),
            edit: R(left + 36, 48, (width - 102).max(40), 19),
            step,
            tools,
        }
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Span {
    pub x: i32,
    pub width: i32,
}

impl Span {
    fn between(self, end: Self, p: f32) -> Self {
        let lerp = |a: i32, b: i32| a + ((b - a) as f32 * p).round() as i32;
        Self {
            x: lerp(self.x, end.x),
            width: lerp(self.width, end.width),
        }
    }
}

#[derive(Default)]
pub struct Strip {
    width: i32,
    count: usize,
    first: usize,
    pub closing: Option<Span>,
    pitch: i32,
    ids: Vec<u64>,
    origins: Vec<Span>,
    current: Vec<Span>,
    active: u64,
    from: Span,
    pub marker: Span,
    pub add: i32,
    add_from: i32,
}

impl Strip {
    pub fn left(w: i32) -> i32 {
        if w < 970 {
            44
        } else {
            108
        }
    }
    pub fn visible(&self) -> impl Iterator<Item = (usize, Span)> + '_ {
        self.current
            .iter()
            .copied()
            .enumerate()
            .map(|(n, span)| (self.first + n, span))
    }
    pub fn overflow(&self, count: usize) -> bool {
        self.ids.len() < count
    }

    // Snapshot the last painted positions by stable tab ID. Interrupting an animation
    // starts the next one where the user actually saw each tab.
    pub fn update(&mut self, w: i32, tabs: &[Tab], active: usize, animate: bool) -> bool {
        let left = Self::left(w);
        let space = (w - left - 208).max(1);
        let slots = ((space / 106).max(1) as usize).min(tabs.len());
        let pitch = (space / slots as i32).min(224);
        let first = self
            .first
            .min(active)
            .max((active + 1).saturating_sub(slots))
            .min(tabs.len() - slots);
        let slice = &tabs[first..first + slots];
        let id = tabs[active].id;
        if self.width == w
            && self.count == tabs.len()
            && self.pitch == pitch
            && self.first == first
            && self.active == id
            && self.ids.iter().copied().eq(slice.iter().map(|t| t.id))
        {
            return false;
        }
        let glide = animate && self.width == w && !self.ids.is_empty();
        self.closing = if glide && tabs.len() < self.count {
            self.ids
                .iter()
                .position(|id| !slice.iter().any(|t| t.id == *id))
                .map(|i| self.current[i])
        } else {
            None
        };
        self.count = tabs.len();
        self.origins.clear();
        for (n, t) in slice.iter().enumerate() {
            let x = left + n as i32 * pitch;
            let prev = self
                .ids
                .iter()
                .position(|&old| old == t.id)
                .map(|i| self.current[i]);
            self.origins.push(prev.unwrap_or(Span { x, width: 0 }));
        }
        self.from = self.marker;
        self.add_from = self.add;
        self.active = id;
        self.width = w;
        self.pitch = pitch;
        self.first = first;
        self.ids.clear();
        self.ids.extend(slice.iter().map(|t| t.id));
        self.current.resize(slots, Span::default());
        self.sample(if glide { 0. } else { 1. });
        if !glide {
            // A resize can interrupt a transition with the shared timer still active.
            self.origins.clone_from(&self.current);
            self.from = self.marker;
            self.add_from = self.add;
        }
        glide
    }
    pub fn sample(&mut self, p: f32) {
        let left = Self::left(self.width);
        let mut x = left;
        for (n, slot) in self.current.iter_mut().enumerate() {
            let end = Span {
                x,
                width: self.pitch - 5,
            };
            *slot = self.origins[n].between(end, p);
            if self.ids[n] == self.active {
                self.marker = self.from.between(end, p);
            }
            x += self.pitch;
        }
        self.add = self.add_from + ((x - self.add_from) as f32 * p).round() as i32;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn header_fits_at_every_supported_width() {
        let tabs: Vec<_> = (1..=90).map(Tab::blank).collect();
        let mut strip = Strip::default();
        for w in [790, 800, 969, 970, 1280, 1920, 4096] {
            let b = Toolbar::new(w);
            assert!(b.edit.2 >= 300);
            assert!(b.bar.0 + b.bar.2 < b.tools);
            assert!(b.tools + 6 * b.step <= w);
            for n in 1..=90 {
                strip.update(w, &tabs[..n], n - 1, false);
                assert!(strip.visible().any(|(i, _)| i == n - 1));
                assert!(strip
                    .visible()
                    .all(|(_, r)| r.width >= 101 && r.x + r.width <= strip.add));
                assert!(strip.add + 30 < w - 156);
            }
        }
    }

    #[test]
    fn overflow_does_not_jump_on_selection() {
        let tabs: Vec<_> = (1..=20).map(Tab::blank).collect();
        let mut s = Strip::default();
        s.update(980, &tabs, 19, false);
        let first = s.first;
        assert!(s.overflow(tabs.len()));
        s.update(980, &tabs, first, true);
        s.sample(1.);
        assert_eq!(s.first, first);
        assert_eq!(s.marker.x, Strip::left(980));
    }

    #[test]
    fn transition_uses_identity_and_resumes_in_place() {
        let mut tabs: Vec<_> = (1..=4).map(Tab::blank).collect();
        let mut s = Strip::default();
        s.update(1024, &tabs, 0, true);
        let last = s.current[3];
        tabs.remove(1);
        assert!(s.update(1024, &tabs, 2, true));
        assert_eq!(s.current[2], last);
        assert!(s.closing.is_some());
        s.sample(0.45);
        let halfway = s.current[2];
        tabs.swap(2, 0);
        s.update(1024, &tabs, 0, true);
        assert_eq!(s.current[0], halfway);
        s.sample(1.);
        assert_eq!(s.marker, s.current[0]);
        tabs.push(Tab::blank(9));
        s.update(1024, &tabs, 3, true);
        assert_eq!(s.current[3].width, 0);
        s.sample(1.);
        assert_eq!(s.current[3], s.marker);
        assert!(s.closing.is_none());
        s.update(810, &tabs, 3, true);
        let snapped = s.current.clone();
        s.sample(0.1);
        assert_eq!(s.current, snapped);
    }
}
