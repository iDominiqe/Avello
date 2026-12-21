use super::*;
use crate::media::{self, Control, Control::*};

thread_local! {
    static MEDIA_BUF: RefCell<BackBuffer> = RefCell::new(BackBuffer::default());
    static MINI_BUF: RefCell<BackBuffer> = RefCell::new(BackBuffer::default());
}

pub(super) fn clear_cache() {
    MEDIA_BUF.with(|cell| *cell.borrow_mut() = BackBuffer::default());
    MINI_BUF.with(|cell| *cell.borrow_mut() = BackBuffer::default());
}

const BUTTONS: [(R, Control, &str); 9] = [
    (R(369, 8, 32, 32), Panel, "\u{e711}"),
    (R(285, 8, 32, 32), Prev, "\u{e76b}"),
    (R(322, 8, 32, 32), Next, "\u{e76c}"),
    (R(16, 154, 48, 38), Switch, "\u{e8a7}"),
    (R(72, 154, 58, 38), Seek(-10), "−10 с"),
    (R(140, 152, 44, 42), Toggle, "\u{e768}"),
    (R(194, 154, 58, 38), Seek(10), "+10 с"),
    (R(262, 154, 58, 38), Download, "\u{e896}"),
    (R(330, 154, 68, 38), Float, "\u{e8a9}"),
];

impl Browser {
    pub fn media_volume_at(x: i32) -> Control {
        Volume((((x - 62).clamp(0, 268) * 100 + 134) / 268) as u8)
    }

    pub fn media_hit(&self, x: i32, y: i32) -> Option<Control> {
        if !R(0, 0, 414, 322).has(x, y) {
            return Some(Panel);
        }
        if R(12, 271, 390, 41).has(x, y) {
            return Some(Auto);
        }
        let selected = self.selected_media();
        let info = selected.and_then(|t| t.media.info());
        for (r, a, _) in BUTTONS {
            if !r.has(x, y) {
                continue;
            }
            return match a {
                Prev | Next if self.tabs.iter().filter(|t| t.has_media()).count() < 2 => None,
                Switch if selected.is_none() => None,
                Toggle | Download if info.is_none() => None,
                Seek(_) if !info.is_some_and(|s| s.duration > 0) => None,
                Float if !info.is_some_and(|s| s.fit) => None,
                _ => Some(a),
            };
        }
        if selected.is_some() && R(18, 203, 38, 35).has(x, y) {
            return Some(Mute);
        }
        if info.is_some() && R(57, 204, 278, 32).has(x, y) {
            return Some(Self::media_volume_at(x));
        }
        if selected.is_some() && R(15, 48, 384, 50).has(x, y) {
            return Some(Switch);
        }
        None
    }

    unsafe fn media_canvas(&self, dc: HDC, k: f32) -> Canvas {
        SelectObject(dc, GetStockObject(NULL_PEN));
        SetBkMode(dc, TRANSPARENT as i32);
        let design::Colors {
            ink,
            dim,
            surface,
            accent,
            base,
            ..
        } = self.active_colors();
        Canvas {
            dc,
            k,
            cyber: design::cyber(&self.prefs),
            ink,
            dim,
            surf: surface,
            accent,
            hover: A::None,
            hover_t: 1.,
            base,
            hits: vec![],
        }
    }

    pub unsafe fn draw_media_panel(&self, out: HDC) {
        let (w, h) = (414, 322);
        MEDIA_BUF.with(|cell| {
            let mut buf = cell.borrow_mut();
            let Some((dc, _)) = buf.ensure(out, self.px(w), self.px(h)) else {
                return;
            };
            self.draw_media_panel_into(out, dc, w, h);
        });
    }

    unsafe fn draw_media_panel_into(&self, out: HDC, dc: HDC, w: i32, h: i32) {
        let c = self.media_canvas(dc, self.scale);
        let field = self.active_colors().field;
        let edge = mix(field, c.dim, 0.3);
        let hover = self.popup.media_hover;
        c.fill(R(0, 0, w, h), 0, edge);
        c.card(R(0, 0, w, h), 12, field, edge);
        c.icon(R(13, 7, 30, 34), "\u{e8d6}", 17, c.accent);
        c.text(R(48, 7, 156, 34), "Мультимедиа", 17, c.ink, 600, false);
        let selected = self.selected_media();
        let count = self.tabs.iter().filter(|t| t.has_media()).count();
        if let Some(tab) = selected {
            let i = self
                .tabs
                .iter()
                .filter(|t| t.has_media())
                .position(|t| t.id == tab.id)
                .unwrap_or_default()
                + 1;
            c.text(
                R(206, 8, 70, 32),
                &format!("{i} / {count}"),
                13,
                c.dim,
                500,
                true,
            );
            let s = tab.media.info();
            let title = if tab.title.is_empty() {
                "Воспроизведение"
            } else {
                &tab.title
            };
            c.list_card(R(14, 48, 386, 96), false, false);
            c.text(R(28, 54, 358, 23), title, 15, c.ink, 600, false);
            let host = policy::host(&tab.url).unwrap_or_default();
            let desc = s.map_or("Управление на сайте", |s| s.diagnostic());
            let label = if s.is_some_and(|s| s.code > 0) {
                desc.to_owned()
            } else {
                format!("{host}  ·  {desc}")
            };
            c.text(
                R(28, 78, 358, 20),
                &label,
                12,
                if s.is_some_and(|s| s.code > 0) {
                    mix(0xe77344, c.ink, 0.35)
                } else {
                    c.dim
                },
                500,
                false,
            );
            let (at, duration) = s.map_or((0, 0), |s| (s.at, s.duration));
            c.fill(R(28, 104, 358, 4), 2, edge);
            if duration > 0 && at > 0 {
                c.fill(
                    R(
                        28,
                        104,
                        (358. * (at as f32 / duration as f32).min(1.)) as i32,
                        4,
                    ),
                    2,
                    c.accent,
                );
            }
            c.text(R(28, 113, 124, 23), &media::time(at), 12, c.ink, 500, false);
            let end = if duration > 0 {
                media::time(duration)
            } else {
                "—".into()
            };
            c.text(R(299, 113, 87, 23), &end, 12, c.dim, 500, true);
            c.text(
                R(145, 113, 124, 23),
                if tab.media.floating.is_some() {
                    "Мини-плеер"
                } else if s.is_some_and(|s| s.video) {
                    "Видео"
                } else {
                    "Аудио"
                },
                12,
                c.accent,
                600,
                true,
            );

            if hover == Some(Mute) {
                c.fill(R(18, 203, 38, 35), 8, c.surf);
            }
            c.icon(
                R(18, 203, 38, 35),
                if tab.muted || s.is_some_and(|s| s.muted || s.volume == 0) {
                    "\u{e74f}"
                } else {
                    "\u{e767}"
                },
                16,
                c.ink,
            );
            if let Some(s) = s {
                let pos = 268 * i32::from(s.volume) / 100;
                let color = if tab.muted || s.muted {
                    c.dim
                } else {
                    c.accent
                };
                c.fill(R(62, 218, 268, 5), 2, edge);
                if pos > 0 {
                    c.fill(R(62, 218, pos, 5), 2, color);
                }
                c.fill(R(56 + pos, 214, 13, 13), 6, color);
                c.text(
                    R(342, 202, 56, 36),
                    &format!("{}%", s.volume),
                    13,
                    c.ink,
                    500,
                    true,
                );
                let stats = if s.video && s.width > 0 {
                    format!(
                        "{} × {}    ·    Пропущено кадров  {} из {}",
                        s.width, s.height, s.drops, s.frames
                    )
                } else if s.video {
                    "Нет данных о кадрах".to_owned()
                } else {
                    "Громкость аудиоплеера этой вкладки".to_owned()
                };
                c.text(R(18, 237, 378, 28), &stats, 12, c.dim, 400, true);
            } else {
                c.text(
                    R(65, 203, 330, 35),
                    "Доступно отключение звука вкладки",
                    13,
                    c.dim,
                    400,
                    false,
                );
            }
        } else {
            c.icon(R(15, 78, 384, 63), "\u{e714}", 34, c.accent);
            c.text(
                R(12, 142, 390, 31),
                "Сейчас ничего не играет",
                17,
                c.ink,
                600,
                true,
            );
            c.text(
                R(12, 178, 390, 29),
                "Запустите видео или музыку на сайте",
                13,
                c.dim,
                400,
                true,
            );
        }
        for (r, action, icon) in BUTTONS {
            if action != Panel && selected.is_none() {
                continue;
            }
            if count < 2 && matches!(action, Prev | Next) {
                continue;
            }
            let enabled = self.media_hit(r.0 + 4, r.1 + 4).is_some();
            let emphasis = action == Toggle && enabled;
            if emphasis || (enabled && hover == Some(action)) {
                c.fill(
                    r,
                    if emphasis { 21 } else { 10 },
                    if emphasis { c.accent } else { c.surf },
                );
            }
            let color = if emphasis {
                field
            } else if enabled {
                c.ink
            } else {
                mix(field, c.dim, 0.5)
            };
            if matches!(action, Seek(_)) {
                c.text(r, icon, 13, color, 600, true);
            } else if action == Float {
                c.text(
                    r,
                    if selected.is_some_and(|t| t.media.floating.is_some()) {
                        "Вернуть"
                    } else {
                        "Мини"
                    },
                    12,
                    color,
                    600,
                    true,
                );
            } else {
                let glyph = if action == Toggle && selected.is_some_and(|t| t.media.playing()) {
                    "\u{e769}"
                } else {
                    icon
                };
                c.icon(r, glyph, if action == Panel { 13 } else { 16 }, color);
            }
        }
        c.fill(R(16, 267, 382, 1), 0, edge);
        c.list_card(R(12, 272, 390, 40), hover == Some(Auto), false);
        c.text(
            R(23, 271, 315, 41),
            "Мини-плеер при смене вкладки",
            13,
            c.ink,
            500,
            false,
        );
        c.toggle(
            352,
            291,
            self.prefs.auto_pip,
            if hover == Some(Auto) { c.surf } else { field },
        );
        BitBlt(out, 0, 0, self.px(w), self.px(h), dc, 0, 0, SRCCOPY);
    }

    pub unsafe fn draw_mini(&self, out: HDC, pixels: i32, k: f32) {
        let Some(t) = self
            .mini
            .as_ref()
            .and_then(|m| self.tabs.iter().find(|t| t.id == m.id))
        else {
            return;
        };
        let w = (pixels as f32 / k).round() as i32;
        MINI_BUF.with(|cell| {
            let mut buf = cell.borrow_mut();
            let Some((dc, _)) = buf.ensure(out, pixels, (40. * k).round() as i32) else {
                return;
            };
            let c = self.media_canvas(dc, k);
            c.fill(R(0, 0, w + 1, 41), 0, c.base);
            c.icon(R(5, 0, 30, 40), "\u{e714}", 14, c.accent);
            c.text(
                R(38, 0, w - 232, 40),
                &policy::host(&t.url).unwrap_or_else(|| "Avello".into()),
                13,
                c.ink,
                600,
                false,
            );
            for (i, icon) in [
                "\u{e711}",
                "\u{e8a7}",
                if t.muted { "\u{e74f}" } else { "\u{e767}" },
                if t.media.playing() {
                    "\u{e769}"
                } else {
                    "\u{e768}"
                },
                "\u{e896}",
            ]
            .into_iter()
            .enumerate()
            {
                c.icon(R(w - 38 * (i as i32 + 1), 0, 38, 40), icon, 15, c.ink);
            }
            BitBlt(out, 0, 0, pixels, c.p(40), dc, 0, 0, SRCCOPY);
        });
    }
}
