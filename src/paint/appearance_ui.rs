//! Native controls on Settings → Appearance. All coordinates are logical pixels.
use super::*;
use crate::appearance::{Choice, DENSITY, PANEL_ROWS, ROW, SPLIT};

const SWATCHES: [(usize, u32); 9] = [
    (2, 0x2784ff),
    (4, 0x12cc89),
    (6, 0xffd32e),
    (3, 0xff892a),
    (7, 0xff4258),
    (5, 0xff52bd),
    (1, 0x9a6aff),
    (0, 0x20e1d3),
    (8, 0xff8b76),
];
fn grow(R(x, y, w, h): R, d: i32) -> R {
    R(x - d, y - d, w + d * 2, h + d * 2)
}
fn swatch_x(x: i32, w: i32, i: i32) -> i32 {
    x + 16 + (w - 32) * i / 8
}

impl Canvas {
    // Concentric strokes are drawn into the existing back buffer. No composited windows or timers.
    pub(super) fn halo(
        &self,
        rect: R,
        radius: i32,
        bg: u32,
        tint: u32,
        spread: i32,
        strength: f32,
    ) {
        for d in (1..=spread).rev() {
            let t = 1. - d as f32 / (spread + 1) as f32;
            self.fill(grow(rect, d), radius + d, mix(bg, tint, t * t * strength));
        }
    }
    pub(super) fn settings_frame(&self, page: R, content: R) {
        let x = page.0 + (page.2 - 1030).max(48) / 2;
        let rect = R(
            x - 11,
            content.1 - 9,
            content.0 + content.2 - x + 20,
            content.3 + 18,
        );
        let edge = mix(self.base, self.dim, 0.27);
        self.halo(rect, 17, self.base, 0, 8, 0.15);
        self.card(rect, 17, self.base, edge);
        let nav = R(x - 10, rect.1 + 1, content.0 - x - 1, rect.3 - 2);
        let color = mix(self.base, self.surf, 0.41);
        self.fill(nav, 16, color);
        self.fill(R(nav.0 + nav.2 - 18, nav.1, 18, nav.3), 0, color);
        self.fill(R(nav.0 + nav.2 - 1, nav.1, 1, nav.3), 0, edge);
        // Soft reflected light on the left panel, clipped inside the frame.
        for band in 0..36 {
            let h = (nav.3 - 36) / 2;
            let start = h * band / 36;
            let end = h * (band + 1) / 36;
            let t = band as f32 / 36.;
            let f = (t * 8.).min(1.) * (1. - t) * 0.11;
            self.fill(
                R(nav.0, nav.1 + 18 + start, nav.2 - 1, end - start),
                0,
                mix(color, self.dim, f),
            );
        }
    }
    fn selector(&mut self, r: R, mode: Option<usize>, bg: u32) {
        self.card(r, 18, mix(bg, self.base, 0.57), mix(bg, self.dim, 0.27));
        for (i, label) in ["Авто", "Светлая", "Тёмная", "Studio"].iter().enumerate()
        {
            let tile = R(
                r.0 + 3 + i as i32 * (r.2 - 6) / 4,
                r.1 + 3,
                (r.2 - 6) / 4,
                r.3 - 6,
            );
            let action = if i == 3 {
                A::Option(40)
            } else {
                A::Look(Choice::Mode(i))
            };
            self.hit(tile, action);
            let active = mode.unwrap_or(3) == i;
            if active {
                self.halo(tile, 15, bg, self.accent, 10, 0.55);
                self.card(tile, 15, self.accent, mix(self.accent, 0xffffff, 0.4));
            } else if self.hover == action {
                self.fill(tile, 15, mix(bg, self.surf, self.hover_t));
            }
            self.text(
                tile,
                label,
                if tile.2 < 79 { 12 } else { 14 },
                if active { self.base } else { self.ink },
                if active { 600 } else { 400 },
                true,
            );
        }
    }
    fn swatches(&mut self, x: i32, y: i32, w: i32, p: &Prefs, bg: u32) {
        self.text(R(x, y, 130, 20), "Цвет акцента", 14, self.ink, 600, false);
        let selected = p.accent;
        let label = if p.skin().is_some() && p.applied.accent == selected {
            "Из темы"
        } else {
            design::ACCENT_NAMES[selected]
        };
        self.text(R(x + w - 94, y, 94, 20), label, 13, self.accent, 600, true);
        for (j, (i, col)) in SWATCHES.into_iter().enumerate() {
            let cx = swatch_x(x, w, j as i32);
            let cy = y + 45;
            let a = A::Look(Choice::Tone(i));
            let active = selected == i;
            let hot = self.hover == a;
            self.hit(R(cx - 16, cy - 19, 32, 38), a);
            let d = if active {
                14
            } else if hot {
                13
            } else {
                11
            };
            let r = R(cx - d, cy - d, d * 2, d * 2);
            let tint = if active
                && (p.skin().is_some() && p.applied.accent == i || design::cyber(p) && i == 6)
            {
                self.accent
            } else {
                col
            };
            self.halo(
                r,
                d,
                bg,
                tint,
                if active { 8 } else { 6 },
                if active || hot { 0.64 } else { 0.38 },
            );
            if active {
                self.fill(grow(r, 3), d + 3, self.ink);
                self.fill(grow(r, 1), d + 1, bg);
            }
            self.fill(r, d, mix(tint, 0xffffff, 0.43));
            self.fill(grow(r, -1), d - 1, mix(tint, 0, 0.14));
            self.fill(grow(r, -3), d - 3, tint);
            self.fill(R(cx - 5, cy - d + 3, 10, 3), 2, mix(tint, 0xffffff, 0.39));
            if active {
                self.icon(r, "\u{e73e}", 13, 0x101927);
            }
        }
    }
    fn slider(
        &mut self,
        r: R,
        label: &str,
        values: &[&str],
        index: usize,
        kind: fn(usize) -> Choice,
        bg: u32,
    ) {
        let R(x, y, w, _) = r;
        self.text(R(x, y, w, 21), label, 14, self.ink, 600, false);
        let (left, right, cy) = (x + 9, x + w - 9, y + 34);
        let n = values.len() as i32 - 1;
        let pos = |i: i32| left + (right - left) * i / n;
        let knob = pos(index as i32);
        self.fill(R(left, cy - 2, right - left, 4), 2, mix(bg, self.dim, 0.30));
        if knob > left {
            self.fill(R(left, cy - 2, knob - left, 4), 2, self.accent);
        }
        for (j, v) in values.iter().enumerate() {
            let i = j as i32;
            let cx = pos(i);
            let start = if i == 0 { x } else { (cx + pos(i - 1)) / 2 };
            let end = if i == n { x + w } else { (cx + pos(i + 1)) / 2 };
            let action = A::Look(kind(j));
            self.hit(R(start, y + 22, end - start, 44), action);
            let active = j == index;
            let hot = self.hover == action;
            let color = if hot || active { self.accent } else { self.dim };
            let tx = if i == 0 {
                x
            } else if i == n {
                x + w - 78
            } else {
                cx - 39
            };
            let text = R(tx, cy + 10, 78, 18);
            if i == n {
                let len = if v.len() > 3 { 48 } else { 16 };
                self.text(
                    R(x + w - len - 2, cy + 10, len + 2, 18),
                    v,
                    12,
                    color,
                    500,
                    true,
                );
            } else {
                self.text(text, v, 12, color, 500, i != 0);
            }
            if active {
                let dot = R(cx - 7, cy - 7, 14, 14);
                self.halo(dot, 7, bg, self.accent, 6, 0.5);
                self.card(dot, 7, self.accent, mix(self.accent, self.ink, 0.56));
            } else {
                let d = if hot { 5 } else { 3 };
                self.fill(
                    R(cx - d, cy - d, 2 * d, 2 * d),
                    d,
                    if j < index { self.accent } else { color },
                );
            }
        }
    }
    fn switch(&mut self, r: R, key: usize, on: bool, name: &str, hint: &str, bg: u32) {
        let R(x, y, w, h) = r;
        let action = A::Option(key);
        self.hit(r, action);
        let hot = self.hover == action;
        if hot {
            self.fill(
                R(x - 7, y + 1, w + 14, h - 2),
                9,
                mix(bg, self.surf, 0.65 * self.hover_t),
            );
        }
        self.toggle(
            x,
            y + h / 2,
            on,
            if hot {
                mix(bg, self.surf, 0.65 * self.hover_t)
            } else {
                bg
            },
        );
        let y = y + (h - 41) / 2;
        self.text(R(x + 46, y + 2, w - 46, 20), name, 14, self.ink, 500, false);
        self.text(
            R(x + 46, y + 21, w - 46, 17),
            hint,
            12,
            self.dim,
            400,
            false,
        );
    }
    fn picker(&mut self, r: R, key: usize, label: &str, bg: u32) {
        let a = A::Option(key);
        self.hit(r, a);
        let hot = self.hover == a;
        self.card(
            r,
            10,
            if hot {
                self.surf
            } else {
                mix(bg, self.surf, 0.46)
            },
            if hot {
                self.accent
            } else {
                mix(bg, self.dim, 0.31)
            },
        );
        self.text(
            R(r.0 + 13, r.1, r.2 - 48, r.3),
            label,
            14,
            self.ink,
            500,
            false,
        );
        self.icon(R(r.0 + r.2 - 34, r.1, 26, r.3), "\u{e70d}", 12, self.dim);
    }
}

// Only a thumbnail survives between WM_PAINT calls. The temporary drawing
// surface has its own hit map, clip and hover state and never includes a WebView.
#[derive(PartialEq)]
struct SampleKey {
    area: R,
    size: (i32, i32),
    palette: design::Colors,
    appearance: crate::appearance::Settings,
    theme: String,
    flags: [bool; 5],
    page: usize,
    minute: u16,
}

pub struct HomePreview {
    key: SampleKey,
    bitmap: BackBuffer,
}

impl Browser {
    unsafe fn sample(&self, c: &Canvas, r: R, bg: u32) {
        let p = &self.prefs;
        let colors = design::colors(p);
        let area = self.geometry().page;
        let R(x, y, w, h) = r;
        c.halo(r, 13, bg, 0, 8, 0.18);
        c.card(r, 13, c.base, mix(c.surf, c.dim, 0.34));
        c.icon(R(x + 5, y + 2, 24, 26), "\u{e734}", 12, c.accent);
        c.fill(R(x + 29, y + 5, w - 94, 20), 8, colors.field);
        c.text(
            R(x + 36, y + 3, w - 107, 23),
            "Новая вкладка",
            11,
            c.ink,
            500,
            false,
        );
        for (i, icon) in ["\u{e921}", "\u{e922}", "\u{e8bb}"].iter().enumerate() {
            c.icon(R(x + w - 61 + i as i32 * 18, y + 3, 17, 23), icon, 9, c.dim);
        }
        let frame = c.rect(R(x + 5, y + 29, w - 10, h - 35));
        let (fw, fh) = (frame.right - frame.left, frame.bottom - frame.top);
        if fw <= 0 || fh <= 0 || area.2 <= 0 || area.3 <= 0 {
            return;
        }
        let scale = (fw as f32 / area.2 as f32).min(fh as f32 / area.3 as f32);
        let (tw, th) = (
            (area.2 as f32 * scale).round() as i32,
            (area.3 as f32 * scale).round() as i32,
        );
        let key = SampleKey {
            area,
            size: (tw, th),
            palette: colors,
            appearance: p.appearance,
            theme: p.theme_id.clone(),
            flags: [
                p.glass,
                p.icons,
                p.shortcuts,
                p.resource_widget,
                !self.scene.is_empty(),
            ],
            page: self.tile_page,
            minute: self.minute,
        };
        let mut cache = self.home_preview.borrow_mut();
        if cache.as_ref().is_none_or(|v| v.key != key) {
            let k = (1400. / area.2 as f32).min(1000. / area.3 as f32).min(1.);
            let mut full = BackBuffer::default();
            let mut bitmap = BackBuffer::default();
            let Some((dc, _)) = full.ensure(
                c.dc,
                ((area.0 + area.2) as f32 * k).ceil() as i32,
                ((area.1 + area.3) as f32 * k).ceil() as i32,
            ) else {
                return;
            };
            let Some((small, _)) = bitmap.ensure(c.dc, tw, th) else {
                return;
            };
            SetBkMode(dc, TRANSPARENT as i32);
            SelectObject(dc, GetStockObject(NULL_PEN));
            let mut preview = Canvas {
                dc,
                k,
                cyber: design::cyber(p),
                ink: colors.ink,
                dim: colors.dim,
                surf: colors.surface,
                base: colors.base,
                accent: colors.accent,
                hover: A::None,
                hover_t: 0.,
                hits: vec![],
            };
            let a = preview.rect(area);
            preview.fill(area, 0, colors.base);
            self.home(&mut preview, a);
            SetStretchBltMode(small, HALFTONE);
            SetBrushOrgEx(small, 0, 0, null_mut());
            if StretchBlt(
                small,
                0,
                0,
                tw,
                th,
                dc,
                a.left,
                a.top,
                a.right - a.left,
                a.bottom - a.top,
                SRCCOPY,
            ) == 0
            {
                return;
            }
            *cache = Some(HomePreview { key, bitmap });
        }
        if let Some(sample) = cache.as_ref() {
            BitBlt(
                c.dc,
                frame.left + (fw - tw) / 2,
                frame.top + (fh - th) / 2,
                tw,
                th,
                sample.bitmap.dc,
                0,
                0,
                SRCCOPY,
            );
        }
    }

    pub(super) fn draw_appearance(&self, c: &mut Canvas, y: i32, dw: i32) {
        let p = &self.prefs;
        let a = &p.appearance;
        let wide = dw >= SPLIT;
        let avail = dw - 20;
        let left = if wide { avail * 47 / 100 } else { avail };
        let pad = self.row_height() - ROW;
        let height = PANEL_ROWS as i32 * (ROW + pad);
        let x = 65;
        let bg = mix(c.base, c.surf, if p.glass { 0.28 } else { 0.16 });
        let edge = mix(bg, c.dim, 0.20);
        let panel = R(x, y + 5, left, height - 12);
        c.card(panel, 15, bg, edge);
        let (l, w) = (x + 19, left - 38);
        let start = y + 16 + pad / 2;
        c.selector(R(l, start, w, 38), p.mode_index(), bg);
        c.swatches(l, start + 52 + pad, w, p, bg);
        c.slider(
            R(l, start + 128 + pad * 2, w, 63),
            "Плотность",
            &DENSITY,
            a.density,
            Choice::Density,
            bg,
        );
        c.text(
            R(l, start + 198 + pad * 3, w, 20),
            "Шрифт интерфейса",
            14,
            c.ink,
            600,
            false,
        );
        c.picker(R(l, start + 223 + pad * 3, w, 33), 44, p.ui_family(), bg);
        let (labels, index) = p.radius_labels();
        let steps: Vec<_> = labels.iter().map(String::as_str).collect();
        c.slider(
            R(l, start + 268 + pad * 4, w, 63),
            "Скругление углов",
            &steps,
            index,
            Choice::Radius,
            bg,
        );
        let switches = [
            (
                10,
                p.motion,
                "Плавные анимации",
                "Переходы и прокрутка списков",
            ),
            (
                46,
                a.strong_focus,
                "Контур фокуса",
                "Контрастная рамка при вводе",
            ),
            (47, a.dividers, "Разделители", "Линии между настройками"),
            (
                48,
                a.compact_nav,
                "Компактная навигация",
                "Меньше значки и отступы",
            ),
            (11, p.glass, "Стекло", "Полупрозрачные элементы"),
        ];
        for (i, (key, on, name, hint)) in switches.into_iter().enumerate() {
            let top = start + 339 + pad * 5 + i as i32 * (41 + pad);
            if a.dividers && i > 0 {
                c.fill(R(l, top, w, 1), 0, edge);
            }
            c.switch(R(l, top, w, 41 + pad), key, on, name, hint, bg);
        }

        let (x, y, width) = if wide {
            (x + left + 14, y, avail - left - 14)
        } else {
            (x, y + height, avail)
        };
        c.card(R(x, y + 5, width, height - 12), 15, bg, edge);
        let (l, w) = (x + 19, width - 38);
        c.text(
            R(l, y + 14, w - 60, 26),
            if p.mode_index().is_some() {
                "Native"
            } else {
                "Avello Studio"
            },
            16,
            c.ink,
            600,
            false,
        );
        c.text(
            R(l, y + 40, w, 20),
            if a.auto {
                "Авто · Как в Windows"
            } else {
                p.theme_name()
            },
            13,
            c.dim,
            400,
            false,
        );
        unsafe { self.sample(c, R(l, y + 71 + pad, w, 194 + pad * 4), bg) };
        let row_y = y + 280 + pad * 6;
        let half = (w - 8) / 2;
        let gallery = R(l, row_y, half, 36);
        let act = A::Option(40);
        c.hit(gallery, act);
        c.card(
            gallery,
            11,
            mix(bg, c.accent, if c.hover == act { 0.24 } else { 0.11 }),
            mix(bg, c.accent, 0.45),
        );
        c.icon(R(gallery.0 + 6, row_y, 24, 36), "\u{e790}", 15, c.accent);
        c.text(
            R(gallery.0 + 32, row_y, half - 38, 36),
            "Галерея тем",
            13,
            c.accent,
            600,
            false,
        );

        let editor = R(l + half + 8, row_y, w - half - 8, 36);
        let edit_act = A::Option(51);
        c.hit(editor, edit_act);
        c.card(
            editor,
            11,
            mix(bg, c.accent, if c.hover == edit_act { 0.24 } else { 0.11 }),
            mix(bg, c.accent, 0.45),
        );
        c.icon(R(editor.0 + 6, row_y, 24, 36), "\u{e70f}", 14, c.accent);
        c.text(
            R(editor.0 + 32, row_y, editor.2 - 38, 36),
            "Редактор тем",
            13,
            c.accent,
            600,
            false,
        );
        c.text(
            R(l, y + 332 + pad * 7, w, 21),
            "Оформление сайтов",
            14,
            c.ink,
            600,
            false,
        );
        c.picker(R(l, y + 358 + pad * 7, w, 34), 41, p.sites.label(), bg);
        c.switch(
            R(l, y + 402 + pad * 8, w, 43),
            5,
            p.icons,
            "Иконки сайтов",
            "Вкладки и быстрые ссылки",
            bg,
        );
        c.switch(
            R(l, y + 448 + pad * 9, w, 43),
            22,
            p.preview,
            "Предпросмотр вкладок",
            "Миниатюры при наведении",
            bg,
        );
        let fps = if p.target_hz == 0 {
            "Авто".to_owned()
        } else {
            format!("{} Гц", p.target_hz)
        };
        c.picker(
            R(l, y + 507 + pad * 10, w, 35),
            29,
            &format!("Частота кадров    ·    {fps}"),
            bg,
        );
    }
}

#[test]
fn swatches_fit_narrow_panel_and_cover_every_accent() {
    let mut ids = SWATCHES.map(|s| s.0);
    ids.sort();
    assert_eq!(ids, std::array::from_fn::<_, { design::ACCENTS }, _>(|i| i));
    let w = (SPLIT - 20) * 47 / 100 - 38;
    for i in 1..9 {
        assert!(swatch_x(0, w, i) - swatch_x(0, w, i - 1) >= 32);
    }
}
