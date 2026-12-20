use super::*;
use design::{ease_out_back, progress, progress_ms};
use landscape::mix;

use std::collections::HashMap;

pub unsafe fn font(sz: i32, weight: i32, family: &str) -> HFONT {
    CreateFontW(
        -sz,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        1,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        wide(family).as_ptr(),
    )
}

thread_local! {
    static FONT_CACHE: RefCell<HashMap<(i32, i32, &'static str), HFONT>> = RefCell::new(HashMap::new());
}

pub unsafe fn cached_font(sz: i32, weight: i32, icon: bool) -> HFONT {
    FONT_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
        let family=if icon { "Segoe MDL2 Assets" } else { design::family() };
        if let Some(&f) = map.get(&(sz, weight, family)) {
            return f;
        }
        if map.len() > 96 {
            for (_, f) in map.drain() {
                DeleteObject(f);
            }
        }
        let f = font(sz, weight, family);
        map.insert((sz, weight, family), f);
        f
    })
}

pub unsafe fn clear_font_cache() {
    FONT_CACHE.with(|cache| {
        for (_, f) in cache.borrow_mut().drain() {
            DeleteObject(f);
        }
    });
}

#[derive(Default)]
pub struct BackBuffer {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    w: i32,
    h: i32,
}

impl BackBuffer {
    pub unsafe fn ensure(&mut self, out: HDC, w: i32, h: i32) -> Option<(HDC, bool)> {
        let w = w.max(1);
        let h = h.max(1);
        let mut fresh = false;
        if self.dc.is_null() {
            let dc = CreateCompatibleDC(out);
            if dc.is_null() {
                return None;
            }
            self.dc = dc;
            fresh = true;
        }
        if self.bmp.is_null() || self.w != w || self.h != h {
            if !self.bmp.is_null() {
                SelectObject(self.dc, self.old);
                DeleteObject(self.bmp);
                self.bmp = null_mut();
                self.old = null_mut();
            }
            let bmp = CreateCompatibleBitmap(out, w, h);
            if bmp.is_null() {
                return None;
            }
            self.old = SelectObject(self.dc, bmp);
            self.bmp = bmp;
            self.w = w;
            self.h = h;
            fresh = true;
        }
        Some((self.dc, fresh))
    }

    pub unsafe fn release(&mut self) {
        if !self.dc.is_null() {
            if !self.bmp.is_null() {
                SelectObject(self.dc, self.old);
                DeleteObject(self.bmp);
                self.bmp = null_mut();
                self.old = null_mut();
            }
            DeleteDC(self.dc);
            self.dc = null_mut();
        }
        self.w = 0;
        self.h = 0;
    }
}

impl Drop for BackBuffer {
    fn drop(&mut self) {
        unsafe {
            self.release();
        }
    }
}
mod download_ui;
mod media_ui;
mod skin;
#[path="cyber.rs"]
mod cyber;
#[path="anime.rs"]
mod anime;
struct Canvas {
    cyber:bool,
    dc: HDC,
    k: f32,
    ink: u32,
    dim: u32,
    surf: u32,
    accent: u32,
    hover: A,
    hover_t: f32,
    base: u32,
    hits: Vec<(R, A)>,
}
impl Canvas {
    fn p(&self, x: i32) -> i32 {
        (x as f32 * self.k).round() as i32
    }
    fn rect(&self, R(x, y, w, h): R) -> RECT {
        RECT {
            left: self.p(x),
            top: self.p(y),
            right: self.p(x + w),
            bottom: self.p(y + h),
        }
    }
    fn hit(&mut self, r: R, a: A) {
        let rr = self.rect(r);
        self.hits.push((
            R(rr.left, rr.top, rr.right - rr.left, rr.bottom - rr.top),
            a,
        ))
    }
    fn fill(&self, r: R, rad: i32, col: u32) {
        unsafe {
            let b = GetStockObject(DC_BRUSH);
            SetDCBrushColor(self.dc, rgb(col));
            let rr = self.rect(r);
            let d = self.p(self.surface_radius(r,rad) * 2);
            if self.cyber && rad>=5 && r.2>=26 && r.3>=20 && r.2>r.3 {
                let cut=self.p(rad.min(9)).max(1);
                let (x,y,u,v)=(rr.left,rr.top,rr.right,rr.bottom);
                let pts=[(x+cut,y),(u,y),(u,v-cut),(u-cut,v),(x,v),(x,y+cut)].map(|(x,y)|POINT{x,y});
                let old=SelectObject(self.dc,b);
                let pen=SelectObject(self.dc,GetStockObject(NULL_PEN));
                Polygon(self.dc,pts.as_ptr(),6);
                SelectObject(self.dc,pen);
                SelectObject(self.dc,old);
            } else if rad == 0 {
                FillRect(self.dc, &rr, b);
            } else {
                let old = SelectObject(self.dc, b);
                RoundRect(self.dc, rr.left, rr.top, rr.right, rr.bottom, d, d);
                SelectObject(self.dc, old);
            }
        }
    }
    fn card(&self, r: R, rad: i32, fill: u32, border: u32) {
        self.fill(r, rad, border);
        if r.2 > 2 && r.3 > 2 {
            self.fill(
                R(r.0 + 1, r.1 + 1, r.2 - 2, r.3 - 2),
                (rad - 1).max(0),
                fill,
            );
        }
    }
    fn text(&self, r: R, s: &str, size: i32, col: u32, weight: i32, center: bool) {
        unsafe {
            let f = cached_font(self.p(size), weight, weight == 0);
            let prev = SelectObject(self.dc, f);
            SetTextColor(self.dc, rgb(col));
            let mut rr = self.rect(r);
            DrawTextW(
                self.dc,
                wide(s).as_ptr(),
                -1,
                &mut rr,
                DT_VCENTER
                    | DT_SINGLELINE
                    | DT_NOPREFIX
                    | DT_END_ELLIPSIS
                    | if center { DT_CENTER } else { 0 },
            );
            SelectObject(self.dc, prev);
        }
    }
    fn icon(&self, r: R, s: &str, size: i32, col: u32) {
        self.text(r, s, size, col, 0, true)
    }
    fn btn(&mut self, r: R, s: &str, a: A, on: bool) {
        self.hit(r, a);
        let hover = a == self.hover;
        if hover || on {
            let col = if a == A::Quit {
                mix(self.base, 0xca3953, self.hover_t)
            } else if hover && !on {
                mix(self.base, self.surf, self.hover_t)
            } else if hover && on {
                mix(self.surf, self.accent, 0.14)
            } else {
                self.surf
            };
            self.fill(r, 8, col);
        }
        self.icon(
            r,
            s,
            if matches!(a, A::Min | A::Quit | A::Max) {
                11
            } else {
                14
            },
            if on {
                self.accent
            } else if hover {
                self.ink
            } else {
                self.dim
            },
        );
    }
}
impl Browser {
    fn page_navigation(&self,c:&mut Canvas, page:R, content:R) {
        let x=page.0+(page.2-1030).max(48)/2;
        let w=content.0-x-16;
        let mut y=content.1;
        let step=pages::nav_step(content.3);
        if self.prefs.glass_skin() {
            c.card(R(x-9,y-6,w+12,content.3+10),14,mix(c.base,c.surf,0.23),mix(c.base,c.accent,0.2));
        }
        c.text(R(x+10,y,w-10,32),"Мой Avello",20,c.ink,600,false);
        y+=40;
        let mut item=|label:&str,icon:&str,action:A,active:bool,section:bool|{
            if section {
                c.fill(R(x+8,y+3,w-16,1),0,mix(c.base,c.dim,0.24));
                y+=pages::NAV_GAP;
            }
            let rect=R(x,y,w,step-2);
            c.hit(rect,action);
            let color=if active {c.accent}else{c.ink};
            if active || c.hover==action {
                c.fill(rect,10,if active{mix(c.base,c.accent,0.14)}else{c.surf});
                if active {c.fill(R(x,y+4,3,step-10),1,c.accent);}
            }
            let downloads=action==A::Page(pages::DOWNLOADS);
            let size=if w<195 || step<27 {12}else{14};
            c.icon(R(x+6,y,28,step-2),icon,size,color);
            c.text(R(x+38,y,w-40-if downloads{56}else{0},step-2),label,size,color,if active{600}else{400},false);
            if downloads {
                c.text(R(x+w-58,y,48,step-2),"Ctrl+J",12,if active{color}else{c.dim},400,true);
            }
            y+=step;
        };
        for p in pages::LIBRARY {
            let (_,name,icon)=pages::PAGES[p as usize];
            item(name,icon,A::Page(p),p==self.internal_page,false);
        }
        for (g,(name,icon,_)) in pages::GROUPS.iter().enumerate(){
            item(name,icon,A::Group(g),self.internal_page==5 && self.settings_group==g && self.settings_query.trim().is_empty(),g==0);
        }
        for (i,p) in pages::TOOLS.into_iter().enumerate(){
            let (_,name,icon)=pages::PAGES[p as usize];
            item(name,icon,A::Page(p),p==self.internal_page,i==0);
        }
    }
    pub unsafe fn paint(&mut self, out: HDC, dirty: RECT) {
        let (w, h) = (self.w, self.hgt);
        if w < 1 || h < 1 {
            return;
        }
        let bw = self.px(w).max(1);
        let bh = self.px(h).max(1);
        let Some((dc, fresh)) = self.paint_buf.ensure(out, bw, bh) else {
            return;
        };
        SetBkMode(dc, TRANSPARENT as i32);
        SelectObject(dc, GetStockObject(NULL_PEN));
        let design::Colors {
            base,
            surface: surf,
            ink,
            dim,
            accent,
            field,
        } = self.active_colors();
        let hover_t = if self.prefs.motion {
            self.motion.hover_level()
        } else {
            1.
        };
        let mut c = Canvas {
            dc,
            k: self.scale,
            cyber:design::cyber(&self.prefs),
            ink,
            dim,
            surf,
            accent,
            hover: self.hover,
            hover_t,
            base,
            hits: vec![],
        };
        let room_style=self.prefs.room();
        let glass = self.prefs.glass && !c.cyber && !room_style;
        let edge = mix(base, accent, 0.2);
        let draw_addr_strip = |c: &mut Canvas, b: &Browser| {
            for (i, (glyph, action)) in [
                ("\u{e72b}", A::Back),
                ("\u{e72a}", A::Forward),
                ("\u{e72c}", A::Reload),
                ("\u{e80f}", A::Home),
            ]
            .into_iter()
            .enumerate()
            {
                c.btn(R(8 + i as i32 * 30, 43, 28, 28), glyph, action, false);
            }
            let t = &b.tabs[b.active];
            let bar = R(133, 42, w - 210, 30);
            let focus_t = b.motion.focus_level(GetFocus() == b.edit);
            let idle_border = if glass {
                mix(base, dim, 0.25)
            } else {
                mix(field, dim, 0.14)
            };
            c.card(
                R(132, 41, w - 208, 32),
                11,
                field,
                mix(if room_style{0xc39bdd}else{idle_border}, accent, focus_t),
            );
            c.hit(bar, A::Focus);
            if t.busy {
                let track_w = (bar.2 - 32).max(24);
                let span = (track_w / 3).clamp(32, 120);
                let phase = b.motion.loading_phase().unwrap_or(0.35);
                let lx = bar.0 + 16 + ((track_w - span) as f32 * phase).round() as i32;
                c.fill(R(lx, bar.1 + bar.3 - 3, span, 2), 1, accent);
            }
            c.btn(
                R(135, 43, 28, 28),
                "\u{e83d}",
                A::Page(7),
                b.internal_page == 7 || b.shield.enabled(t),
            );
            c.btn(R(w-226,43,28,28),"\u{e8d6}",A::Media(media::Control::Panel),b.popup.media || b.tabs.iter().any(|t|t.media.playing() || t.audible));
            c.btn(R(w-196,43,28,28),"\u{e896}", A::DownloadPopup, b.popup.downloads || b.internal_page==pages::DOWNLOADS);
            if b.downloads.iter().any(|d|d.running) {c.fill(R(w-175,46,6,6),3,accent);}
            c.btn(
                R(w - 166, 43, 28, 28),
                "\u{ea86}",
                A::Page(9),
                b.internal_page == 9 || b.extensions.count_enabled() > 0,
            );
            c.btn(
                R(w - 136, 43, 28, 28),
                "\u{e8d7}",
                A::Page(8),
                b.internal_page == 8 || b.passwords.has_match(&t.url) || b.has_password_offer(),
            );
            let marked = b.marks.iter().any(|(_, s)| s == &t.url);
            c.btn(
                R(w - 106, 43, 28, 28),
                if marked { "\u{e735}" } else { "\u{e734}" },
                A::Mark,
                marked,
            );
            {
                let pr = R(w - 70, 43, 28, 28);
                c.hit(pr, A::Page(10));
                let active_p = b.internal_page == 10;
                let hover_p = b.hover == A::Page(10);
                let (pcol, picon) = if b.profiles.guest {
                    (dim, "\u{e77b}")
                } else if let Some(entry) = b.current_profile_entry() {
                    (
                        profiles::avatar_color(entry.color, b.prefs.light),
                        profiles::ICONS[entry.icon % profiles::ICONS.len()].1,
                    )
                } else {
                    (accent, "\u{e77b}")
                };
                if active_p || hover_p {
                    c.fill(pr, 14, if active_p { accent } else { surf });
                }
                c.fill(R(pr.0 + 3, pr.1 + 3, 22, 22), 11, pcol);
                c.icon(pr, picon, 12, base);
            }
            c.btn(R(w - 38, 43, 28, 28), "\u{e712}", A::Menu(None), false);
        };
        if !fresh
            && self.motion.loading.is_some()
            && !self.motion.has_interactive()
            && dirty.top >= self.px(38)
            && dirty.bottom <= self.px(76)
        {
            c.fill(R(0, 38, w + 2, 38), 0, base);
            if self.prefs.glass_skin(){c.glass_strip(w,h,self.internal_page!=0);}
            if glass && self.prefs.wallpaper<landscape::WALLPAPERS {
                const SKY: [[u32; 48]; landscape::WALLPAPERS] =
                    include!(concat!(env!("OUT_DIR"), "/glass.rs"));
                for i in 0..48 {
                    let y0 = i * h / 48;
                    let y1 = (i + 1) * h / 48;
                    if y1 >= 38 && y0 <= 76 {
                        let sky = SKY[self.prefs.wallpaper % landscape::WALLPAPERS][i as usize];
                        let tint = mix(base, sky, if self.prefs.light { 0.045 } else { 0.13 });
                        c.fill(R(0, y0.max(38), w + 2, (y1.min(76) - y0.max(38) + 1).max(1)), 0, tint);
                    }
                }
            }
            draw_addr_strip(&mut c, self);
            BitBlt(
                out,
                dirty.left,
                dirty.top,
                dirty.right - dirty.left,
                dirty.bottom - dirty.top,
                dc,
                dirty.left,
                dirty.top,
                SRCCOPY,
            );
            return;
        }
        // During the underline animation only the tab strip is invalid.
        // Keep the hit map from the full paint triggered by activation.
        let strip_only = !fresh && self.message.is_empty()
            && (self.motion.tab.is_some() || self.current().web.is_some())
            && dirty.bottom <= (38. * self.scale).ceil() as i32;
        let clip=SaveDC(dc);
        if !fresh {
            IntersectClipRect(dc,dirty.left,dirty.top,dirty.right,dirty.bottom);
            // WS_CLIPCHILDREN clips the output DC, but not the memory DC.
            // Skip the corresponding pixels only if Windows confirms that
            // the live page covers them. Keep the split divider paintable.
            if self.current().web.is_some() && self.split.is_none() && dirty.bottom > self.area.1 {
                let R(x,y,w,h) = self.area;
                let page = RECT { left:x, top:y, right:x+w, bottom:y+h };
                if RectVisible(out, &page) == 0 {
                    ExcludeClipRect(dc, x, y, x+w, y+h);
                }
            }
        }
        c.fill(R(0, 0, w + 2, if strip_only { 39 } else { h + 2 }), 0, base);
        if glass && self.prefs.wallpaper<landscape::WALLPAPERS {
            // Tint the chrome with soft horizontal bands from the cached landscape.
            for i in 0..48 {
                let y = i * h / 48;
                if !fresh && c.p(y) >= dirty.bottom {
                    break;
                }
                const SKY: [[u32; 48]; landscape::WALLPAPERS] =
                    include!(concat!(env!("OUT_DIR"), "/glass.rs"));
                let sky = SKY[self.prefs.wallpaper % landscape::WALLPAPERS][i as usize];
                let tint = mix(base, sky, if self.prefs.light { 0.045 } else { 0.13 });
                c.fill(R(0, y, w + 2, (i + 1) * h / 48 - y + 1), 0, tint);
            }
        }
        if self.prefs.glass_skin(){c.glass_strip(w,h,self.internal_page!=0);}
        let geo = self.geometry();
        c.hit(R(0, 0, w, 38), A::Drag);
        if room_style {c.pixel_heart(15,13,2,0xf052a6);}
        else if c.cyber {c.slashes(12,12,2,14,c.signal());}
        else {c.text(R(12, 2, 24, 34), "✦", 22, accent, 600, true);}
        c.text(R(38, 2, 66, 34), if c.cyber{"AVELLO"}else{"Avello"}, 15, ink, 650, false);
        let mut x = 108;
        {
            let room = w - 266;
            let count = self.tabs.len() as i32;
            let tw = (room / count).clamp(90, 210);
            let slots = (room / tw).max(1) as usize;
            let start = (self.active + 1).saturating_sub(slots);
            let mut active_x = None;

            for (i, t) in self.tabs.iter().enumerate().skip(start).take(slots) {
                let r = R(x, 5, tw - 4, 28);
                c.hit(r, A::Select(i));
                let active = i == self.active;
                let hovered = matches!(self.hover, A::Select(j) | A::Close(j) | A::Mute(j) if j == i);
                if active {
                    active_x = Some(x);
                    if room_style {
                        c.fill(R(x+2,7,tw-4,28),5,0x90ddec);
                        c.card(r,5,field,0xdb79bb);
                    }else{c.card(r, 9, field, if glass { edge } else { mix(field, dim, 0.22) });}
                } else if hovered {
                    c.fill(r, 9, mix(base, surf, hover_t));
                } else if i + 1 < self.tabs.len() && i + 1 != self.active {
                    c.fill(R(x + tw - 3, 11, 1, 16), 0, mix(base, dim, 0.2));
                }
                if !active && self.split.is_some_and(|p|p.has(t.id)){
                    c.fill(R(x+4,31,tw-12,2),1,mix(base,accent,0.5));
                }
                if self.drag.is_some() && matches!(self.hover,A::Select(j)|A::Close(j) if j==i) {
                    c.fill(R(x, 31, tw - 5, 2), 1, accent);
                }
                let internal=pages::route(&t.url);
                if internal!=0{
                    c.icon(R(x+4,5,22,28),pages::PAGES[internal as usize].2,13,if active{accent}else{dim});
                } else if let Some(icon) = &t.icon {
                    c.fill(R(x + 6, 10, 18, 18), 5, if icon.1{0x263147}else{0xe9eef8});
                    DrawIconEx(
                        dc,
                        c.p(x + 8),
                        c.p(12),
                        icon.0,
                        c.p(14),
                        c.p(14),
                        0,
                        null_mut(),
                        DI_NORMAL,
                    );
                } else if t.asleep {
                    c.icon(R(x + 4, 5, 22, 28), "\u{e708}", 11, dim);
                } else {
                    c.text(
                        R(x + 4, 5, 22, 28),
                        if t.busy {
                            "◌"
                        } else if t.url.is_empty() {
                            "✦"
                        } else {
                            "●"
                        },
                        if t.web.is_none() { 14 } else { 10 },
                        if active { accent } else { dim },
                        500,
                        true,
                    );
                }
                let has_audio = t.audible || t.muted || t.media.playing();
                c.text(
                    R(x + 28, 4, tw - if has_audio { 80 } else { 56 }, 28),
                    &t.title,
                    12,
                    if active { ink } else { dim },
                    if active { 600 } else { 400 },
                    false,
                );
                if has_audio {
                    let audio = R(x + tw - 52, 8, 22, 22);
                    c.hit(audio, A::Mute(i));
                    if c.hover == A::Mute(i) {
                        c.fill(audio, 6, surf);
                    }
                    c.icon(
                        audio,
                        if t.muted { "\u{e74f}" } else if t.media.video() {"\u{e714}"} else { "\u{e767}" },
                        11,
                        if t.muted {
                            mix(dim, 0xe56b6f, 0.45)
                        } else {
                            accent
                        },
                    );
                }
                let close = R(x + tw - 28, 8, 22, 22);
                if t.pinned {
                    c.icon(close, "\u{e718}", 11, accent)
                } else {
                    c.hit(close, A::Close(i));
                    if c.hover == A::Close(i) {
                        c.fill(close, 6, surf);
                    }
                    c.icon(close, "\u{e711}", 9, dim);
                }
                x += tw;
            }
            if let Some(ax) = active_x {
                let (gx, gw) = if self.motion.tab.is_some()
                    && self.motion.tab_from != self.motion.tab_to
                {
                    let p = progress(self.motion.tab);
                    let gx = self.motion.tab_from
                        + ((self.motion.tab_to - self.motion.tab_from) as f32 * p).round()
                            as i32;
                    (gx + 13, (tw - 30).max(16))
                } else {
                    let gw = (((tw - 30) as f32) * progress(self.motion.tab)) as i32;
                    (ax + (tw - 4 - gw) / 2, gw)
                };
                if gw > 1 {
                    let clipped_x = gx.max(112).min(w - 170 - gw);
                    if c.cyber && gw>48 {
                        c.fill(R(clipped_x,31,gw-27,3),0,c.signal());
                        c.slashes(clipped_x+gw-25,29,3,5,c.signal());
                    }else{c.fill(R(clipped_x, 32, gw, 2), 1, accent);}
                }
            }
        }
        c.btn(R(x + 2, 5, 28, 28), "\u{e710}", A::New, false);
        c.btn(R(w - 116, 5, 36, 28), "\u{e921}", A::Min, false);
        c.btn(
            R(w - 78, 5, 36, 28),
            if IsZoomed(self.h) != 0 {
                "\u{e923}"
            } else {
                "\u{e922}"
            },
            A::Max,
            false,
        );
        c.btn(R(w - 40, 5, 36, 28), "\u{e8bb}", A::Quit, false);
        if strip_only {
            RestoreDC(dc,clip);
            BitBlt(out, dirty.left, dirty.top, dirty.right - dirty.left,
                dirty.bottom - dirty.top, dc, dirty.left, dirty.top, SRCCOPY);
            return;
        }
        draw_addr_strip(&mut c, self);
        if self.internal_page != 0 {
            let R(dx, dy, dw, dh) = geo.content;
            let extra = dw - 244;
            let h = dh + 100;
            self.page_navigation(&mut c,geo.page,geo.content);
            let state = SaveDC(dc);
            IntersectClipRect(dc, c.p(dx), c.p(dy), c.p(dx + dw), c.p(dy + dh));
            let ox = c.p(dx - 60);
            let oy = c.p(dy - 98);
            SetViewportOrgEx(dc, ox, oy, null_mut());
            let hit_start = c.hits.len();
            c.fill(R(73, 143, 210 + extra, 1), 0, mix(base, dim, 0.22));
            c.text(
                R(78, 102, if self.internal_page == 1 { 140 } else { 172 } + extra, 40),
                if self.internal_page==5 && self.settings_query.trim().is_empty(){
                    pages::GROUPS[self.settings_group].0
                }else if self.internal_page==5{"Результаты поиска"}else if self.internal_page==pages::DOWNLOADS{"Диспетчер загрузок"}else{pages::PAGES[self.internal_page as usize].1},
                19,
                ink,
                600,
                false,
            );
            if self.internal_page == 1 {
                c.btn(R(226 + extra, 106, 30, 30), "\u{e712}", A::BookmarksMenu, false);
            }
            c.btn(
                R(260 + extra, 106, 30, 30),
                "\u{e711}",
                A::Close(self.active),
                false,
            );
            let dl_rows=if self.internal_page==pages::DOWNLOADS {
                self.draw_download_header(&mut c,228+extra,field);
                self.download_rows()
            }else{Vec::new()};
            let tabs = self.internal_page == 3;
            let settings = if self.internal_page == 5 {
                self.settings_rows()
            } else {
                Arc::default()
            };
            let shield = if self.internal_page == 7 {
                self.shield_rows()
            } else {
                vec![]
            };
            if matches!(self.internal_page,1|2|5|8) {
                c.fill(
                    R(64, 150, 228 + extra, 30),
                    10,
                    if GetFocus() == self.passwords.search_edit {
                        mix(field, accent, 0.16)
                    } else {
                        field
                    },
                );
                c.fill(R(65, 151, 226 + extra, 28), 9, field);
                c.icon(R(70,151,28,28),"\u{e721}",13,dim);
                c.text(R(100,151,61,28),"Поиск",13,dim,500,false);
                c.fill(R(152,157,1,16),0,mix(field,dim,0.35));
            }
            let pass_rows=if self.internal_page==8 {
                self.password_panel_rows()
            } else {
                vec![]
            };
            let ext_rows = if self.internal_page == 9 {
                self.extension_rows()
            } else {
                vec![]
            };
            let prof_rows = if self.internal_page == 10 {
                self.profile_rows()
            } else {
                vec![]
            };
            let upd_rows = if self.internal_page == 11 {
                self.update_rows()
            } else {
                vec![]
            };
            let link_rows = if matches!(self.internal_page, 1 | 2) {
                self.link_rows()
            } else {
                Arc::default()
            };
            let (task_saves, task_download) = if self.internal_page == 6 {
                (
                    self.effective_mode().saves_memory(),
                    self.downloads.iter().any(|download| download.running)
                        || web::has_pending_downloads(),
                )
            } else {
                (true, false)
            };
            let len = if self.internal_page == 12 { 3 } else if self.internal_page == 11 {
                upd_rows.len()
            } else if self.internal_page == 10 {
                prof_rows.len()
            } else if self.internal_page == 9 {
                ext_rows.len()
            } else if self.internal_page == 8 {
                pass_rows.len()
            } else if self.internal_page == 7 {
                shield.len()
            } else if self.internal_page == 6 {
                4 + self.tabs.len()
            } else if self.internal_page == 4 {
                dl_rows.len()
            } else if self.internal_page == 5 {
                settings.len()
            } else if matches!(self.internal_page, 1 | 2) {
                link_rows.len()
            } else if tabs {
                self.tabs.len()
            } else {
                self.items().len()
            };
            if len==0 && self.internal_page==pages::DOWNLOADS {
                self.draw_download_empty(&c,228+extra,field);
            }else if len == 0 {
                c.text(R(72, if matches!(self.internal_page,1|2|5|8){196}else{155}, 206+extra, 32), if self.internal_page==5 || matches!(self.internal_page,1|2) && !self.link_search.query(self.internal_page).trim().is_empty(){"Ничего не найдено"}else{"Здесь пока пусто"}, 14, dim, 400, false);
            }
            let y_base = if self.internal_page==pages::DOWNLOADS { 278 } else if matches!(self.internal_page,1|2|5|8) { 190 } else { 150 };
            let stride=self.row_height();
            let rows = ((h - (y_base + 8)) / stride).max(1) as usize;
            let max_offset=len.saturating_sub(rows) as f32;
            self.scroll.target=self.scroll.target.min(max_offset);
            let pos=self.scroll.position().clamp(0.,max_offset);
            self.offset=pos.floor() as usize;
            let shift=(pos.fract()*stride as f32).round() as i32;
            let list_start=c.hits.len();
            IntersectClipRect(dc,c.p(60),c.p(y_base),c.p(60+dw),c.p(h-8));
            if len > rows {
                let track = h - (y_base + 8);
                let thumb = (track * rows as i32 / len as i32).max(20);
                let position = ((track-thumb) as f32 * pos/max_offset).round() as i32;
                c.fill(R(295 + extra, y_base + position, 3, thumb), 1, dim);
            }
            for i in self.offset..len.min(self.offset + rows + 2) {
                let y = y_base + (i - self.offset) as i32 * stride - shift;
                let row = R(64, y, 228 + extra, 39);
                if self.internal_page == 12 {
                    let (label, value) = match i {
                        0 => ("Avello Native", updater::CURRENT_VERSION),
                        1 => ("Внутренние страницы", "Без WebView2"),
                        _ => ("Настройки", "Ctrl+,"),
                    };
                    c.fill(row, 10, field);
                    c.text(R(74, y, 98 + extra, 39), label, 13, ink, 500, false);
                    c.text(R(173 + extra, y, 109, 39), value, 12, accent, 500, true);
                    continue;
                }
                if self.internal_page == 11 {
                    match &upd_rows[i] {
                        updater::UpdateRow::CurrentVersion => {
                            c.fill(row, 10, mix(field, accent, 0.12));
                            c.icon(R(70, y + 4, 28, 31), "\u{e895}", 14, accent);
                            c.text(
                                R(100, y, 184 + extra, 39),
                                &format!("Avello Native · {}", updater::CURRENT_VERSION),
                                13,
                                ink,
                                600,
                                false,
                            );
                        }
                        updater::UpdateRow::CheckButton => {
                            let busy = matches!(
                                self.updater.status,
                                updater::Status::Checking | updater::Status::Downloading(_)
                            );
                            let a = A::Update(0);
                            if !busy {
                                c.hit(row, a);
                                c.fill(row, 10, if self.hover == a { surf } else { field });
                            } else {
                                c.fill(row, 10, field);
                            }
                            c.icon(
                                R(70, y + 4, 28, 31),
                                "\u{e72c}",
                                14,
                                if busy { dim } else { accent },
                            );
                            c.text(
                                R(100, y, 184 + extra, 39),
                                "Проверить обновления",
                                13,
                                if busy { dim } else { ink },
                                500,
                                false,
                            );
                        }
                        updater::UpdateRow::PrimaryAction => {
                            let is_ready =
                                matches!(self.updater.status, updater::Status::Ready { .. });
                            let a = A::Update(if is_ready { 2 } else { 1 });
                            c.hit(row, a);
                            c.fill(
                                row,
                                10,
                                if self.hover == a {
                                    mix(accent, ink, 0.18)
                                } else {
                                    accent
                                },
                            );
                            let label = match &self.updater.status {
                                updater::Status::Available(info) => {
                                    format!("Скачать Avello v{}", info.version)
                                }
                                updater::Status::Ready { .. } => "Перезапустить и обновить".into(),
                                _ => String::new(),
                            };
                            c.text(row, &label, 13, base, 600, true);
                        }
                        updater::UpdateRow::OpenRelease => {
                            let a = A::Update(3);
                            c.hit(row, a);
                            c.fill(row, 10, if self.hover == a { surf } else { field });
                            c.icon(R(70, y + 4, 28, 31), "\u{e8a7}", 14, accent);
                            c.text(
                                R(100, y, 184 + extra, 39),
                                "Список изменений на GitHub",
                                13,
                                ink,
                                500,
                                false,
                            );
                        }
                        updater::UpdateRow::Rollback(version) => {
                            let a = A::Update(6);
                            c.hit(row, a);
                            c.fill(row, 10, if self.hover == a { surf } else { field });
                            c.icon(R(70, y, 28, 39), "\u{e7a7}", 14, accent);
                            c.text(R(104,y,180+extra,21), &format!("Вернуться к версии {version}"), 13, ink, 500, false);
                            c.text(R(104,y+19,180+extra,18), "С перезапуском браузера. Профиль сохранится", 11, dim, 400, false);
                        }
                        updater::UpdateRow::ToggleAuto => {
                            let a = A::Update(4);
                            let on = self.prefs.auto_update;
                            c.hit(row, a);
                            c.fill(row, 10, if self.hover == a { surf } else { field });
                            c.text(
                                R(74, y, 159 + extra, 39),
                                "Проверять автоматически",
                                13,
                                ink,
                                500,
                                false,
                            );
                            c.fill(
                                R(237 + extra, y + 10, 40, 20),
                                10,
                                if on { accent } else { mix(surf, dim, 0.45) },
                            );
                            c.fill(
                                R(extra + if on { 259 } else { 240 }, y + 13, 14, 14),
                                7,
                                if on { base } else { ink },
                            );
                        }
                        updater::UpdateRow::Status(msg) | updater::UpdateRow::Notes(msg) => {
                            let col = if matches!(upd_rows[i], updater::UpdateRow::Status(_)) {
                                accent
                            } else {
                                dim
                            };
                            c.text(R(74, y, 208 + extra, 39), msg, 12, col, 400, false);
                        }
                    }
                    continue;
                }
                if self.internal_page == 10 {
                    match &prof_rows[i] {
                        profiles::ProfileRow::Create => {
                            let a = A::Profile(0);
                            c.hit(row, a);
                            c.fill(
                                row,
                                10,
                                if self.hover == a {
                                    mix(surf, accent, 0.22)
                                } else {
                                    mix(field, accent, 0.14)
                                },
                            );
                            c.icon(R(70, y + 4, 28, 31), "\u{e710}", 14, accent);
                            c.text(
                                R(100, y, 184 + extra, 39),
                                "Новый профиль",
                                13,
                                ink,
                                600,
                                false,
                            );
                        }
                        profiles::ProfileRow::Guest => {
                            let a = A::Profile(1);
                            c.hit(row, a);
                            c.fill(row, 10, if self.hover == a { surf } else { field });
                            c.icon(R(70, y + 4, 28, 31), "\u{e77b}", 14, dim);
                            c.text(
                                R(100, y, 184 + extra, 39),
                                "Гостевое окно",
                                13,
                                ink,
                                500,
                                false,
                            );
                        }
                        profiles::ProfileRow::Section(title) => {
                            c.text(R(74, y + 8, 208 + extra, 26), title, 12, accent, 600, false);
                        }
                        profiles::ProfileRow::Entry(idx) => {
                            let Some(entry) = self.profiles.registry.items.get(*idx) else {
                                continue;
                            };
                            let is_current =
                                !self.profiles.guest && entry.id == self.profiles.current_id;
                            let is_open = is_current
                                || profiles::is_profile_open(&profiles::profile_dir(
                                    &profiles::active_root(),
                                    &entry.id,
                                ));
                            let card_act = A::ProfileItem(*idx, 0);
                            let menu_act = A::ProfileItem(*idx, 2);
                            c.hit(row, card_act);
                            c.fill(
                                row,
                                10,
                                if is_current
                                    || matches!(self.hover, A::ProfileItem(hi, _) if hi == *idx)
                                {
                                    surf
                                } else {
                                    field
                                },
                            );
                            let pcol = profiles::avatar_color(entry.color, self.prefs.light);
                            let picon = profiles::ICONS[entry.icon % profiles::ICONS.len()].1;
                            let av_r = R(70, y + 6, 26, 26);
                            c.fill(av_r, 13, pcol);
                            c.icon(av_r, picon, 13, base);
                            c.text(
                                R(104, y + 2, 148 + extra, 18),
                                &entry.name,
                                13,
                                ink,
                                600,
                                false,
                            );
                            let state = if is_current {
                                "Текущий"
                            } else if is_open {
                                "Открыт"
                            } else {
                                "Закрыт"
                            };
                            c.text(
                                R(104, y + 20, 148 + extra, 17),
                                state,
                                12,
                                if is_current { accent } else { dim },
                                400,
                                false,
                            );
                            c.btn(R(258 + extra, y + 5, 28, 28), "\u{e712}", menu_act, false);
                        }
                        profiles::ProfileRow::Status(msg) => {
                            c.text(R(74, y, 208 + extra, 39), msg, 12, dim, 400, false);
                        }
                    }
                    continue;
                }
                if self.internal_page == 9 {
                    match &ext_rows[i] {
                        extensions::ExtRow::InstallStore => {
                            let a = A::Extension(0);
                            c.hit(row, a);
                            c.fill(
                                row,
                                10,
                                if self.hover == a {
                                    mix(surf, accent, 0.22)
                                } else {
                                    mix(field, accent, 0.14)
                                },
                            );
                            c.icon(R(70, y + 4, 28, 31), "\u{e710}", 14, accent);
                            c.text(
                                R(100, y, 184 + extra, 39),
                                "Из Chrome / Edge",
                                13,
                                ink,
                                600,
                                false,
                            );
                        }
                        extensions::ExtRow::InstallFolder => {
                            let a = A::Extension(1);
                            c.hit(row, a);
                            c.fill(row, 10, if self.hover == a { surf } else { field });
                            c.icon(R(70, y + 4, 28, 31), "\u{e838}", 14, accent);
                            c.text(
                                R(100, y, 184 + extra, 39),
                                "Загрузить папку…",
                                13,
                                ink,
                                500,
                                false,
                            );
                        }
                        extensions::ExtRow::InstallArchive => {
                            let a = A::Extension(2);
                            c.hit(row, a);
                            c.fill(row, 10, if self.hover == a { surf } else { field });
                            c.icon(R(70, y + 4, 28, 31), "\u{e7b8}", 14, accent);
                            c.text(
                                R(100, y, 184 + extra, 39),
                                "Установить .crx / .zip…",
                                13,
                                ink,
                                500,
                                false,
                            );
                        }
                        extensions::ExtRow::ImportBrowser => {
                            let a = A::Extension(3);
                            c.hit(row, a);
                            c.fill(row, 10, if self.hover == a { surf } else { field });
                            c.icon(R(70, y + 4, 28, 31), "\u{e8b5}", 14, accent);
                            c.text(
                                R(100, y, 184 + extra, 39),
                                "Импорт из Chrome / Edge…",
                                13,
                                ink,
                                500,
                                false,
                            );
                        }
                        extensions::ExtRow::Section(title) => {
                            c.text(R(74, y + 8, 208 + extra, 26), title, 12, accent, 600, false);
                        }
                        extensions::ExtRow::Entry(idx) => {
                            let Some(item) = self.extensions.items.get(*idx) else {
                                continue;
                            };
                            let card_act = A::ExtensionItem(*idx, 0);
                            let toggle_act = A::ExtensionItem(*idx, 1);
                            let menu_act = A::ExtensionItem(*idx, 2);
                            c.hit(row, card_act);
                            c.fill(
                                row,
                                10,
                                if matches!(self.hover, A::ExtensionItem(hi, _) if hi == *idx) {
                                    surf
                                } else {
                                    field
                                },
                            );
                            c.text(
                                R(74, y + 2, 134 + extra, 18),
                                &item.name,
                                13,
                                ink,
                                600,
                                false,
                            );
                            let sub = format!(
                                "v{} · MV{}{}",
                                item.version,
                                item.manifest_version,
                                if item.enabled { "" } else { " · выкл." }
                            );
                            c.text(
                                R(74, y + 20, 134 + extra, 17),
                                &sub,
                                12,
                                if item.enabled { dim } else { mix(dim, base, 0.35) },
                                400,
                                false,
                            );
                            let sw_r = R(214 + extra, y + 10, 40, 20);
                            c.hit(sw_r, toggle_act);
                            c.fill(
                                sw_r,
                                10,
                                if item.enabled {
                                    accent
                                } else {
                                    mix(surf, dim, 0.45)
                                },
                            );
                            c.fill(
                                R(extra + if item.enabled { 236 } else { 217 }, y + 13, 14, 14),
                                7,
                                if item.enabled { base } else { ink },
                            );
                            c.btn(R(258 + extra, y + 5, 28, 28), "\u{e712}", menu_act, false);
                        }
                        extensions::ExtRow::Status(msg) => {
                            c.text(R(74, y, 208 + extra, 39), msg, 12, dim, 400, false);
                        }
                    }
                    continue;
                }
                if self.internal_page == 8 {
                    match &pass_rows[i] {
                        passwords::PanelRow::AddButton => {
                            let a = A::Password(0);
                            c.hit(row, a);
                            c.fill(
                                row,
                                10,
                                if self.hover == a {
                                    mix(surf, accent, 0.22)
                                } else {
                                    mix(field, accent, 0.14)
                                },
                            );
                            c.icon(R(70, y + 4, 28, 31), "\u{e710}", 14, accent);
                            c.text(
                                R(100, y, 184 + extra, 39),
                                "Добавить пароль",
                                13,
                                ink,
                                600,
                                false,
                            );
                        }
                        passwords::PanelRow::GenerateButton => {
                            let a = A::Password(1);
                            c.hit(row, a);
                            c.fill(row, 10, if self.hover == a { surf } else { field });
                            c.icon(R(70, y + 4, 28, 31), "\u{e8d7}", 14, accent);
                            c.text(
                                R(100, y, 184 + extra, 39),
                                "Сгенерировать пароль",
                                13,
                                ink,
                                500,
                                false,
                            );
                        }
                        passwords::PanelRow::Section(title) => {
                            c.text(R(74, y + 8, 208 + extra, 26), title, 12, accent, 600, false);
                        }
                        passwords::PanelRow::Entry { id, matching } => {
                            let Some(entry) = self.passwords.entry(*id) else {
                                continue;
                            };
                            let a = A::PasswordEntry(*id, 0);
                            c.hit(row, a);
                            c.fill(
                                row,
                                10,
                                if matches!(self.hover, A::PasswordEntry(hid, _) if hid == *id) {
                                    surf
                                } else {
                                    field
                                },
                            );
                            let tw = if *matching { 108 + extra } else { 134 + extra };
                            let revealed = self.passwords.revealed == Some(*id);
                            let sub = if revealed {
                                entry.password.as_str()
                            } else if entry.username.is_empty() {
                                "••••••••"
                            } else {
                                entry.username.as_str()
                            };
                            c.text(R(74, y + 2, tw, 18), &entry.host, 13, ink, 600, false);
                            c.text(
                                R(74, y + 20, tw, 17),
                                sub,
                                12,
                                if revealed { accent } else { dim },
                                400,
                                false,
                            );
                            if *matching {
                                c.btn(
                                    R(186 + extra, y + 5, 26, 28),
                                    "\u{e8d7}",
                                    A::PasswordEntry(*id, 0),
                                    true,
                                );
                            }
                            c.btn(
                                R(212 + extra, y + 5, 26, 28),
                                "\u{e8c8}",
                                A::PasswordEntry(*id, 1),
                                false,
                            );
                            c.btn(
                                R(238 + extra, y + 5, 26, 28),
                                "\u{e7b3}",
                                A::PasswordEntry(*id, 2),
                                revealed,
                            );
                            c.btn(
                                R(264 + extra, y + 5, 26, 28),
                                "\u{e712}",
                                A::PasswordEntry(*id, 3),
                                false,
                            );
                        }
                        passwords::PanelRow::TogglePasswords | passwords::PanelRow::ToggleForms => {
                            let is_pass =
                                matches!(pass_rows[i], passwords::PanelRow::TogglePasswords);
                            let a = A::Password(if is_pass { 2 } else { 3 });
                            let on = if is_pass {
                                self.prefs.passwords
                            } else {
                                self.prefs.forms
                            };
                            let label = if is_pass {
                                "Предлагать сохранять"
                            } else {
                                "Автозаполнение форм"
                            };
                            c.hit(row, a);
                            c.fill(row, 10, if self.hover == a { surf } else { field });
                            c.text(R(74, y, 159 + extra, 39), label, 13, ink, 500, false);
                            c.fill(
                                R(237 + extra, y + 10, 40, 20),
                                10,
                                if on { accent } else { mix(surf, dim, 0.45) },
                            );
                            c.fill(
                                R(extra + if on { 259 } else { 240 }, y + 13, 14, 14),
                                7,
                                if on { base } else { ink },
                            );
                        }
                        passwords::PanelRow::ClearPasswords
                        | passwords::PanelRow::ClearForms
                        | passwords::PanelRow::ImportCsv
                        | passwords::PanelRow::ExportCsv => {
                            let (a, label, click, weight) = match &pass_rows[i] {
                                passwords::PanelRow::ClearPasswords => (
                                    A::Password(4),
                                    "Удалить все пароли…",
                                    self.passwords.pending.is_none(),
                                    600,
                                ),
                                passwords::PanelRow::ClearForms => (
                                    A::Password(5),
                                    "Очистить данные форм…",
                                    self.passwords.pending.is_none(),
                                    600,
                                ),
                                passwords::PanelRow::ImportCsv => {
                                    (A::Password(6), "Импорт из CSV…", true, 500)
                                }
                                passwords::PanelRow::ExportCsv => {
                                    (A::Password(7), "Экспорт в CSV…", true, 500)
                                }
                                _ => unreachable!(),
                            };
                            if click {
                                c.hit(row, a);
                                c.fill(row, 10, if self.hover == a { surf } else { field });
                            }
                            c.text(
                                R(74, y, 208 + extra, 39),
                                label,
                                if click { 13 } else { 12 },
                                if click { ink } else { dim },
                                if click { weight } else { 400 },
                                false,
                            );
                        }
                        passwords::PanelRow::Status(msg) => {
                            c.text(R(74, y, 208 + extra, 39), msg, 12, dim, 400, false);
                        }
                    }
                    continue;
                }
                if self.internal_page == 7 {
                    use shield::Row;
                    let width = row.2;
                    match &shield[i] {
                        Row::Site(host, count) => {
                            c.fill(row, 10, mix(field, accent, 0.10));
                            c.icon(R(70, y, 28, 39), "\u{e83d}", 16, accent);
                            c.text(R(104, y, width-212, 39), host, 14, ink, 600, false);
                            c.text(R(row.0+width-168, y, 160, 39), &format!("Заблокировано · {count}"), 12, accent, 600, true);
                        }
                        Row::Totals(totals) => {
                            let col = (width-12)/3;
                            for (j, label) in ["Реклама", "Трекеры", "Окна"].iter().enumerate() {
                                let x = row.0 + (col+6)*j as i32;
                                c.fill(R(x, y, col, 39), 10, field);
                                c.text(R(x+12, y, col-76, 39), label, 12, dim, 500, false);
                                c.text(R(x+col-66, y, 60, 39), &totals[j].to_string(), 15, ink, 600, true);
                            }
                        }
                        Row::Control(action, glyph, label, hint, value) => {
                            let a = A::Shield(*action);
                            c.hit(row, a);
                            c.fill(row, 10, if self.hover == a { surf } else { field });
                            c.icon(R(70, y, 28, 39), glyph, 14, accent);
                            let control_w = match value.chars().count() {
                                0..=5 => 62,
                                6..=10 => 88,
                                _ => 142.min(width / 3),
                            };
                            let text_w = width - 56 - control_w;
                            c.text(R(104,y,text_w,if hint.is_empty(){39}else{21}),label,13,ink,500,false);
                            if !hint.is_empty() {
                                c.text(R(104,y+19,text_w,18),hint,11,dim,400,false);
                            }
                            let pill = R(row.0+width-control_w-8, y+6, control_w, 27);
                            c.fill(pill, 8, mix(field, accent, 0.10));
                            c.text(pill, value, 12, accent, 600, true);
                        }
                        Row::Section(label) => {
                            c.text(R(74, y, width-18, 39),label,13,dim,600,false);
                        }
                        Row::Domain(name, count) => {
                            c.text(R(74, y, width-90, 39),name,13,ink,500,false);
                            c.text(R(row.0+width-76, y, 68, 39), &count.to_string(), 13, accent, 600,true);
                        }
                        Row::Entry(time, host, details) => {
                            c.fill(row, 9, field);
                            c.text(R(72,y,62,39), time, 12, accent, 600, true);
                            c.fill(R(139,y+8,1,23),0,mix(field,dim,0.30));
                            c.text(R(151,y,width-95,21),host,13,ink,600,false);
                            c.text(R(151,y+19,width-95,18),details,11,dim,400,false);
                        }
                    }
                    continue;
                }
                if self.internal_page == 6 {
                    if i < 3 {
                        c.fill(row, 10, if i == 0 { surf } else { field });
                        c.text(
                            R(74, y, 204, 20),
                            [
                                "Всего · рабочая память",
                                "Оболочка Avello",
                                "Процессы WebView2",
                            ][i],
                            13,
                            ink,
                            600,
                            false,
                        );
                        c.text(
                            R(74, y + 19, 208, 18),
                            &self.monitor.rows[i],
                            12,
                            accent,
                            500,
                            false,
                        );
                    } else if i == 3 {
                        let a = A::TrimRam;
                        c.hit(row, a);
                        c.fill(
                            row,
                            10,
                            if self.hover == a {
                                mix(surf, accent, 0.22)
                            } else {
                                mix(field, accent, 0.14)
                            },
                        );
                        c.icon(R(70, y + 4, 28, 31), "\u{e9d9}", 14, accent);
                        c.text(
                            R(100, y, 184 + extra, 39),
                            "Освободить RAM",
                            13,
                            ink,
                            600,
                            false,
                        );
                    } else {
                        let j = i - 4;
                        let tab = &self.tabs[j];
                        let action = A::Select(j);
                        c.hit(row, action);
                        if j == self.active || self.hover == action {
                            c.fill(row, 9, surf)
                        }
                        c.text(R(74, y, 170 + extra, 20), &tab.title, 13, ink, 500, false);
                        let status = if tab.web.is_some() {
                            tab.sleep_reason(
                                j == self.active,
                                self.split.is_some_and(|pane| pane.has(tab.id)),
                                self.prefs.protected(&tab.url),
                                task_saves,
                                task_download,
                            )
                        } else {
                            tab.state(j == self.active)
                        };
                        c.text(
                            R(74, y + 19, 170 + extra, 18),
                            status,
                            12,
                            if tab.health.warning().is_some() {
                                if self.prefs.light { 0x9a4800 } else { 0xffbf72 }
                            } else if tab.asleep { accent } else { dim },
                            400,
                            false,
                        );
                        if j != self.active
                            && !tab.pinned
                            && tab.web.is_some()
                            && !tab.busy
                            && tab.health.warning().is_none()
                            && !tab.pending
                            && !tab.asleep
                            && self.effective_mode().saves_memory()
                        {
                            c.btn(
                                R(251 + extra, y + 3, 32, 32),
                                "\u{e708}",
                                A::Release(j, false),
                                false,
                            );
                        }
                    }
                    continue;
                }
                if self.internal_page == 5 {
                    let (key,name,value)=&settings[i];
                    let action=A::Option(*key);
                    let row=R(64,y,228+extra,stride-5);
                    c.hit(row,action);
                    if self.prefs.glass_skin(){
                        let hot=self.hover==action;
                        c.card(row,10,if hot{mix(field,surf,hover_t)}else{mix(base,field,0.81)},mix(field,accent,if hot{0.61}else{0.16}));
                    }else{c.fill(row,11,if self.hover==action{surf}else{mix(base,field,0.78)});}
                    let samples=*key==0 && dw>=680;
                    let label_width=53+extra-if samples{58}else{0};
                    let center=y+row.3/2;
                    if stride>44{
                        c.text(R(80,y+4,label_width,26),name,15,ink,600,false);
                        c.text(R(80,y+29,label_width,23),pages::hint(*key),13,dim,400,false);
                    } else {
                        c.text(R(80,y,label_width,row.3),name,14,ink,500,false);
                    }
                    if samples {
                        for (i,theme) in design::THEMES[..2].iter().enumerate(){
                            let x=extra+74+i as i32*25;
                            let a=A::Palette(i);
                            c.hit(R(x,center-14,25,28),a);
                            c.fill(R(x+1,center-11,22,22),11,if self.prefs.theme_id.is_empty() && design::theme_index(&self.prefs)==i{accent}else if self.hover==a{ink}else{dim});
                            c.fill(R(x+3,center-9,18,18),9,theme.1);
                            c.fill(R(x+8,center-4,8,8),4,theme.2);
                        }
                    }
                    if matches!(key,1|4|5|7|10|11|16|22|27|34|35|42|43) {
                        let on=value=="Вкл.";
                        c.fill(R(237+extra,center-10,40,20),10,if on{accent}else{mix(surf,dim,0.45)});
                        c.fill(R(extra+if on{259}else{240},center-7,14,14),7,if on{base}else{ink});
                    }else{
                        c.text(R(134+extra,y,140,row.3),value,13,accent,600,true);
                        c.icon(R(266+extra,y,22,row.3),"\u{e76c}",10,dim);
                    }
                    continue;
                }
                if self.internal_page == 4 {
                    self.draw_download_card(&mut c,&self.downloads[dl_rows[i]],y,228+extra,field);
                    continue;
                }
                if matches!(self.internal_page, 1 | 2) {
                    let index = link_rows[i];
                    let (title, url) = &self.items()[index];
                    let action = A::Item(index);
                    c.hit(row, action);
                    if self.hover == action {
                        c.fill(row, 9, surf);
                    }
                    c.icon(R(70, y, 28, 39), if self.internal_page == 1 {"\u{e734}"} else {"\u{e81c}"}, 14, accent);
                    c.text(R(104, y + 1, 180 + extra, 20), if title.is_empty() {url} else {title}, 13, ink, 600, false);
                    c.text(R(104, y + 20, 180 + extra, 18), url, 12, dim, 400, false);
                    continue;
                }
                let (title, action) = if tabs {
                    (&self.tabs[i].title, A::Select(i))
                } else {
                    (&self.items()[i].0, A::Item(i))
                };

                let r = R(64, y, 228 + extra, 39);
                c.hit(r, action);
                if self.hover == action || (tabs && i == self.active) {
                    c.fill(r, 9, surf)
                }
                if tabs {
                    let tab = &self.tabs[i];
                    if let Some(ico) = &tab.icon {
                        DrawIconEx(
                            dc,
                            c.p(73),
                            c.p(y + 11),
                            ico.0,
                            c.p(16),
                            c.p(16),
                            0,
                            null_mut(),
                            DI_NORMAL,
                        );
                    } else {
                        c.icon(
                            R(68, y, 26, 39),
                            if tab.pinned { "\u{e718}" } else { "\u{e774}" },
                            14,
                            dim,
                        );
                    }
                    let has_audio = tab.audible || tab.muted || tab.media.playing();
                    c.text(
                        R(99, y, if has_audio { 125 } else { 155 } + extra, 39),
                        title,
                        13,
                        if i == self.active { accent } else { ink },
                        500,
                        false,
                    );
                    if has_audio {
                        let audio = R(226 + extra, y + 5, 28, 28);
                        c.hit(audio, A::Mute(i));
                        if c.hover == A::Mute(i) {
                            c.fill(audio, 8, surf);
                        }
                        c.icon(
                            audio,
                            if tab.muted { "\u{e74f}" } else if tab.media.video() {"\u{e714}"} else { "\u{e767}" },
                            13,
                            if tab.muted {
                                mix(dim, 0xe56b6f, 0.45)
                            } else {
                                accent
                            },
                        );
                    }
                    if !tab.pinned {
                        c.btn(
                            R(256 + extra, y + 4, 30, 30),
                            "\u{e711}",
                            A::Close(i),
                            false,
                        );
                    }
                } else {
                    c.text(R(74, y, 206 + extra, 39), title, 14, ink, 500, false);
                }
            }
            let (top,bottom)=(c.p(y_base),c.p(h-8));
            for (r,_) in &mut c.hits[list_start..] {
                let end=(r.1+r.3).min(bottom);
                r.1=r.1.max(top);
                r.3=(end-r.1).max(0);
            }
            for (r, _) in &mut c.hits[hit_start..] {
                r.0 += ox;
                r.1 += oy;
            }
            RestoreDC(dc, state);
        }
        if self.has_password_offer() {
            if let Some(offer) = &self.passwords.offer {
                let R(bx, by_page, bw, _) = geo.page;
                let by = by_page - 44 - if self.has_find_bar() { 38 } else { 0 };
                if glass {
                    c.fill(R(bx, by, bw, 38), 12, edge);
                }
                c.fill(R(bx + 1, by + 1, bw - 2, 36), 11, field);
                c.icon(R(bx + 8, by + 2, 32, 34), "\u{e8d7}", 16, accent);
                let user_label = if offer.username.is_empty() {
                    "без логина"
                } else {
                    offer.username.as_str()
                };
                let prompt = format!(
                    "{} пароль для {} ({})?",
                    if offer.update {
                        "Обновить"
                    } else {
                        "Сохранить"
                    },
                    offer.host,
                    user_label
                );
                c.text(
                    R(bx + 44, by, (bw - 248).max(80), 38),
                    &prompt,
                    13,
                    ink,
                    500,
                    false,
                );
                let save_r = R(bx + bw - 196, by + 5, 92, 28);
                c.hit(save_r, A::PasswordOffer(true));
                c.fill(
                    save_r,
                    9,
                    if self.hover == A::PasswordOffer(true) {
                        mix(accent, ink, 0.18)
                    } else {
                        accent
                    },
                );
                c.text(save_r, "Сохранить", 12, base, 600, true);
                let skip_r = R(bx + bw - 98, by + 5, 90, 28);
                c.hit(skip_r, A::PasswordOffer(false));
                c.fill(
                    skip_r,
                    9,
                    if self.hover == A::PasswordOffer(false) {
                        surf
                    } else {
                        mix(field, base, 0.25)
                    },
                );
                c.text(skip_r, "Не сейчас", 12, ink, 500, true);
            }
        } else if self.has_update_banner() {
            let (is_ready, ver) = match &self.updater.status {
                updater::Status::Available(info) => (false, info.version.as_str()),
                updater::Status::Ready { info, .. } => (true, info.version.as_str()),
                _ => (false, ""),
            };
            if !ver.is_empty() {
                let R(bx, by_page, bw, _) = geo.page;
                let by = by_page - 44 - if self.has_find_bar() { 38 } else { 0 };
                c.card(R(bx, by, bw, 38), 12, field, if glass { edge } else { mix(field, accent, 0.3) });
                c.icon(R(bx + 8, by + 2, 32, 34), "\u{e895}", 16, accent);
                let prompt = if is_ready {
                    format!("Обновление Avello v{ver} проверено и готово к установке")
                } else {
                    format!("Доступно обновление Avello v{ver}")
                };
                c.text(
                    R(bx + 44, by, (bw - 270).max(80), 38),
                    &prompt,
                    13,
                    ink,
                    500,
                    false,
                );
                let act_op = if is_ready { 2 } else { 1 };
                let act_r = R(bx + bw - 216, by + 5, 114, 28);
                c.hit(act_r, A::Update(act_op));
                c.fill(
                    act_r,
                    9,
                    if self.hover == A::Update(act_op) {
                        mix(accent, ink, 0.18)
                    } else {
                        accent
                    },
                );
                c.text(
                    act_r,
                    if is_ready { "Перезапустить" } else { "Обновить" },
                    12,
                    base,
                    600,
                    true,
                );
                let skip_r = R(bx + bw - 96, by + 5, 88, 28);
                c.hit(skip_r, A::Update(5));
                c.fill(
                    skip_r,
                    9,
                    if self.hover == A::Update(5) {
                        surf
                    } else {
                        mix(field, base, 0.25)
                    },
                );
                c.text(skip_r, "Позже", 12, ink, 500, true);
            }
        }
        if self.has_find_bar() {
            let fw = 340.min(geo.page.2);
            let fx = geo.page.0 + geo.page.2 - fw;
            let fy = geo.page.1 - 36;
            let focused = GetFocus() == self.find.edit;
            c.card(
                R(fx, fy, fw, 32),
                9,
                field,
                if focused {
                    accent
                } else if glass {
                    edge
                } else {
                    mix(field, dim, 0.25)
                },
            );
            c.icon(R(fx + 6, fy + 2, 24, 28), "\u{e721}", 13, dim);
            let counter = if self.find.query.is_empty() {
                String::new()
            } else {
                format!("{} / {}", self.find.current, self.find.total)
            };
            let counter_col = if !self.find.query.is_empty() && self.find.total == 0 {
                0xe56b6f
            } else {
                dim
            };
            if !counter.is_empty() {
                c.text(
                    R(fx + fw - 144, fy, 54, 32),
                    &counter,
                    12,
                    counter_col,
                    500,
                    true,
                );
            }
            c.btn(R(fx + fw - 88, fy + 2, 28, 28), "\u{e70e}", A::Find(1), false);
            c.btn(R(fx + fw - 60, fy + 2, 28, 28), "\u{e70d}", A::Find(2), false);
            c.btn(R(fx + fw - 32, fy + 2, 28, 28), "\u{e711}", A::Find(0), false);
        }
        if self.internal_page==0 && self.tabs[self.active].web.is_none() && !self.launching {
            if self.prefs.icons && self.prefs.shortcuts {self.tile_icons.load(&self.prefs.tiles);}
            if self.scene.is_empty() && self.prefs.wallpaper!=start::PLAIN{
                if self.prefs.wallpaper==themes::IMPORTED{
                    if let Some(data)=themes::image(&self.prefs.theme_id){self.scene=data}
                    else{self.prefs.wallpaper=start::PLAIN;self.notify("Тема недоступна")}
                }else if self.prefs.wallpaper==start::CUSTOM{
                  if let Some(pixels)=start::read(){self.scene=pixels}
                  else{self.prefs.wallpaper=start::PLAIN;self.notify("Фон недоступен")}
                }else{self.scene=landscape::wallpaper(self.prefs.wallpaper)}
                if !self.scene.is_empty(){
                    self.scene=start::effects(std::mem::take(&mut self.scene),&self.prefs);
                }
            }
            self.home(&mut c, dirty);
        } else if self.tabs[self.active].web.is_some() {
            let R(px, py, pw, ph) = geo.page;
            let bcol = if glass { edge } else { mix(base, dim, 0.22) };
            c.fill(R(px - 1, py - 1, pw + 2, 1), 0, bcol);
            c.fill(R(px - 1, py + ph, pw + 2, 1), 0, bcol);
            c.fill(R(px - 1, py, 1, ph), 0, bcol);
            c.fill(R(px + pw, py, 1, ph), 0, bcol);
            if let Some(p)=self.split{
                let [a,b,divider]=p.parts(geo.page);
                let R(x,y,w,h)=divider;
                c.hit(divider,A::Divider);
                let hot=self.hover==A::Divider||p.dragging;
                c.fill(divider,0,if hot{surf}else{base});
                let grip=if p.vertical(geo.page){R(x+w/2-24,y+3,48,4)}else{R(x+3,y+h/2-24,4,48)};
                c.fill(grip,2,if hot{accent}else{dim});
                let active=if self.current().id==p.ids[0]{a}else{b};
                c.fill(R(active.0,active.1-1,active.2,1),0,accent);
            }
        }
        if !self.message.is_empty() {
            let enter = if self.prefs.motion && self.motion.toast.is_some() {
                ease_out_back(progress_ms(self.motion.toast, 220.)).min(1.12)
            } else {
                1.
            };
            let exit = if self.prefs.motion {
                self.until.map_or(1., |u| {
                    let rem = u.saturating_duration_since(Instant::now()).as_secs_f32() * 1000.;
                    if rem < 220. {
                        (rem / 220.).clamp(0., 1.)
                    } else {
                        1.
                    }
                })
            } else {
                1.
            };
            let dy = ((1. - enter.min(exit)) * -36.).round() as i32;
            let tr = R(w / 2 - 164, 4 + dy, 328, 30);
            c.card(tr, 10, mix(field, surf, 0.55), mix(surf, accent, 0.4));
            c.fill(R(tr.0 + 11, tr.1 + 11, 7, 7), 3, accent);
            c.text(
                R(tr.0 + 24, tr.1, 294, 30),
                &self.message,
                13,
                ink,
                600,
                true,
            );
        }
        RestoreDC(dc,clip);
        self.regions = c.hits;
        BitBlt(
            out,
            dirty.left,
            dirty.top,
            dirty.right - dirty.left,
            dirty.bottom - dirty.top,
            dc,
            dirty.left,
            dirty.top,
            SRCCOPY,
        );
        if self.first.elapsed().as_secs() < 5 && self.minute == 61 {
            let _ = std::fs::write(
                path().join("first-paint.txt"),
                format!("{} ms", self.first.elapsed().as_millis()),
            );
            self.minute = 60;
        }
    }

    pub fn search_box(&self)->R{
        let R(left,top,pw,ph)=self.geometry().page;
        if self.cyber_home_enabled(){return self.cyber_box();}
        let cap=self.tile_capacity();
        let pages=self.prefs.tiles.len().div_ceil(cap).max(1);
        let count=(self.prefs.tiles.len()-(self.tile_page%pages)*cap).min(cap);
        let two=self.prefs.shortcuts && count+1>((pw-32)/86).clamp(2,6) as usize;
        let cy=top+(ph*43/100).min(ph-if two{305}else{208}).max(166);
        let span=self.prefs.skin().map_or(600,|s|i32::from(s.search_width)).min((pw-32).max(120));
        R(left+pw/2-span/2,cy,span,58)
    }
    unsafe fn home(&self, c: &mut Canvas, dirty: RECT) {
        use landscape::{W,H};
        let R(x, y, width, height) = self.area;
        let d = self.px(if c.cyber{2}else{28});
        let region = CreateRoundRectRgn(x, y, x + width + 1, y + height + 1, d, d);
        SelectClipRgn(c.dc, region);
        DeleteObject(region);
        let mut info = BITMAPINFO::default();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: W as i32,
            biHeight: -(H as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        };
        SetStretchBltMode(c.dc, COLORONCOLOR);
        let cyber=self.cyber_home_enabled();
        let frame=self.backdrop.frame.as_ref();
        let plain=self.prefs.wallpaper==start::PLAIN && frame.is_none();
        let light=plain && self.prefs.light;
        let (sw,sh,data)=if let Some(f)=frame{
            (f.width,f.dib_height,f.pixels.as_slice())
        }else{(W as i32,-(H as i32),self.scene.as_slice())};
        if plain{let R(l,t,w,h)=self.geometry().page;c.fill(R(l,t,w,h),0,c.base);}
        else if dirty.right>x && dirty.bottom>y && data.len()==(sw*sh.abs()) as usize{
            let (sx,sy,cw,ch)=skin::crop(sw,sh.abs(),width,height,self.depth(),self.backdrop.offset,cyber);
            info.bmiHeader.biWidth=sw;
            info.bmiHeader.biHeight=sh;
            StretchDIBits(c.dc,x,y,width,height,sx,sy,cw,ch,data.as_ptr().cast(),&info,DIB_RGB_COLORS,SRCCOPY);
            if frame.is_some() && self.prefs.video_dim>0{
                c.tint(RECT{left:x,top:y,right:x+width,bottom:y+height},0x070e1c,(u16::from(self.prefs.video_dim)*255/100) as u8);
            }
        }
        if cyber {
            self.cyber_home(c);
            SelectClipRgn(c.dc,null_mut());
            return;
        }
        let R(left, top, pw, ph) = self.geometry().page;
        let mid = left + pw / 2;
        let mut now = SYSTEMTIME::default();
        GetLocalTime(&mut now);
        let weekdays = [
            "Воскресенье",
            "Понедельник",
            "Вторник",
            "Среда",
            "Четверг",
            "Пятница",
            "Суббота",
        ];
        let months = [
            "января",
            "февраля",
            "марта",
            "апреля",
            "мая",
            "июня",
            "июля",
            "августа",
            "сентября",
            "октября",
            "ноября",
            "декабря",
        ];
        let date = format!(
            "{}, {} {}",
            weekdays[now.wDayOfWeek as usize],
            now.wDay,
            months[now.wMonth as usize - 1]
        );
        let cap=self.tile_capacity();
        let pages=self.prefs.tiles.len().div_ceil(cap).max(1);
        let offset=(self.tile_page%pages)*cap;
        let count=(self.prefs.tiles.len()-offset).min(cap);
        let cols=((pw-32)/86).clamp(2,6);
        let R(_,cy,span,_)=self.search_box();
        let room=self.prefs.room();
        {
        let mid=mid-(self.backdrop.offset.0*0.38).round() as i32;
        let cy=cy-(self.backdrop.offset.1*0.38).round() as i32;
        if room {c.room_clock(mid,cy,&now,&date);}else{
        c.text(
            R(mid - 200, cy - 165, 400, 108),
            &format!("{:02}:{:02}", now.wHour, now.wMinute),
            self.prefs.skin().map_or(88,|s|i32::from(s.clock_size)),
            if light{c.base}else{0x0b1224},
            500,
            true,
        );
        c.text(
            R(mid - 200, cy - 167, 400, 108),
            &format!("{:02}:{:02}", now.wHour, now.wMinute),
            self.prefs.skin().map_or(88,|s|i32::from(s.clock_size)),
            if light{c.ink}else{0xffffff},
            500,
            true,
        );
        c.text(
            R(mid - 190, cy - 64, 380, 32),
            &date,
            17,
            if light{c.base}else{0x0b1224},
            500,
            true,
        );
        c.text(
            R(mid - 190, cy - 65, 380, 32),
            &date,
            17,
            if light{c.dim}else{0xe5eafe},
            500,
            true,
        );
        }
        }
        let themed_field=plain || frame.is_some() || self.prefs.skin().is_some() || self.prefs.wallpaper==themes::IMPORTED;
        let search = R(mid - span / 2, cy, span, 58);
        c.hit(search, A::HomeSearch);
        if room {c.room_search(search,self.home_input);}
        else if self.prefs.glass_skin() && !self.home_input {
            c.lens(search,design::colors(&self.prefs).field,if c.hover==A::HomeSearch{229}else{200},20);
        }else{
        c.fill(R(search.0 - 2, cy - 2, span + 4, 62), 26, 0x162038);
        c.fill(
            search,
            24,
            if self.home_input || themed_field {design::colors(&self.prefs).field} else if c.hover == A::HomeSearch {
                mix(0xf1f3fc, 0xffffff, c.hover_t)
            } else {
                0xf1f3fc
            },
        );
        }
        c.icon(R(search.0 + 10, cy, 46, 58), "\u{e721}", 19, if self.home_input || themed_field{c.dim}else{0x485572});
        c.text(
            R(search.0 + 59, cy - 1, span - 148, 58),
            if self.home_input {""} else {"Поиск или адрес сайта"},
            16,
            if themed_field{c.dim}else{0x525b76},
            400,
            false,
        );
        c.fill(R(mid + span / 2 - 78, cy + 15, 60, 28), 8, if room{0xffdbef}else{0xe0e5f1});
        c.text(
            R(mid + span / 2 - 78, cy + 15, 60, 28),
            "Ctrl + L",
            12,
            0x525d79,
            600,
            true,
        );
        if self.prefs.shortcuts {
            let step=(span/cols).min(100);
            for k in 0..=count{
                let col=k as i32%cols;
                let row=k as i32/cols;
                let row_len=(count as i32+1-row*cols).min(cols);
                let xx=mid+(2*col-row_len+1)*step/2;
                let index=offset+k;
                let tile=if k<count{self.prefs.tiles.get(index)}else{None};
                let a=A::Link(if tile.is_some(){index}else{usize::MAX});
                let hover=c.hover==a;
                let yy=cy+82+row*94-if hover{3}else{0};
                c.hit(R(xx-step/2,cy+73+row*94,step,89),a);
                let (label,letter,color)=if let Some(t)=tile{
                   let mut mark=t.title.chars().next().unwrap_or('?').to_uppercase().to_string();
                   let mut color=0x395686;
                   if let Some(j)=LINKS.iter().position(|(_,url,_)|*url==t.url){
                     mark=["G","▶","GH","P","W"][j].into();color=LINKS[j].2;
                   }
                   (t.title.as_str(),mark,color)
                }else{("Добавить","＋".into(),0x384969)};
                let source=self.tile_drag.is_some_and(|(from,_,_)|from==index);
                if source || (tile.is_some() && self.tile_drag.is_some() && hover) {
                    c.fill(R(xx-28,yy-4,56,56),19,if source{0x788db5}else{c.accent});
                }
                let favicon=tile.filter(|_|self.prefs.icons).and_then(|t|self.tile_icons.get(t));
                let dark=favicon.is_some_and(|icon|icon.1);
                let tile_bg=match (dark,hover){(true,true)=>0x35445f,(true,false)=>0x212d43,(false,true)=>0xffffff,_=>0xe8ebf7};
                if room {c.room_tile(xx,yy,col,dark,hover);}
                else if self.prefs.glass_skin() {
                    c.lens(R(xx-26,yy-2,52,52),if favicon.is_some(){tile_bg}else{c.base},if hover{248}else{183},12);
                }
                else {c.card(R(xx-24,yy,48,48),16,tile_bg,if hover{c.accent}else if dark{0x65708a}else{0xc7cde1});}
                if let Some(icon)=favicon{
                    DrawIconEx(c.dc,c.p(xx-13),c.p(yy+11),icon.0,c.p(26),c.p(26),0,null_mut(),DI_NORMAL);
                }else{
                    c.text(R(xx-24,yy-1,48,48),&letter,if letter.len()==2{17}else{22},if self.prefs.glass_skin(){c.ink}else{color},700,true);
                }
                if room {
                    let rect=R(xx-step/2+5,yy+55,step-10,22);
                    c.card(rect,6,if hover{0xffcce9}else{0xfff8ff},0x62438f);
                    c.text(rect,label,12,0x482666,600,true);
                    continue;
                }
                if !light{c.text(R(xx-step/2+2,yy+54,step-4,22),label,13,0x141928,700,true);}
                c.text(R(xx-step/2+2,yy+53,step-4,22),label,13,if light{c.ink}else{0xffffff},600,true);
            }
        }
        if self.prefs.resource_widget && (cy-top>205 || pw>850) {
            let r=R(left+14,top+13,236,32);
            c.hit(r,A::Page(6));
            c.card(r,14,if c.hover==A::Page(6){0x334266}else{0x172339},0x425070);
            c.fill(R(r.0+12,r.1+13,6,6),3,0x75e3bc);
            c.text(R(r.0+24,r.1,204,32),&self.monitor.rows[0],12,0xe7efff,600,true);
        }
        let foot=top+ph-40;
        if pw>420 && ph>445 && (pages==1 || !self.prefs.shortcuts){
            c.text(R(left+16,foot,224,28),if self.prefs.glass_skin(){"✦   A V E L L O    /    V I S I O N"}else{"✦   A V E L L O"},11,if light{c.dim}else{0xe5eafe},600,false);
        }
        if pages>1 && self.prefs.shortcuts{
            let rect=R(left+12,foot,100,28);
            c.hit(rect,A::NextLinks); c.fill(rect,12,0x25304d);
            c.text(rect,&format!("{} / {}   →",offset/cap+1,pages),13,0xffffff,600,true);
        }
        let wp_rect=R(left+pw-164,foot,150,28);
        c.hit(wp_rect,A::Option(12));
        c.fill(wp_rect,12,if c.hover==A::Option(12){0x374764}else{0x212c45});
        c.text(wp_rect,&format!("{}    ▾",if !self.prefs.video_path.is_empty(){"Видео"}else if self.prefs.wallpaper==themes::IMPORTED{"Оформление"}else{start::name(self.prefs.wallpaper)}),13,0xe5eafe,500,true);
        SelectClipRgn(c.dc, null_mut());
    }
}

impl Browser {
    pub unsafe fn draw_tips(&self, out: HDC) {
        use suggest::Source;
        let p = &self.popup;
        let w = p.width;
        let h = 12 + p.list.len() as i32 * 46;
        if w < 245 || p.list.is_empty() {
            return;
        }
        let dc = CreateCompatibleDC(out);
        let bmp = CreateCompatibleBitmap(out, self.px(w), self.px(h));
        let old = SelectObject(dc, bmp);
        SelectObject(dc, GetStockObject(NULL_PEN));
        SetBkMode(dc, TRANSPARENT as i32);
        let design::Colors {
            ink,
            dim,
            surface,
            accent,
            field,
            base,
        } = self.active_colors();
        let c = Canvas {
            dc,
            k: self.scale,
            cyber:design::cyber(&self.prefs),
            ink,
            dim,
            surf: surface,
            accent,
            hover: A::None,
            hover_t: 1.,
            base,
            hits: vec![],
        };
        c.card(R(0, 0, w, h), 12, field, mix(dim, accent, 0.35));
        for (i, row) in p.list.iter().enumerate() {
            let y = 6 + i as i32 * 46;
            if p.selected == Some(i) {
                c.fill(R(5, y, w - 10, 44), 9, mix(field, accent, 0.2));
                c.fill(R(8, y + 10, 3, 24), 1, accent);
            } else if p.hover == Some(i) {
                c.fill(R(5, y, w - 10, 44), 9, surface);
            }
            let (icon, label) = match row.source {
                Source::Tab(_) => ("\u{e8a7}", "Открытая вкладка"),
                Source::History => ("\u{e81c}", "История"),
                Source::Bookmark => ("\u{e735}", "Закладка"),
                Source::Google => ("\u{e721}", "Google"),
            };
            let fav = self
                .tabs
                .iter()
                .find(|t| t.url == row.value)
                .and_then(|t| t.icon.as_ref());
            if let Some(f) = fav {
                DrawIconEx(
                    dc,
                    c.p(17),
                    c.p(y + 13),
                    f.0,
                    c.p(18),
                    c.p(18),
                    0,
                    null_mut(),
                    DI_NORMAL,
                );
            } else {
                c.icon(R(9, y, 34, 44), icon, 16, accent);
            }
            let title = if row.title.is_empty() {
                &row.value
            } else {
                &row.title
            };
            c.text(R(50, y + 2, w - 98, 21), title, 14, ink, 600, false);
            let info = if row.source == Source::Google {
                label.to_string()
            } else {
                format!("{label}   ·   {}", row.value)
            };
            c.text(R(50, y + 22, w - 98, 18), &info, 12, dim, 400, false);
            if row.source == Source::History {
                c.icon(R(w - 42, y, 35, 44), "\u{e711}", 12, dim);
            }
        }
        BitBlt(out, 0, 0, self.px(w), self.px(h), dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bmp);
        DeleteDC(dc);
    }
}

impl Browser {
    pub unsafe fn draw_preview(&self, dc: HDC) {
        let Some(t) = self.tabs.iter().find(|t| Some(t.id) == self.preview.shown) else {
            return;
        };
        let design::Colors {
            ink,
            dim,
            accent,
            field,
            base,
            surface,
        } = self.active_colors();
        let c = Canvas {
            dc,
            k: self.scale,
            cyber:design::cyber(&self.prefs),
            ink,
            dim,
            accent,
            surf: surface,
            hover: A::None,
            hover_t: 1.,
            base,
            hits: vec![],
        };
        SetBkMode(dc, TRANSPARENT as i32);
        SelectObject(dc, GetStockObject(NULL_PEN));
        c.card(R(0, 0, 284, 178), 12, field, mix(dim, accent, 0.35));
        c.fill(R(10, 10, 264, 112), 9, base);
        if let Some((_, _, icon)) = self
            .preview
            .images
            .iter()
            .find(|(id, url, _)| *id == t.id && *url == t.url)
        {
            DrawIconEx(
                dc,
                c.p(142 - icon.1 / 2),
                c.p(66 - icon.2 / 2),
                (icon.0).0,
                c.p(icon.1),
                c.p(icon.2),
                0,
                null_mut(),
                DI_NORMAL,
            );
        } else {
            c.text(R(12, 22, 260, 52), "✦", 32, accent, 500, true);
            c.text(R(14, 73, 256, 30), t.state(false), 14, dim, 500, true);
        }
        c.text(R(14, 126, 256, 22), &t.title, 14, ink, 600, false);
        c.text(
            R(14, 148, 256, 20),
            &policy::host(&t.url).unwrap_or_default(),
            12,
            dim,
            400,
            false,
        );
    }
}
