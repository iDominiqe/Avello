use super::*;
use studio::Cmd::*;

impl Canvas {
    fn choice(&mut self, r: R, s: &str, cmd: studio::Cmd, on: bool) {
        let a = A::Studio(cmd);
        self.hit(r, a);
        let bg = if on {
            mix(self.base, self.accent, 0.19)
        } else if self.hover == a {
            self.surf
        } else {
            mix(self.base, self.surf, 0.55)
        };
        self.card(r, 9, bg, if on { self.accent } else { bg });
        self.text(r, s, 13, if on { self.accent } else { self.ink }, 600, true);
    }
}

impl Browser {
    pub(super) fn rail_hint(&self, hover: A) -> Option<&str> {
        match hover {
            A::Studio(Pin(i)) => Some(&self.prefs.studio.pins.get(i)?.title),
            A::Studio(Add) => Some("Закрепить сайт на панели"),
            A::Studio(Next) => Some("Следующие сайты"),
            A::Studio(Sets) => Some("Наборы вкладок"),
            A::Studio(Game) => Some("Оформление Game · Ctrl+Shift+G"),
            A::Studio(Show) => Some("Студия Avello · Ctrl+Shift+A"),
            A::Timer(focus::Command::Show) => Some("Фокус · Ctrl+Shift+F"),
            _ => None,
        }
    }
    pub(super) fn draw_rail(&self, c: &mut Canvas) {
        let cfg = &self.prefs.studio;
        let bottom = self.hgt - 8;
        c.fill(R(6, 76, 44, bottom - 76), 15, mix(c.base, c.surf, 0.26));
        c.btn(R(10, 81, 36, 36), "\u{e710}", A::New, false);
        c.fill(R(16, 122, 24, 1), 0, mix(c.base, c.dim, 0.32));
        let slots = self.rail_slots();
        let pages = cfg.pins.len().div_ceil(slots).max(1);
        let start = (self.studio.page % pages) * slots;
        let mut y = 131;
        for (i, t) in cfg.pins.iter().enumerate().skip(start).take(slots) {
            let r = R(10, y, 36, 36);
            let a = A::Studio(Pin(i));
            c.hit(r, a);
            let active = self.site_tab().url == t.url;
            c.fill(
                r,
                12,
                if active || c.hover == a {
                    mix(c.surf, c.accent, 0.22)
                } else {
                    c.surf
                },
            );
            if active {
                c.fill(R(6, y + 8, 3, 20), 1, c.accent)
            }
            if let Some(icon) = self.studio.icons.get(t).filter(|_| self.prefs.icons) {
                unsafe {
                    DrawIconEx(
                        c.dc,
                        c.p(18),
                        c.p(y + 8),
                        icon.0,
                        c.p(20),
                        c.p(20),
                        0,
                        null_mut(),
                        DI_NORMAL,
                    );
                }
            } else {
                c.text(r, &start::monogram(t), 16, c.ink, 600, true)
            }
            y += 42;
        }
        c.btn(R(10, y, 36, 36), "\u{e718}", A::Studio(Add), false);
        if pages > 1 {
            c.btn(R(10, y + 38, 36, 36), "\u{e76c}", A::Studio(Next), false)
        }
        for (j, (icon, a, on)) in [
            ("\u{e8f1}", A::Studio(Sets), false),
            (
                "\u{e916}",
                A::Timer(focus::Command::Show),
                self.focus.active(),
            ),
            ("\u{e7fc}", A::Studio(Game), cfg.game),
            ("\u{e790}", A::Studio(Show), self.in_studio()),
        ]
        .into_iter()
        .enumerate()
        {
            c.btn(R(10, bottom - 40 * (4 - j as i32), 36, 36), icon, a, on)
        }
    }
    pub(super) fn studio_entry(&self, c: &mut Canvas) {
        let R(x, y, w, _) = self.geometry().page;
        let r = R(x + w - 227, y + 13, 94, 32);
        c.choice(r, "Студия", Show, false);
        if !self.prefs.studio.note.is_empty() {
            let r = R(x + 16, y + 13, (w / 2 - 194).clamp(100, 340), 32);
            c.choice(r, &self.prefs.studio.note, Note, false)
        }
    }
    pub(super) fn studio_panel(&self, c: &mut Canvas) {
        let R(l, t, w, h) = self.geometry().page;
        let cfg = &self.prefs.studio;
        let width = (w - 24).min(662);
        let x = l + (w - width) / 2;
        let y = t + (h - 364) / 2;
        c.card(R(x, y, width, 364), 22, c.base, mix(c.surf, c.accent, 0.34));
        c.text(
            R(x + 22, y + 9, 214, 40),
            "Студия Avello",
            22,
            c.ink,
            600,
            false,
        );
        c.choice(
            R(x + width - 282, y + 14, 108, 30),
            "Обычный",
            Mode(false),
            !cfg.game,
        );
        c.choice(
            R(x + width - 169, y + 14, 108, 30),
            "Game",
            Mode(true),
            cfg.game,
        );
        c.btn(
            R(x + width - 47, y + 12, 34, 34),
            "\u{e711}",
            A::Studio(Close),
            false,
        );
        let step = (width - 32) / 4;
        for i in 0..8 {
            let xx = x + 19 + (i % 4) * step;
            let yy = y + 58 + (i / 4) * 94;
            let n = if i == 7 {
                0
            } else {
                studio::FIRST + i as usize
            };
            let r = R(xx, yy, step - 6, 88);
            let a = A::Studio(Wall(n));
            c.hit(r, a);
            let chosen = self.prefs.wallpaper == n;
            c.card(
                r,
                9,
                c.surf,
                if chosen {
                    c.accent
                } else if c.hover == a {
                    c.dim
                } else {
                    c.surf
                },
            );
            if let Some(buf) = self.studio.thumbs.get(i as usize).filter(|b| !b.is_empty()) {
                let mut info = BITMAPINFO::default();
                info.bmiHeader = BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: 144,
                    biHeight: -81,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                };
                unsafe {
                    StretchDIBits(
                        c.dc,
                        c.p(xx + 4),
                        c.p(yy + 4),
                        c.p(step - 14),
                        c.p(57),
                        0,
                        0,
                        144,
                        81,
                        buf.as_ptr() as _,
                        &info,
                        DIB_RGB_COLORS,
                        SRCCOPY,
                    );
                }
            } else {
                c.icon(R(xx, yy + 4, step - 6, 57), "\u{eb9f}", 22, c.dim)
            }
            c.text(
                R(xx, yy + 61, step - 6, 24),
                if n == 0 {
                    "Исходный"
                } else {
                    start::name(n)
                },
                13,
                if chosen { c.accent } else { c.ink },
                600,
                true,
            );
        }
        for (i, s) in studio::CLOCKS.iter().enumerate() {
            c.choice(
                R(x + 19 + step * i as i32, y + 252, step - 6, 34),
                s,
                Clock(i),
                cfg.clock == i,
            )
        }
        c.text(R(x + 21, y + 302, 65, 38), "Акцент", 14, c.dim, 500, false);
        for i in 0..design::ACCENTS {
            let col = design::accent(&self.prefs, i);
            let xx = x + 90 + i as i32 * 31;
            let a = A::Studio(Accent(i));
            c.hit(R(xx - 4, y + 306, 30, 30), a);
            if self.prefs.accent == i || c.hover == a {
                c.fill(R(xx - 3, y + 307, 28, 28), 14, c.ink);
                c.fill(R(xx - 1, y + 309, 24, 24), 12, c.base)
            }
            c.fill(R(xx + 1, y + 311, 20, 20), 10, col)
        }
        c.choice(
            R(x + width - 334, y + 304, 100, 34),
            "Заметка",
            Note,
            !cfg.note.is_empty(),
        );
        c.choice(
            R(x + width - 228, y + 304, 100, 34),
            "Панель",
            Rail,
            cfg.rail,
        );
        c.choice(R(x + width - 122, y + 304, 100, 34), "Готово", Close, true);
    }
    pub(super) fn clock_widget(
        &self,
        c: &mut Canvas,
        mid: i32,
        cy: i32,
        now: &SYSTEMTIME,
        date: &str,
    ) {
        let style = self.prefs.studio.clock;
        let y = cy - 148;
        c.hit(R(mid - 159, y, 318, 122), A::Studio(Show));
        c.fill(R(mid - 159, y, 318, 122), 20, c.base);
        let time = format!("{:02}:{:02}", now.wHour, now.wMinute);
        if style == 1 {
            for (i, ch) in time.chars().enumerate() {
                let r = R(mid - 137 + i as i32 * 56, y + 11, 50, 68);
                if i != 2 {
                    c.fill(r, 10, c.surf)
                }
                c.text(
                    r,
                    &ch.to_string(),
                    43,
                    if i < 2 { c.ink } else { c.accent },
                    600,
                    true,
                )
            }
            c.text(R(mid - 151, y + 82, 302, 29), date, 15, c.dim, 500, true)
        } else {
            c.text(R(mid - 141, y + 3, 282, 67), &time, 48, c.ink, 600, true);
            if style == 2 {
                for (i, s) in ["Пн", "Вт", "Ср", "Чт", "Пт", "Сб", "Вс"]
                    .iter()
                    .enumerate()
                {
                    let r = R(mid - 136 + i as i32 * 40, y + 73, 32, 32);
                    let on = (i + 1) % 7 == now.wDayOfWeek as usize;
                    if on {
                        c.fill(r, 10, c.surf)
                    }
                    c.text(r, s, 14, if on { c.accent } else { c.dim }, 600, true)
                }
            } else {
                let mut utc = SYSTEMTIME::default();
                unsafe { windows_sys::Win32::System::SystemInformation::GetSystemTime(&mut utc) };
                for (i, (s, offset)) in [("UTC", 0), ("Дубай", 4), ("Токио", 9)]
                    .into_iter()
                    .enumerate()
                {
                    let x = mid - 150 + i as i32 * 100;
                    c.text(R(x, y + 65, 100, 20), s, 13, c.dim, 500, true);
                    c.text(
                        R(x, y + 85, 100, 27),
                        &format!("{:02}:{:02}", (utc.wHour + offset) % 24, utc.wMinute),
                        17,
                        c.accent,
                        600,
                        true,
                    )
                }
            }
        }
    }
}
