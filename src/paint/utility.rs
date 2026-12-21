//! Shared surfaces for Avello pages, including search results and compact lists.
use super::*;

fn setting_icon(key: usize) -> &'static str {
    match key {
        0 | 9 | 40 => "\u{e790}",
        51 => "\u{e70f}",
        1 | 27 | 28 => "\u{e72c}",
        2 => "\u{e721}",
        3 => "\u{e8a3}",
        4 | 5 | 31 => "\u{e80a}",
        6 | 29 | 35 => "\u{e945}",
        7 => "\u{e81c}",
        8 => "\u{e74d}",
        10 => "\u{e768}",
        11 | 22 | 42 | 50 => "\u{e8a7}",
        13 => "\u{e708}",
        14 => "\u{e7a7}",
        15 | 38 => "\u{e72e}",
        16 => "\u{e8bd}",
        24 => "\u{e8d7}",
        25 => "\u{e74c}",
        26 => "\u{e77b}",
        30 => "\u{e896}",
        32 | 33 | 34 | 39 => "\u{e9d9}",
        41 | 49 | 52 => "\u{e774}",
        43 | 47 | 48 => "\u{e8fd}",
        44 => "\u{e8d2}",
        45 | 46 => "\u{e739}",
        _ => "\u{e713}",
    }
}

impl Canvas {
    pub(super) fn list_card(&self, r: R, hot: bool, selected: bool) -> u32 {
        let focus = if hot { self.hover_t } else { 0. };
        let bg = mix(
            self.base,
            self.surf,
            if selected { 0.50 } else { 0.27 } + focus * 0.52,
        );
        let fill = mix(bg, self.accent, if selected { 0.11 } else { 0.035 * focus });
        let line = mix(
            mix(self.base, self.dim, 0.17),
            self.accent,
            if selected { 0.49 } else { 0.48 * focus },
        );
        self.card(r, 12, fill, line);
        fill
    }
    pub(super) fn toggle(&self, x: i32, cy: i32, on: bool, bg: u32) {
        let r = R(x, cy - 9, 34, 18);
        if on {
            self.halo(r, 9, bg, self.accent, 6, 0.44);
        }
        self.fill(
            r,
            9,
            if on {
                self.accent
            } else {
                mix(bg, self.dim, 0.45)
            },
        );
        self.fill(
            R(x + if on { 18 } else { 2 }, cy - 7, 14, 14),
            7,
            if on { self.base } else { self.ink },
        );
    }
    pub(super) fn setting_row(&mut self, row: R, key: usize, name: &str, value: &str) {
        let action = A::Option(key);
        let hot = self.hover == action;
        let R(x, y, w, h) = row;
        self.hit(row, action);
        let bg = self.list_card(row, hot, false);
        let mid = y + h / 2;
        let on = matches!(
            key,
            1 | 4 | 5 | 7 | 10 | 11 | 16 | 22 | 27 | 34 | 35 | 42 | 46 | 47 | 48 | 50
        );
        let tile = R(x + 12, mid - 14, 28, 28);
        self.fill(
            tile,
            9,
            mix(bg, self.accent, if hot { 0.17 } else { 0.095 }),
        );
        self.icon(tile, setting_icon(key), 15, self.accent);
        let control = if on {
            60
        } else {
            (value.chars().count() as i32 * 9 + 42).clamp(96, 175)
        };
        let label = R(x + 53, y, w - control - 72, h);
        if h >= 54 {
            self.text(
                R(label.0, mid - 23, label.2, 24),
                name,
                15,
                self.ink,
                600,
                false,
            );
            self.text(
                R(label.0, mid + 1, label.2, 21),
                pages::hint(key),
                13,
                self.dim,
                400,
                false,
            );
        } else {
            self.text(label, name, 14, self.ink, 500, false);
        }
        if on {
            self.toggle(x + w - 53, mid, value == "Вкл.", bg);
        } else {
            let pill = R(x + w - control - 12, mid - 14, control, 28);
            self.card(
                pill,
                10,
                mix(bg, self.accent, 0.07),
                mix(bg, self.accent, if hot { 0.53 } else { 0.19 }),
            );
            self.text(
                R(pill.0 + 3, pill.1, control - 25, 28),
                value,
                13,
                self.accent,
                600,
                true,
            );
            self.icon(R(x + w - 34, mid - 14, 17, 28), "\u{e76c}", 10, self.accent);
        }
    }
    pub(super) fn empty_list(&self, page: u8, y: i32, width: i32, search: bool) {
        let (icon, title, hint) = if search {
            ("\u{e721}", "Ничего не найдено", "Попробуйте другой запрос")
        } else {
            match page {
                1 => (
                    "\u{e734}",
                    "Закладок пока нет",
                    "Нажмите Ctrl+D на странице, которую хотите сохранить",
                ),
                2 => (
                    "\u{e81c}",
                    "История пуста",
                    "Здесь появятся посещённые страницы, если запись истории включена",
                ),
                _ => ("\u{e8fd}", "Здесь пока пусто", ""),
            }
        };
        self.list_card(R(64, y, width, 136), false, false);
        self.icon(R(64, y + 13, width, 38), icon, 25, self.accent);
        self.text(
            R(74, y + 57, width - 20, 25),
            title,
            16,
            self.ink,
            600,
            true,
        );
        self.text(R(74, y + 86, width - 20, 22), hint, 13, self.dim, 400, true);
    }
}

#[test]
fn all_settings_have_dedicated_icons() {
    for (_, _, keys) in pages::GROUPS {
        for &key in keys {
            assert_ne!(setting_icon(key), "\u{e713}", "{key}");
        }
    }
}
