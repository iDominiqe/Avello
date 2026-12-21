use super::*;
use landscape::mix;
use std::sync::Once;

fn px(scale: f32, n: i32) -> i32 {
    (n as f32 * scale).round() as i32
}

struct Line {
    title: Vec<u16>,
    hint: Vec<u16>,
    icon: Vec<u16>,
    hint_width: i32,
    top: i32,
    bottom: i32,
}

pub(super) struct Frame<'a> {
    rows: &'a [Row],
    lines: Vec<Line>,
    pub selected: Option<usize>,
    pub offset: i32,
    max_offset: i32,
    area: R,
    anchor: POINT,
    size: SIZE,
    scale: f32,
    face: u32,
    c: design::Colors,
    radius: i32,
    _bitmap: paint::BackBuffer,
    dc: HDC,
    bits: *mut u32,
}

fn width(measured: i32, limit: i32, k: f32) -> i32 {
    measured.clamp(px(k, 254), px(k, 572)).min(limit)
}

unsafe fn measure(dc: HDC, font: HFONT, text: &[u16]) -> i32 {
    if text.len() <= 1 {
        return 0;
    }
    let old = SelectObject(dc, font);
    let mut size = SIZE::default();
    GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32 - 1, &mut size);
    SelectObject(dc, old);
    size.cx
}

impl<'a> Frame<'a> {
    pub unsafe fn new(
        owner: HWND,
        rows: &'a [Row],
        anchor: Anchor,
        selected: Option<usize>,
    ) -> Option<Self> {
        if rows.is_empty() {
            return None;
        }
        static INIT: Once = Once::new();
        INIT.call_once(|| {
            let data = include_bytes!("../../assets/fa-solid-900.ttf");
            let count = 0;
            AddFontMemResourceEx(
                data.as_ptr() as _,
                data.len() as u32,
                null_mut(),
                &count,
            );
        });
        let scale = GetDpiForWindow(owner).max(96) as f32 / 96.;
        let p = |n| px(scale, n);
        let work = anchor.work_area();
        let shadow = p(15);
        let pad = p(8);
        let max_width = work.right - work.left - 2 * shadow;
        let max_height = work.bottom - work.top - 2 * (shadow + pad);
        let row_height = p(design::menu_height(design::menu_density()));
        if max_height < row_height || max_width < p(168) {
            return None;
        }
        let dc = GetDC(owner);
        if dc.is_null() {
            return None;
        }
        let mut widest = 0;
        let mut bottom = 0;
        let mut lines = Vec::with_capacity(rows.len());
        let bold = paint::cached_font(p(14), 600, false);
        let normal = paint::cached_font(p(14), 400, false);
        let small = paint::cached_font(p(12), 500, false);
        for row in rows {
            let top = bottom;
            let title = wide(&row.title);
            let hint = wide(&row.hint);
            let icon = wide(&row.glyph.to_string());
            let hint_width = measure(dc, small, &hint);
            let label_width = measure(dc, bold, &title).max(measure(dc, normal, &title));
            let side = if !row.children.is_empty() {
                p(32)
            } else if hint_width > 0 {
                hint_width + p(40)
            } else {
                0
            };
            widest = widest.max(label_width + side + p(78));
            bottom += if row.title.is_empty() {
                p(11)
            } else {
                row_height
            };
            lines.push(Line {
                title,
                hint,
                icon,
                hint_width,
                top,
                bottom,
            });
        }
        ReleaseDC(owner, dc);
        let width = width(widest, max_width, scale);
        let height = bottom.min(max_height);
        let size = SIZE {
            cx: width + 2 * shadow,
            cy: height + 2 * (shadow + pad),
        };
        let mut origin = anchor;
        // Place the visible panel at the anchor. The shadow may extend past it.
        origin.point.x += if anchor.right { shadow } else { -shadow };
        origin.point.y -= shadow;
        let position = origin.place(work, size.cx, size.cy);
        let (bitmap, dc, bits) = paint::BackBuffer::menu_surface(size.cx, size.cy)?;
        let c = design::edit_palette();
        let menu_rad = match design::shape() {
            crate::themes::Shape::Pill => p(design::menu_radius().max(16)),
            crate::themes::Shape::Sharp => p(4),
            crate::themes::Shape::Chamfer => p(design::menu_radius().clamp(6, 12)),
            crate::themes::Shape::Rounded => p(design::menu_radius()),
        };
        let mut frame = Self {
            rows,
            lines,
            selected,
            scale,
            offset: 0,
            max_offset: bottom - height,
            area: R(shadow + pad, shadow + pad, width - 2 * pad, height),
            anchor: position,
            size,
            face: mix(c.base, c.field, 0.58),
            c,
            radius: menu_rad,
            _bitmap: bitmap,
            dc,
            bits,
        };
        frame.reveal();
        frame.panel(shadow);
        frame.refresh(None, true);
        Some(frame)
    }

    // Premultiplied BGRA. Rasterize the border and shadow once per opening.
    unsafe fn panel(&self, pad: i32) {
        let w = self.size.cx;
        let h = self.size.cy;
        let pixels = std::slice::from_raw_parts_mut(self.bits, (w * h) as usize);
        let chamfer = design::shape() == crate::themes::Shape::Chamfer
            || design::menu_layout() == crate::themes::Layout::Arcade;
        let glow_norm = f32::from(design::glow()) / 100.;
        let edge = match design::menu_layout() {
            crate::themes::Layout::Arcade => mix(self.face, self.c.accent, 0.42 + glow_norm * 0.36),
            crate::themes::Layout::Sakura => mix(self.face, self.c.accent, 0.28 + glow_norm * 0.26),
            crate::themes::Layout::Glass => mix(self.face, self.c.accent, 0.22 + glow_norm * 0.28),
            crate::themes::Layout::Classic => mix(self.face, if glow_norm >= 0.35 { self.c.accent } else { self.c.dim }, 0.24 + glow_norm * 0.28),
        };
        let r = self.radius as f32;
        for y in 0..h {
            let dy = (pad + self.radius - y.min(h - 1 - y)) as f32 - 0.5;
            for x in 0..w {
                let dx = (pad + self.radius - x.min(w - 1 - x)) as f32 - 0.5;
                let corner = if chamfer {
                    (dx + dy) * std::f32::consts::FRAC_1_SQRT_2
                } else {
                    (dx * dx + dy * dy).sqrt()
                };
                let d = if dx > 0. && dy > 0. {
                    corner
                } else {
                    dx.max(dy)
                } - r;
                pixels[(y * w + x) as usize] = if d <= -1.5 {
                    0xff000000 | self.face
                } else if d < 0. {
                    0xff000000 | mix(edge, self.face, (-d - 0.5).clamp(0., 1.))
                } else {
                    let falloff = (1. - d / pad as f32).max(0.);
                    let alpha = (57. * falloff.powi(3)).round() as u32;
                    alpha << 24
                };
            }
        }
    }
    pub fn contains(&self, pt: POINT) -> bool {
        self.area.has(pt.x - self.anchor.x, pt.y - self.anchor.y)
    }
    pub fn hit(&self, pt: POINT) -> Option<usize> {
        if !self.contains(pt) {
            return None;
        }
        let y = pt.y - self.anchor.y - self.area.1 + self.offset;
        let i = self.lines.partition_point(|r| r.bottom <= y);
        self.rows.get(i).filter(|row| row.enabled()).map(|_| i)
    }
    pub fn scroll(&mut self, steps: i32) {
        self.offset = (self.offset
            + steps * px(self.scale, design::menu_height(design::menu_density())))
        .clamp(0, self.max_offset);
    }
    pub fn page(&mut self, forward: bool) {
        self.offset = (self.offset + if forward { self.area.3 } else { -self.area.3 })
            .clamp(0, self.max_offset);
        let visible = |i: &usize| {
            self.rows[*i].enabled()
                && self.lines[*i].top >= self.offset
                && self.lines[*i].bottom <= self.offset + self.area.3
        };
        self.selected = if forward {
            (0..self.rows.len()).rfind(visible)
        } else {
            (0..self.rows.len()).find(visible)
        };
    }
    pub fn reveal(&mut self) {
        if let Some(i) = self.selected {
            let line = &self.lines[i];
            self.offset = self.offset.min(line.top).max(line.bottom - self.area.3);
        }
    }
    pub unsafe fn show(&self, h: HWND, alpha: u8) -> bool {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: alpha,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        UpdateLayeredWindow(
            h,
            null_mut(),
            &self.anchor,
            &self.size,
            self.dc,
            &POINT::default(),
            0,
            &blend,
            ULW_ALPHA,
        ) != 0
    }

    pub unsafe fn refresh(&self, old: Option<usize>, full: bool) {
        let dc = self.dc;
        let saved = SaveDC(dc);
        let R(x, y, w, h) = self.area;
        IntersectClipRect(dc, x, y, x + w, y + h);
        SelectObject(dc, GetStockObject(NULL_PEN));
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SetBkMode(dc, TRANSPARENT as i32);
        if full {
            self.fill(self.area, 0, self.face);
            let first = self.lines.partition_point(|r| r.bottom <= self.offset);
            for i in first..self.lines.len() {
                if self.lines[i].top >= self.offset + h {
                    break;
                }
                self.draw(i);
            }
        } else {
            for i in [old, self.selected].into_iter().flatten() {
                self.draw(i);
            }
        }
        if self.max_offset > 0 {
            let len = (h * h / (h + self.max_offset)).max(px(self.scale, 15));
            let pos = (h - len) * self.offset / self.max_offset;
            let bar = px(self.scale, 3);
            self.fill(
                R(x + w - bar, y + pos, bar, len),
                bar,
                mix(self.face, self.c.dim, 0.55),
            );
        }
        RestoreDC(dc, saved);
        // GDI text clears alpha. Only touch the rows changed by the hover.
        GdiFlush();
        let fix = |top: i32, bottom: i32| {
            for row in top.max(y)..bottom.min(y + h) {
                let data = std::slice::from_raw_parts_mut(
                    self.bits.add((row * self.size.cx + x) as usize),
                    w as usize,
                );
                for pixel in data {
                    *pixel |= 0xff000000;
                }
            }
        };
        if full {
            fix(y, y + h);
        } else {
            for i in [old, self.selected].into_iter().flatten() {
                let line = &self.lines[i];
                fix(y + line.top - self.offset, y + line.bottom - self.offset);
            }
        }
    }
    unsafe fn fill(&self, R(x, y, w, h): R, r: i32, color: u32) {
        SetDCBrushColor(self.dc, rgb(color));
        if r == 0 {
            FillRect(
                self.dc,
                &RECT {
                    left: x,
                    top: y,
                    right: x + w,
                    bottom: y + h,
                },
                GetStockObject(DC_BRUSH),
            );
        } else {
            RoundRect(self.dc, x, y, x + w + 1, y + h + 1, 2 * r, 2 * r);
        }
    }
    unsafe fn text(
        &self,
        R(x, y, w, h): R,
        label: &[u16],
        font: HFONT,
        color: u32,
        centered: bool,
    ) {
        if w <= 0 {
            return;
        }
        let mut rect = RECT {
            left: x,
            top: y,
            right: x + w,
            bottom: y + h,
        };
        SelectObject(self.dc, font);
        SetTextColor(self.dc, rgb(color));
        let flags = DT_SINGLELINE
            | DT_NOPREFIX
            | DT_VCENTER
            | DT_END_ELLIPSIS
            | if centered { DT_CENTER } else { DT_LEFT };
        DrawTextW(self.dc, label.as_ptr(), -1, &mut rect, flags);
    }
    unsafe fn draw(&self, i: usize) {
        let row = &self.rows[i];
        let line = &self.lines[i];
        let p = |n| px(self.scale, n);
        let x = self.area.0;
        let y = self.area.1 + line.top - self.offset;
        let h = line.bottom - line.top;
        let w = self.area.2;
        let mid = y + h / 2;
        let c = self.c;
        let bg = self.face;
        self.fill(R(x, y, w, h), 0, bg);
        if row.title.is_empty() {
            self.fill(R(x + p(10), mid, w - p(20), p(1)), 0, mix(bg, c.dim, 0.24));
            return;
        }
        let active = Some(i) == self.selected;
        let disabled = !row.enabled();
        let danger = matches!(
            row.action,
            A::Quit
                | A::LinkRemove(..)
                | A::Download(_, 1 | 4)
                | A::Downloads(downloads::Control::ConfirmClear)
        );
        let accent = if danger {
            if c.ink < c.base {
                0xb62a41
            } else {
                0xff9299
            }
        } else {
            c.accent
        };
        let layout = design::menu_layout();
        let active_tint = match layout {
            crate::themes::Layout::Arcade => 0.22,
            crate::themes::Layout::Sakura | crate::themes::Layout::Glass => 0.18,
            crate::themes::Layout::Classic => 0.16,
        };
        let tint = if active {
            active_tint
        } else if row.checked {
            active_tint * 0.5
        } else {
            0.
        };
        let face = mix(bg, accent, tint);
        let rad = match design::shape() {
            crate::themes::Shape::Pill => (h - p(2)) / 2,
            crate::themes::Shape::Sharp => p(3),
            _ => (self.radius - p(4)).max(0).min((h - p(2)) / 2),
        };
        if active || row.checked {
            self.fill(R(x, y + p(1), w, h - p(2)), rad, face);
            if active
                && (layout == crate::themes::Layout::Arcade
                    || design::shape() == crate::themes::Shape::Chamfer
                    || design::glow() >= 45)
            {
                self.fill(R(x + p(2), y + p(5), p(3).max(2), (h - p(10)).max(4)), p(2), accent);
            }
        }
        let muted = mix(c.dim, bg, 0.27);
        let ink = if disabled {
            muted
        } else if active && danger {
            accent
        } else {
            c.ink
        };
        let icon_ink = if disabled {
            muted
        } else if row.checked {
            c.base
        } else if row.glyph == '\u{f105}' {
            c.dim
        } else {
            accent
        };
        let icon = paint::cached_family(p(14), 900, "Font Awesome 6 Free Solid");
        let box_rect = R(x + p(8), mid - p(11), p(22), p(22));
        if row.checked {
            self.fill(box_rect, rad.min(p(7)), c.accent);
        }
        self.text(box_rect, &line.icon, icon, icon_ink, true);
        let left = x + p(40);
        let mut right = x + w - p(11);
        if !row.children.is_empty() {
            self.text(
                R(right - p(20), y, p(20), h),
                &wide("\u{f105}"),
                icon,
                c.dim,
                true,
            );
            right -= p(25);
        } else if line.hint_width > 0 {
            let width = (line.hint_width + p(16)).min((right - left) / 2);
            let chip = R(right - width, mid - p(11), width, p(22));
            self.fill(chip, rad.min(p(6)), mix(face, c.dim, 0.115));
            self.text(
                chip,
                &line.hint,
                paint::cached_font(p(12), 500, false),
                if disabled { muted } else { c.dim },
                true,
            );
            right -= width + p(12);
        }
        let weight = if active || row.checked || row.back {
            600
        } else {
            400
        };
        self.text(
            R(left, y, right - left, h),
            &line.title,
            paint::cached_font(p(14), weight, false),
            ink,
            false,
        );
    }
}

#[cfg(test)]
impl Frame<'_> {
    pub(super) fn panel_width(&self) -> i32 {
        self.area.2
    }
    pub(super) fn middle_of(&self, index: usize) -> Option<usize> {
        let l = &self.lines[index];
        self.hit(POINT {
            x: self.anchor.x + self.area.0 + 5,
            y: self.anchor.y + self.area.1 + (l.top + l.bottom) / 2 - self.offset,
        })
    }
}
