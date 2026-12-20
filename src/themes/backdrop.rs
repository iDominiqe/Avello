use super::*;
pub const TIMER: usize = 53;
#[derive(Default)]
pub struct Backdrop {
    player: Option<video::Player>,
    pub frame: Option<video::Frame>,
    pub offset: (f32, f32),
    target: (f32, f32),
    ticking: bool,
}
impl Backdrop {
    fn stop(&mut self, h: HWND) {
        if self.ticking {
            unsafe {
                KillTimer(h, TIMER);
            }
            self.ticking = false;
        }
    }
    fn tick(&mut self, h: HWND) {
        if !self.ticking {
            unsafe {
                self.ticking = SetTimer(h, TIMER, 32, None) != 0;
            }
        }
    }
    pub fn clear(&mut self, h: HWND) {
        self.stop(h);
        *self = Self::default();
    }
    fn advance(&mut self) -> bool {
        let step = |a: f32, b: f32| {
            if (b - a).abs() < 0.28 {
                b
            } else {
                a + (b - a) * 0.24
            }
        };
        let next = (
            step(self.offset.0, self.target.0),
            step(self.offset.1, self.target.1),
        );
        let moved = next != self.offset;
        self.offset = next;
        moved
    }
}
impl Browser {
    fn live_home(&self) -> bool {
        self.internal_page == 0
            && self.current().web.is_none()
            && self.current().url.is_empty()
            && !self.launching
            && self.prefs.motion
            && !matches!(
                self.effective_mode(),
                policy::Mode::Eco | policy::Mode::Gaming
            )
            && unsafe { IsIconic(self.h) == 0 && GetForegroundWindow() == self.h }
    }
    pub fn depth(&self) -> i32 {
        if !self.prefs.parallax
            || !self.prefs.motion
            || self.prefs.wallpaper == start::PLAIN
            || !self.prefs.video_path.is_empty()
            || matches!(
                self.effective_mode(),
                policy::Mode::Eco | policy::Mode::Gaming
            )
        {
            return 0;
        }
        self.prefs.skin().map_or(10, |s| s.depth as i32)
    }
    pub fn home_pointer(&mut self, x: i32, y: i32) {
        if self.internal_page != 0
            || self.current().web.is_some()
            || self.depth() == 0
            || !self.live_home()
        {
            return;
        }
        let R(l, t, w, h) = self.area;
        let d = self.depth() as f32;
        let target = if x < l || y < t || (x - l) >= w || (y - t) >= h {
            (0., 0.)
        } else {
            (
                d * ((x - l) as f32 * 2. / w as f32 - 1.),
                d * ((y - t) as f32 * 2. / h as f32 - 1.),
            )
        };
        if target != self.backdrop.target {
            self.backdrop.target = target;
            self.backdrop.tick(self.h);
        }
    }
    pub fn sync_backdrop(&mut self) {
        if !self.live_home() {
            self.backdrop.clear(self.h);
            return;
        }
        let file = &self.prefs.video_path;
        if self
            .backdrop
            .player
            .as_ref()
            .is_some_and(|p| p.file != *file)
            || (self.depth() == 0 && file.is_empty())
        {
            self.backdrop.clear(self.h);
        }
        if !file.is_empty() && self.backdrop.player.is_none() {
            self.backdrop.clear(self.h);
            self.backdrop.player = Some(video::Player::open(file));
            self.backdrop.tick(self.h);
        }
    }
    pub fn backdrop_step(&mut self) {
        if !self.backdrop.ticking {
            return;
        }
        self.sync_backdrop();
        let mut dirty = self.backdrop.advance();
        if let Some(player) = &self.backdrop.player {
            match player.frames.try_recv() {
                Ok(f) => {
                    self.backdrop.frame = Some(f);
                    dirty = true;
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.backdrop.clear(self.h);
                    self.prefs.video_path.clear();
                    self.dirty = true;
                    self.settings_cache = None;
                    self.notify("Нужен локальный MP4 до 1080p и Media Foundation");
                    self.redraw();
                    return;
                }
                _ => {}
            }
        } else if self.backdrop.target == self.backdrop.offset {
            self.backdrop.stop(self.h);
        }
        if dirty {
            let R(x, y, w, h) = self.area;
            unsafe {
                InvalidateRect(
                    self.h,
                    &RECT {
                        left: x,
                        top: y,
                        right: x + w,
                        bottom: y + h,
                    },
                    0,
                );
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn depth_settles_and_stops() {
        let mut b = Backdrop {
            target: (20., -8.),
            ..Default::default()
        };
        for _ in 0..32 {
            b.advance();
        }
        assert_eq!(b.offset, b.target);
        assert!(!b.advance());
    }
}
