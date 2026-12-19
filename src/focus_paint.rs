//! Native focus surfaces. All layout and hit testing use logical pixels.
use super::*;
use focus::Command::*;

impl Canvas {
    fn focus_button(&mut self, r: R, cmd: focus::Command, text: &str, primary: bool) {
        let action = A::Timer(cmd);
        let (fill, ink) = if primary {
            (
                self.accent,
                if self.accent >> 8 & 255 > 158 {
                    0x07151c
                } else {
                    0xffffff
                },
            )
        } else {
            (self.surf, self.ink)
        };
        let hover = self.hover == action;
        self.hit(r, action);
        self.fill(r, 11, if hover { mix(fill, ink, 0.14) } else { fill });
        self.text(r, text, if r.3 > 40 { 16 } else { 14 }, ink, 600, true);
    }
}

impl Browser {
    pub(super) fn focus_badge(&self, c: &mut Canvas) {
        let r = R(8, 5, 92, 28);
        let action = A::Timer(Show);
        c.hit(r, action);
        let color = if self.focus.running() || self.focus.completed {
            c.accent
        } else {
            c.dim
        };
        c.card(
            r,
            10,
            mix(c.base, color, if c.hover == action { 0.26 } else { 0.12 }),
            mix(c.base, color, 0.48),
        );
        c.icon(
            R(13, 5, 23, 28),
            if self.focus.completed {
                "\u{e73e}"
            } else if self.focus.running() {
                "\u{e916}"
            } else {
                "\u{e769}"
            },
            13,
            c.ink,
        );
        let label = if self.focus.completed {
            "Готово".to_owned()
        } else {
            self.focus.label()
        };
        c.text(R(34, 5, 60, 28), &label, 14, c.ink, 650, true);
    }

    pub(super) fn focus_entry(&self, c: &mut Canvas) {
        let R(x, y, w, _) = self.geometry().page;
        let r = R(x + w - 126, y + 13, 111, 32);
        let action = A::Timer(Show);
        c.hit(r, action);
        c.card(
            r,
            16,
            if c.hover == action {
                0x334266
            } else {
                0x142036
            },
            0x465775,
        );
        c.icon(R(r.0 + 9, r.1, 26, 32), "\u{e916}", 16, 0x94efdf);
        c.text(R(r.0 + 36, r.1, 66, 32), "Фокус", 14, 0xf4f8ff, 600, true);
    }

    pub(super) fn focus_panel(&self, c: &mut Canvas) {
        let R(l, t, w, h) = self.geometry().page;
        let x = l + w / 2 - 340;
        let y = t + h / 2 - 181;
        let timer = &self.focus;
        let history = &self.prefs.focus;
        let (today, dow) = focus::today();
        let accent = if self.prefs.light {
            mix(c.accent, 0x0b2131, 0.27)
        } else {
            mix(c.accent, 0x80ffed, 0.46)
        };
        let base = mix(c.base, c.surf, 0.22);
        let compact = timer.compact;
        let (cx, cy) = (x + if compact { 340 } else { 164 }, y + 165);
        let rail = mix(base, c.dim, 0.23);
        if compact {
            c.card(R(cx - 147, cy - 147, 294, 294), 147, base, rail);
        } else {
            c.card(R(x, y, 680, 362), 26, base, mix(base, c.dim, 0.32));
        }
        let close = if compact {
            R(cx + 155, cy - 140, 32, 32)
        } else {
            R(x + 633, y + 13, 32, 32)
        };
        if compact {
            c.fill(close, 12, base);
        }
        c.btn(close, "\u{e711}", A::Timer(Back), false);

        // Minute markers use a constant number of GDI draws at every DPI.
        c.hit(R(cx - 95, cy - 95, 190, 190), A::Timer(Dial));
        let remaining = timer.seconds(Instant::now());
        let ticks = remaining.div_ceil(timer.total.max(1));
        c.fill(
            R(cx - 113, cy - 113, 226, 226),
            113,
            mix(base, accent, 0.055),
        );
        for i in 0..60 {
            let angle = std::f32::consts::TAU * i as f32 / 60.;
            let r = if i % 5 == 0 { 5 } else { 3 };
            let dx = (125. * angle.sin()).round() as i32;
            let dy = (125. * angle.cos()).round() as i32;
            let col = if i < ticks {
                mix(accent, c.accent, i as f32 / 65.)
            } else {
                rail
            };
            c.fill(R(cx + dx - r, cy - dy - r, 2 * r, 2 * r), r, col);
        }
        c.text(
            R(cx - 100, cy - 66, 200, 26),
            if timer.rest {
                "Перерыв"
            } else {
                "Фокус"
            },
            16,
            accent,
            650,
            true,
        );
        c.text(
            R(cx - 110, cy - 43, 220, 80),
            &format!("{:02}:{:02}", remaining / 60, remaining % 60),
            60,
            c.ink,
            600,
            true,
        );
        let state = if c.hover == A::Timer(Dial) {
            if compact {
                "Показать панель"
            } else {
                "Только таймер"
            }
        } else if timer.running() {
            "Идёт отсчёт"
        } else if timer.active() {
            "На паузе"
        } else {
            "Готов к старту"
        };
        c.text(R(cx - 95, cy + 37, 190, 24), state, 14, c.dim, 500, true);
        let title = if timer.running() {
            "Пауза"
        } else if timer.active() {
            "Продолжить"
        } else if timer.rest {
            "Отдохнуть 5 минут"
        } else {
            "Начать фокус"
        };
        if compact {
            c.focus_button(R(cx - 144, cy + 160, 184, 36), Toggle, title, true);
            c.focus_button(R(cx + 49, cy + 160, 95, 36), Dial, "Панель", false);
            return;
        }
        c.text(
            R(x + 10, y + 309, 308, 28),
            "Пробел  ·  старт и пауза     Esc  ·  назад",
            12,
            c.dim,
            500,
            true,
        );
        c.fill(R(x + 323, y + 36, 1, 290), 0, rail);

        let left = x + 354;
        let selected = timer.day.unwrap_or(6);
        let values: [u32; 7] = std::array::from_fn(|i| history.minutes(today - 6 + i as u32));
        let weekday = |i: usize| (dow + i + 1) % 7;
        let names = [
            "Воскресенье",
            "Понедельник",
            "Вторник",
            "Среда",
            "Четверг",
            "Пятница",
            "Суббота",
        ];
        c.text(
            R(left, y + 26, 270, 30),
            if selected == 6 {
                "Сегодня в фокусе"
            } else {
                names[weekday(selected)]
            },
            18,
            c.ink,
            650,
            false,
        );
        c.text(
            R(left, y + 53, 264, 44),
            &format!("{} мин", values[selected]),
            30,
            accent,
            650,
            false,
        );
        let peak = values.iter().max().copied().unwrap_or(0).max(25);
        for (i, &val) in values.iter().enumerate() {
            let xx = left + i as i32 * 42;
            let height = (val as u64 * 47 / peak as u64) as i32;
            let action = A::Timer(Day(i));
            c.hit(R(xx - 3, y + 99, 40, 78), action);
            let col = if i == selected {
                accent
            } else {
                mix(accent, base, 0.33)
            };
            c.fill(
                R(xx + 3, y + 102, 28, 48),
                6,
                if c.hover == action || i == selected {
                    mix(base, accent, 0.21)
                } else {
                    mix(base, c.dim, 0.1)
                },
            );
            if val > 0 {
                let height = height.max(5);
                c.fill(R(xx + 3, y + 150 - height, 28, height), 6, col);
            }
            let day = ["Вс", "Пн", "Вт", "Ср", "Чт", "Пт", "Сб"][weekday(i)];
            c.text(
                R(xx, y + 154, 34, 20),
                day,
                12,
                if i == selected { accent } else { c.dim },
                600,
                true,
            );
        }

        if timer.active() {
            c.focus_button(R(left, y + 198, 137, 36), Reset, "Сбросить", false);
            if timer.total < 90 {
                c.focus_button(R(left + 147, y + 198, 139, 36), Extend, "+5 минут", false);
            }
        } else {
            for (i, n) in [15, 25, 50, 5].into_iter().enumerate() {
                let r = R(left + i as i32 * 74, y + 198, 64, 36);
                let action = A::Timer(Set(n));
                c.hit(r, action);
                let chosen = timer.total == n;
                let bg = if chosen {
                    mix(base, accent, 0.18)
                } else {
                    c.surf
                };
                c.card(
                    r,
                    10,
                    bg,
                    if chosen || c.hover == action {
                        accent
                    } else {
                        bg
                    },
                );
                c.text(
                    r,
                    ["15 мин", "25 мин", "50 мин", "Отдых"][i],
                    13,
                    if chosen { accent } else { c.ink },
                    600,
                    true,
                );
            }
        }
        c.focus_button(R(left, y + 250, 286, 49), Toggle, title, true);
        c.text(
            R(left, y + 309, 286, 28),
            "Ctrl + Shift + F  ·  открыть из любой вкладки",
            12,
            c.dim,
            500,
            true,
        );
    }
}
