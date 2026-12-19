//! AV-06 cockpit. Coordinates are logical pixels, shared with native edit layout.
use super::*;

impl Canvas {
    pub(super) fn signal(&self) -> u32 {
        if self.accent == 0xc43809 {
            0xff501e
        } else {
            self.accent
        }
    }
    fn shape(&self, pts: &[(i32, i32)], color: u32) {
        let points: Vec<_> = pts
            .iter()
            .map(|&(x, y)| POINT {
                x: self.p(x),
                y: self.p(y),
            })
            .collect();
        unsafe {
            let old = SelectObject(self.dc, GetStockObject(DC_BRUSH));
            let pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
            SetDCBrushColor(self.dc, rgb(color));
            Polygon(self.dc, points.as_ptr(), points.len() as i32);
            SelectObject(self.dc, old);
            SelectObject(self.dc, pen);
        }
    }
    pub(super) fn slashes(&self, x: i32, y: i32, n: i32, h: i32, col: u32) {
        for i in 0..n {
            let x = x + i * 9;
            let d = h / 2;
            self.shape(
                &[(x + d, y), (x + d + 5, y), (x + 5, y + h), (x, y + h)],
                col,
            );
        }
    }
    fn cross(&self, x: i32, y: i32) {
        self.fill(R(x - 5, y, 11, 1), 0, self.dim);
        self.fill(R(x, y - 5, 1, 11), 0, self.dim);
    }
    fn digits(&self, x: i32, y: i32, height: i32, time: &SYSTEMTIME) {
        // Seven beveled strokes, with slashed zero and a square colon.
        const MASK: [u8; 10] = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111];
        let s = |n: i32| n * height / 100;
        let digits = [
            time.wHour / 10,
            time.wHour % 10,
            time.wMinute / 10,
            time.wMinute % 10,
        ];
        for (i, d) in digits.into_iter().enumerate() {
            let x = x + s(i as i32 * 83 + if i >= 2 { 24 } else { 0 });
            let map = |a: i32, b: i32| (x + s(a), y + s(b));
            let stroke = |bit: u8, coords: &[(i32, i32)]| {
                if MASK[d as usize] & (1 << bit) != 0 {
                    self.shape(
                        &coords.iter().map(|&(a, b)| map(a, b)).collect::<Vec<_>>(),
                        self.ink,
                    );
                }
            };
            stroke(0, &[(1, 0), (70, 0), (60, 10), (11, 10)]);
            stroke(
                6,
                &[(0, 50), (10, 45), (61, 45), (71, 50), (61, 55), (10, 55)],
            );
            stroke(3, &[(1, 100), (11, 90), (60, 90), (70, 100)]);
            for (bit, a, b) in [(5, 0, 0), (1, 1, 0), (4, 0, 1), (2, 1, 1)] {
                let pts = [(0, 1), (10, 11), (10, 44), (0, 49)].map(|(u, v)| {
                    (
                        if a == 0 { u } else { 71 - u },
                        if b == 0 { v } else { 100 - v },
                    )
                });
                stroke(bit, &pts);
            }
            if d == 0 {
                self.shape(
                    &[map(10, 76), map(61, 14), map(61, 24), map(10, 86)],
                    self.ink,
                );
            }
        }
        for v in [28, 62] {
            self.fill(R(x + s(167), y + s(v), s(11), s(11)), 0, self.signal());
        }
    }
}
impl Browser {
    pub(crate) fn cyber_home_enabled(&self) -> bool {
        design::cyber(&self.prefs) && self.prefs.wallpaper == themes::IMPORTED
    }
    pub(crate) fn cyber_box(&self) -> R {
        let R(x, y, w, h) = self.geometry().page;
        let span = (w * 47 / 100).clamp(300, 704).min(w - 40);
        let left = x + (w * 30 / 100 - span / 2).max(18);
        let two = self.prefs.shortcuts
            && self.prefs.tiles.len() >= ((span / 76).clamp(3, 6)) as usize
            && h >= 550;
        let at = (h * 51 / 100).min(h - if two { 290 } else { 202 }).max(145);
        R(left, y + at, span, 58)
    }
    pub(crate) fn cyber_cols(&self) -> i32 {
        (self.cyber_box().2 / 76).clamp(3, 6)
    }
    pub(super) unsafe fn cyber_home(&self, c: &mut Canvas) {
        let R(px, py, pw, ph) = self.geometry().page;
        let search = self.cyber_box();
        let R(x, y, w, _) = search;
        let signal = c.signal();
        let color = design::colors(&self.prefs);
        let line = mix(c.base, c.ink, 0.28);
        let corner = px + pw - 27;
        let bottom = py + ph - 25;
        let light = self.prefs.light;
        for xx in [px + 23, corner] {
            for yy in [py + 23, bottom] {
                c.cross(xx, yy);
            }
        }
        let h = (w * 22 / 100).min(152).min((y - py - 112).max(42));
        let top = y - h - 64;
        let mut now = SYSTEMTIME::default();
        GetLocalTime(&mut now);
        if top > py + 65 {
            c.fill(R(x, py + 27, 9, 9), 0, signal);
            c.text(
                R(x + 17, py + 19, 175, 24),
                "A V E L L O   /   0 6",
                13,
                c.ink,
                700,
                false,
            );
            if self.prefs.resource_widget {
                let r = R(x + 164, py + 15, 230.min(w - 164), 32);
                c.hit(r, A::Page(6));
                c.text(r, &self.monitor.rows[0], 12, c.dim, 600, true);
            } else if w > 440 {
                for j in 0..3 {
                    for k in 0..10 {
                        c.fill(R(x + w - 76 + k * 8, py + 22 + j * 8, 2, 2), 0, c.dim)
                    }
                }
            }
        }
        if top > py + 41 {
            c.fill(R(x, top - 32, 112, 21), 0, signal);
            c.text(
                R(x, top - 32, 112, 21),
                if light {
                    "ARCTIC  /  06"
                } else {
                    "VOLT  /  06"
                },
                12,
                0x090a0b,
                700,
                true,
            );
            c.slashes(x + 119, top - 32, 4, 21, c.ink);
            c.fill(R(x + 168, top - 22, w - 168, 1), 0, line);
        }
        c.digits(x, top, h, &now);
        let date = format!(
            "{:02}.{:02}.{}    /    {}",
            now.wDay,
            now.wMonth,
            now.wYear,
            [
                "ВОСКРЕСЕНЬЕ",
                "ПОНЕДЕЛЬНИК",
                "ВТОРНИК",
                "СРЕДА",
                "ЧЕТВЕРГ",
                "ПЯТНИЦА",
                "СУББОТА"
            ][now.wDayOfWeek as usize]
        );
        c.text(R(x, y - 52, w, 32), &date, 14, c.ink, 600, false);
        if w > 400 {
            for k in 0..42 {
                let dx = x + w - 124 + k * 3;
                c.fill(
                    R(
                        dx,
                        y - 43,
                        if (k * 7 + 3) % 11 < 5 { 2 } else { 1 },
                        if k % 4 == 0 { 17 } else { 13 },
                    ),
                    0,
                    c.ink,
                );
            }
        }
        c.hit(search, A::HomeSearch);
        c.card(
            search,
            10,
            color.field,
            if self.home_input || c.hover == A::HomeSearch {
                signal
            } else {
                c.ink
            },
        );
        c.fill(R(x, y + 11, 4, 36), 0, signal);
        c.icon(R(x + 10, y, 41, 58), "\u{e721}", 18, c.ink);
        if !self.home_input {
            c.text(
                R(x + 56, y, w - 140, 58),
                "Поиск или адрес сайта",
                16,
                c.dim,
                500,
                false,
            );
        }
        c.fill(R(x + w - 74, y + 16, 58, 26), 4, c.surf);
        c.text(
            R(x + w - 74, y + 16, 58, 26),
            "Ctrl + L",
            12,
            c.ink,
            600,
            true,
        );
        let cap = self.tile_capacity();
        let pages = self.prefs.tiles.len().div_ceil(cap).max(1);
        let offset = (self.tile_page % pages) * cap;
        let count = (self.prefs.tiles.len() - offset).min(cap);
        if self.prefs.shortcuts {
            let cols = self.cyber_cols();
            for k in 0..=count {
                let index = offset + k;
                let tile = if k < count {
                    self.prefs.tiles.get(index)
                } else {
                    None
                };
                let a = A::Link(if tile.is_some() { index } else { usize::MAX });
                let col = k as i32 % cols;
                let ty = y + 78 + (k as i32 / cols) * 85;
                let tw = (col + 1) * (w + 8) / cols - col * (w + 8) / cols - 8;
                let tx = x + col * (w + 8) / cols;
                let r = R(tx, ty, tw, 74);
                let over = c.hover == a || self.tile_drag.is_some_and(|(i, _, _)| i == index);
                c.hit(r, a);
                c.card(
                    r,
                    8,
                    if over { c.surf } else { color.field },
                    if over { signal } else { line },
                );
                let mid = tx + tw / 2;
                let label = tile.map_or("Добавить", |t| t.title.as_str());
                if let Some(icon) = tile
                    .filter(|_| self.prefs.icons)
                    .and_then(|t| self.tile_icons.get(t))
                {
                    if icon.1 == light {
                        c.fill(
                            R(mid - 15, ty + 9, 30, 30),
                            3,
                            if light { 0x242424 } else { 0xffffff },
                        );
                    }
                    DrawIconEx(
                        c.dc,
                        c.p(mid - 12),
                        c.p(ty + 12),
                        icon.0,
                        c.p(24),
                        c.p(24),
                        0,
                        null_mut(),
                        DI_NORMAL,
                    );
                } else {
                    let mark = tile
                        .and_then(|t| LINKS.iter().position(|l| l.1 == t.url))
                        .map(|j| ["G", "▶", "GH", "P", "W"][j].to_string())
                        .unwrap_or_else(|| {
                            if tile.is_none() {
                                "+".into()
                            } else {
                                label.chars().take(1).collect()
                            }
                        });
                    c.text(
                        R(tx, ty + 3, tw, 41),
                        &mark,
                        22,
                        if over { c.accent } else { c.ink },
                        700,
                        true,
                    );
                }
                c.text(R(tx + 3, ty + 42, tw - 6, 22), label, 12, c.ink, 600, true);
                c.fill(
                    R(tx + tw - 15, ty + 5, 9, 2),
                    0,
                    if over { signal } else { line },
                );
            }
        }
        let foot = bottom - 15;
        if pages > 1 && self.prefs.shortcuts {
            let r = R(x, foot, 101, 30);
            c.hit(r, A::NextLinks);
            c.fill(r, 6, color.field);
            c.text(
                r,
                &format!("{:02} / {:02}  →", offset / cap + 1, pages),
                13,
                c.ink,
                600,
                true,
            );
        } else if ph >= 480 {
            c.slashes(x, foot + 7, 8, 16, signal);
            c.text(
                R(x + 90, foot, 220, 30),
                "AV–06    /    CYBER SERIES",
                12,
                c.dim,
                600,
                false,
            );
        }
        let r = R(corner - 187, foot, 166, 31);
        c.hit(r, A::Option(40));
        c.card(
            r,
            7,
            color.field,
            if c.hover == A::Option(40) {
                signal
            } else {
                line
            },
        );
        c.icon(R(r.0 + 6, foot, 26, 31), "\u{e790}", 14, c.accent);
        c.text(
            R(r.0 + 36, foot, 121, 31),
            "Галерея тем   ↗",
            13,
            c.ink,
            600,
            false,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cyber_palettes() {
        for (palette, light) in [(6, true), (7, false)] {
            let p = Prefs {
                palette,
                light,
                accent: 6,
                ..Default::default()
            };
            assert!(design::cyber(&p));
            assert_eq!(
                design::colors(&p).accent,
                if light { 0xc43809 } else { 0xf4fa24 }
            );
            assert_eq!(design::THEMES[palette].6, light);
        }
    }
}
