//! The top two rows share logical positions with the EDIT child and popup.
//! Reuse rasterized panels while fading them in. Never redraw a website here.
use super::*;
use crate::chrome::{Span, Toolbar};

impl Canvas {
    fn surface(&self, r: R, rad: i32, fill: u32, rim: u32, amount: f32) {
        if amount <= 0. || r.2 < 2 || r.3 < 2 {
            return;
        }
        let radius = self.p(self.surface_radius(r, rad));
        let chamfer = self.cyber || design::shape() == themes::Shape::Chamfer;
        if !chamfer
            && unsafe {
                self.panel_layer(self.rect(r), fill, 255, radius, rim, (amount * 255.) as u8)
            }
        {
            return;
        }
        self.card(
            r,
            rad,
            mix(self.base, fill, amount),
            mix(self.base, rim, amount),
        );
    }

    fn tool(&mut self, r: R, glyph: &str, action: A, on: bool) {
        self.hit(r, action);
        let hot = self.hover == action;
        let level = if hot { self.hover_t } else { 0. };
        let danger = matches!(action, A::Quit);
        let system = matches!(action, A::Min | A::Max | A::Quit);
        if on {
            let fill = mix(self.base, self.accent, 0.13);
            self.surface(r, 9, fill, mix(self.base, self.accent, 0.26), 1.);
        }
        if hot {
            let bg = if danger {
                0xd4324e
            } else if on {
                mix(self.surf, self.accent, 0.13)
            } else {
                self.surf
            };
            self.surface(r, 9, bg, bg, level);
        }
        let idle = if on {
            self.accent
        } else if system {
            self.dim
        } else {
            mix(self.dim, self.ink, 0.45)
        };
        let color = mix(idle, if danger { 0xffffff } else { self.ink }, level);
        self.icon(
            r,
            glyph,
            if system {
                11
            } else if action == A::New {
                14
            } else {
                15
            },
            color,
        );
    }

    fn badge(&self, r: R, color: u32) {
        let x = r.0 + r.2 - 7;
        self.fill(R(x - 1, r.1 + 1, 9, 9), 5, self.base);
        self.fill(R(x + 1, r.1 + 3, 5, 5), 3, color);
    }
}

impl Browser {
    pub(super) unsafe fn address_strip(&self, c: &mut Canvas, field: u32) {
        let t = self.current();
        let Toolbar {
            bar, step, tools, ..
        } = Toolbar::new(self.w);
        let R(x, y, w, h) = bar;
        for (i, (glyph, a)) in [
            ("\u{e72b}", A::Back),
            ("\u{e72a}", A::Forward),
            ("\u{e72c}", A::Reload),
            ("\u{e80f}", A::Home),
        ]
        .into_iter()
        .enumerate()
        {
            c.tool(R(7 + i as i32 * step, 43, 28, 28), glyph, a, false);
        }
        c.hit(bar, A::Focus);
        let focused = GetFocus() == self.edit && !self.home_input;
        let focus = if self.home_input {
            0.
        } else {
            self.motion.focus_level(focused)
        };
        let radius = match design::shape() {
            themes::Shape::Pill => 16,
            themes::Shape::Sharp => 3,
            _ => 12,
        };
        let glow_norm = f32::from(design::glow()) / 100.;
        if focus > 0. {
            let strong = self.prefs.appearance.strong_focus;
            let outer = R(x - 2, y - 2, w + 4, h + 4);
            let strength = if strong { 1. } else { (0.24 + glow_norm * 0.28).min(0.6) };
            c.surface(outer, radius + 2, c.accent, c.accent, focus * strength);
        }
        let idle = if self.prefs.room() {
            0xdb86c1
        } else if design::glow() >= 55 {
            mix(field, c.accent, 0.34)
        } else {
            mix(field, c.dim, 0.20)
        };
        c.surface(bar, radius, field, idle, 1.);
        if focus > 0. {
            c.surface(bar, radius, field, c.accent, focus);
        }
        let shield = R(x + 3, y + 2, 28, 28);
        c.tool(
            shield,
            "\u{e83d}",
            A::Page(7),
            self.internal_page == 7 || self.shield.enabled(t),
        );
        if t.web.is_some() && w >= 160 {
            c.tool(
                R(x + w - 60, y + 2, 28, 28),
                "\u{f2b7}",
                A::TranslateMenu,
                t.translate.active,
            );
        }
        let marked = !t.url.is_empty() && self.marks.iter().any(|(_, s)| s == &t.url);
        c.tool(
            R(x + w - 31, y + 2, 28, 28),
            if marked { "\u{e735}" } else { "\u{e734}" },
            A::Mark,
            marked,
        );
        if t.busy {
            let track = (w - 60).max(30);
            let len = (track / 4).clamp(26, 128);
            let phase = self.motion.loading_phase().unwrap_or(0.4);
            let at = x + 30 + ((track - len) as f32 * phase).round() as i32;
            c.fill(R(at, y + h - 3, len, 2), 1, c.accent);
        }
        let tool = |i| R(tools + i * step + if i >= 4 { 6 } else { 0 }, 43, 28, 28);
        let audio = self.tabs.iter().any(|t| t.media.playing() || t.audible);
        c.tool(
            tool(0),
            "\u{e8d6}",
            A::Media(media::Control::Panel),
            self.popup.media || audio,
        );
        c.tool(
            tool(1),
            "\u{e896}",
            A::DownloadPopup,
            self.popup.downloads || self.internal_page == pages::DOWNLOADS,
        );
        if self.downloads.iter().any(|d| d.running) {
            c.badge(tool(1), c.accent);
        }
        c.tool(
            tool(2),
            "\u{ea86}",
            A::Page(9),
            self.internal_page == 9 || self.extensions.count_enabled() > 0,
        );
        c.tool(
            tool(3),
            "\u{e8d7}",
            A::Page(8),
            self.internal_page == 8
                || self.passwords.has_match(&t.url)
                || self.has_password_offer(),
        );
        let pr = tool(4);
        c.fill(R(pr.0 - 6, 49, 1, 16), 0, mix(c.base, c.dim, 0.25));
        let (pcol, picon) = if self.profiles.incognito {
            (c.accent, "\u{e72e}")
        } else if self.profiles.guest {
            (c.dim, "\u{e77b}")
        } else if let Some(entry) = self.current_profile_entry() {
            (
                profiles::avatar_color(entry.color, self.prefs.light),
                profiles::ICONS[entry.icon % profiles::ICONS.len()].1,
            )
        } else {
            (c.accent, "\u{e77b}")
        };
        c.hit(pr, A::Page(10));
        if self.internal_page == 10 || c.hover == A::Page(10) {
            c.surface(
                pr,
                14,
                c.surf,
                c.accent,
                if self.internal_page == 10 {
                    1.
                } else {
                    c.hover_t
                },
            );
        }
        c.surface(R(pr.0 + 3, pr.1 + 3, 22, 22), 11, pcol, pcol, 1.);
        c.icon(pr, picon, 12, c.base);
        c.tool(tool(5), "\u{e712}", A::Menu(None), false);
    }

    pub(super) unsafe fn tab_strip(&self, c: &mut Canvas, field: u32) {
        let w = self.w;
        let strip = &self.motion.strip;
        let left = chrome::Strip::left(w);
        let room = self.prefs.room();
        c.hit(R(0, 0, w, 38), A::Drag);
        if self.prefs.motion && self.motion.header_hover && self.cursor_px.0 >= 0 && design::glow() >= 20 {
            let sw = c.p(120);
            let sh = c.p(34);
            effects::draw_spotlight(c.dc, self.cursor_px.0 - sw / 2, 0, sw, sh, c.accent, 42);
        }
        if room {
            c.pixel_heart(15, 13, 2, 0xf052a6);
        } else if c.cyber {
            c.slashes(12, 12, 2, 14, c.signal());
        } else {
            let logo = R(10, 6, 26, 26);
            c.surface(
                logo,
                9,
                mix(c.base, c.accent, 0.13),
                mix(c.base, c.accent, 0.28),
                1.,
            );
            c.text(logo, "✦", 20, c.accent, 600, true);
        }
        if left > 50 {
            if self.profiles.incognito {
                let badge = R(41, 8, 63, 22);
                c.surface(
                    badge,
                    11,
                    mix(c.base, c.accent, 0.20),
                    mix(c.base, c.accent, 0.65),
                    1.,
                );
                c.text(badge, "Инкогнито", 11, c.accent, 650, true);
            } else {
                c.text(
                    R(43, 1, 64, 35),
                    if c.cyber { "AVELLO" } else { "Avello" },
                    15,
                    c.ink,
                    650,
                    false,
                );
            }
        }

        // The closing silhouette is decorative and has no stale hit target.
        if let Some(old) = strip.closing.filter(|_| self.motion.tab.is_some()) {
            let fade = 1. - design::progress(self.motion.tab);
            let width = (old.width as f32 * fade).round() as i32;
            c.surface(R(old.x, 4, width, 30), 10, field, c.surf, fade);
        }
        // Paint the selected tab last, so it also wins hit testing while moving.
        for selected in [false, true] {
            for (i, span) in strip
                .visible()
                .filter(|(i, _)| (*i == self.active) == selected)
            {
                self.draw_tab(c, field, i, span, selected);
            }
        }
        let Span { x, width } = strip.marker;
        let line = (width - 28).clamp(12, 68);
        if line > 2 {
            let x = x + (width - line) / 2;
            if c.cyber && line > 44 {
                c.fill(R(x, 32, line - 24, 3), 0, c.signal());
                c.slashes(x + line - 22, 30, 3, 5, c.signal());
            } else {
                c.fill(R(x, 33, line, 2), 1, c.accent);
            }
        }
        c.tool(R(strip.add + 1, 5, 28, 28), "\u{e710}", A::New, false);
        let list = R(w - 155, 5, 28, 28);
        c.tool(list, "\u{e70d}", A::Page(3), self.internal_page == 3);
        if strip.overflow(self.tabs.len()) {
            c.badge(list, c.accent);
        }
        c.fill(R(w - 122, 11, 1, 16), 0, mix(c.base, c.dim, 0.22));
        c.tool(R(w - 116, 5, 36, 28), "\u{e921}", A::Min, false);
        c.tool(
            R(w - 78, 5, 36, 28),
            if IsZoomed(self.h) != 0 {
                "\u{e923}"
            } else {
                "\u{e922}"
            },
            A::Max,
            false,
        );
        c.tool(R(w - 40, 5, 36, 28), "\u{e8bb}", A::Quit, false);
    }

    unsafe fn draw_tab(&self, c: &mut Canvas, field: u32, i: usize, span: Span, active: bool) {
        let Span { x, width: w } = span;
        if w < 4 {
            return;
        }
        let t = &self.tabs[i];
        let tab = R(x, 4, w, 30);
        let over = matches!(c.hover,A::Select(j)|A::Close(j)|A::Mute(j) if j==i);
        c.hit(tab, A::Select(i));
        if active {
            let glow_norm = f32::from(design::glow()) / 100.;
            let fill = mix(field, c.accent, if design::glow() >= 25 { 0.065 + glow_norm * 0.04 } else { 0.02 });
            let edge = if design::glow() >= 25 {
                mix(field, c.accent, 0.30 + glow_norm * 0.45)
            } else {
                mix(field, c.dim, 0.26)
            };
            if self.prefs.room() {
                c.fill(R(x + 2, 6, w, 30), 5, 0x90ddec);
                c.card(tab, 5, field, 0xdb79bb);
            } else {
                c.surface(tab, 10, fill, edge, 1.);
                if design::glow() >= 25 && w >= 40 {
                    let stripe_y = if c.cyber || design::shape() == themes::Shape::Chamfer {
                        5
                    } else {
                        31
                    };
                    let pulse = if self.prefs.motion {
                        self.motion.ambient_pulse()
                    } else {
                        1.0
                    };
                    c.fill(
                        R(x + 12, stripe_y, (w - 24).max(8), 2),
                        1,
                        mix(field, c.accent, (0.55 + glow_norm * 0.45) * pulse),
                    );
                }
            }
        } else if over {
            c.surface(tab, 10, c.surf, c.surf, c.hover_t);
        } else if i + 1 < self.tabs.len() && i + 1 != self.active {
            c.fill(R(x + w + 2, 12, 1, 14), 0, mix(c.base, c.dim, 0.20));
        }
        if !active && self.split.is_some_and(|p| p.has(t.id)) && w > 20 {
            c.fill(R(x + 8, 32, w - 16, 2), 1, mix(c.base, c.accent, 0.6));
        }
        if let Some(from) = self.drag.filter(|&from| from != i && over) {
            c.fill(
                R(if from < i { x + w + 1 } else { x - 3 }, 7, 3, 24),
                1,
                c.accent,
            );
        }
        if w < 30 {
            return;
        }
        let internal = pages::route(&t.url);
        let icon_r = R(x + 5, 5, 22, 28);
        let tone = if active { c.accent } else { c.dim };
        if internal != 0 {
            c.icon(icon_r, pages::PAGES[internal as usize].2, 14, tone);
        } else if let Some(icon) = &t.icon {
            let bg = if icon.1 { 0x263147 } else { 0xe9eef8 };
            c.fill(R(x + 7, 10, 18, 18), 5, bg);
            DrawIconEx(
                c.dc,
                c.p(x + 9),
                c.p(12),
                icon.0,
                c.p(14),
                c.p(14),
                0,
                null_mut(),
                DI_NORMAL,
            );
        } else if t.asleep {
            c.icon(icon_r, "\u{e708}", 12, tone);
        } else if t.url.is_empty() {
            c.text(icon_r, "✦", 16, tone, 500, true);
        } else {
            c.icon(
                icon_r,
                if t.busy { "\u{e895}" } else { "\u{e774}" },
                13,
                tone,
            );
        }
        if w < 58 {
            return;
        }
        // Preserve label space on crowded strips. Hidden buttons have no hit region.
        let compact = w < 142;
        let show_close = !compact || active || over || t.pinned;
        let close = R(x + w - if show_close { 26 } else { 5 }, 8, 22, 22);
        if t.pinned {
            c.icon(close, "\u{e718}", 11, c.accent);
        } else if show_close {
            c.hit(close, A::Close(i));
            if c.hover == A::Close(i) {
                c.surface(close, 7, mix(c.surf, 0xe85264, 0.32), c.surf, c.hover_t);
            }
            c.icon(
                close,
                "\u{e711}",
                10,
                if c.hover == A::Close(i) { c.ink } else { c.dim },
            );
        }
        let has_audio = t.audible || t.muted || t.media.playing();
        let end = if has_audio && w >= 82 {
            let audio = R(close.0 - 24, 8, 22, 22);
            c.hit(audio, A::Mute(i));
            if c.hover == A::Mute(i) {
                c.surface(audio, 7, c.surf, c.surf, c.hover_t);
            }
            c.icon(
                audio,
                if t.muted {
                    "\u{e74f}"
                } else if t.media.video() {
                    "\u{e714}"
                } else {
                    "\u{e767}"
                },
                12,
                if t.muted {
                    mix(c.dim, 0xe56b6f, 0.6)
                } else {
                    c.accent
                },
            );
            audio.0
        } else {
            close.0
        };
        if end - x > 44 {
            c.text(
                R(x + 30, 4, end - x - 32, 30),
                if compact && t.url.is_empty() && internal == 0 && !t.busy {
                    "Новая"
                } else {
                    &t.title
                },
                if compact { 12 } else { 13 },
                if active || over { c.ink } else { c.dim },
                if active { 600 } else { 400 },
                false,
            );
        }
    }
}
