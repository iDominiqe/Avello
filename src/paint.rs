use super::*;
use design::{ease_out_back, progress_ms};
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
    cached_family(sz, weight, if icon { "Segoe MDL2 Assets" } else { design::family() })
}
pub unsafe fn cached_family(sz:i32,weight:i32,family:&'static str)->HFONT {
    FONT_CACHE.with(|cache| {
        let mut map = cache.borrow_mut();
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
    // A top-down BGRA surface for the layered popup. The pixels stay valid
    // until the buffer is resized or released.
    pub unsafe fn menu_surface(w:i32, h:i32)->Option<(Self,HDC,*mut u32)>{
        if w<1 || h<1 || w.saturating_mul(h)>16_777_216 {return None;}
        let mut layer=Self{dc:CreateCompatibleDC(null_mut()), w,h,..Default::default()};
        if layer.dc.is_null(){return None;}
        let info=BITMAPINFO{bmiHeader:BITMAPINFOHEADER{
            biSize:std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth:w,biHeight:-h,biPlanes:1,biBitCount:32,biCompression:BI_RGB,
            ..Default::default()
        },..Default::default()};
        let mut bits=null_mut();
        layer.bmp=CreateDIBSection(layer.dc,&info,DIB_RGB_COLORS,&mut bits,null_mut(),0);
        if layer.bmp.is_null() || bits.is_null(){return None;}
        layer.old=SelectObject(layer.dc,layer.bmp);
        if layer.old.is_null(){return None;}
        let dc=layer.dc;
        Some((layer,dc,bits.cast()))
    }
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
mod effects;
mod media_ui;
mod skin;
mod studio;
mod header;
pub fn release_studio_layers() {
    studio::clear();
    skin::clear();
    effects::clear();
    download_ui::clear_cache();
    media_ui::clear_cache();
    TIPS_BUF.with(|cell| *cell.borrow_mut() = BackBuffer::default());
}
pub fn shutdown_layers() {
    release_studio_layers();
    studio::shutdown();
}
thread_local! {
    static TIPS_BUF: RefCell<BackBuffer> = RefCell::new(BackBuffer::default());
}
mod appearance_ui;
pub use appearance_ui::HomePreview;
mod utility;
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
    fn touches(&self, r: R, dirty: RECT) -> bool {
        let rr = self.rect(r);
        rr.right > dirty.left && rr.left < dirty.right && rr.bottom > dirty.top && rr.top < dirty.bottom
    }
    fn fill(&self, r: R, rad: i32, col: u32) {
        unsafe {
            let b = GetStockObject(DC_BRUSH);
            SetDCBrushColor(self.dc, rgb(col));
            let rr = self.rect(r);
            let d = self.p(self.surface_radius(r,rad) * 2);
            let chamfer = self.cyber || design::shape() == themes::Shape::Chamfer;
            if chamfer && rad >= 3 && r.2 >= 20 && r.3 >= 16 && r.2 >= r.3 {
                let cut = self
                    .p(rad.clamp(4, 10))
                    .min((rr.bottom - rr.top) / 3)
                    .max(2);
                let (x,y,u,v)=(rr.left,rr.top,rr.right,rr.bottom);
                let pts=[(x+cut,y),(u,y),(u,v-cut),(u-cut,v),(x,v),(x,y+cut)].map(|(x,y)|POINT{x,y});
                let old=SelectObject(self.dc,b);
                let pen=SelectObject(self.dc,GetStockObject(NULL_PEN));
                Polygon(self.dc,pts.as_ptr(),6);
                SelectObject(self.dc,pen);
                SelectObject(self.dc,old);
            } else if rad == 0 {
                FillRect(self.dc, &rr, b);
            } else if r.2 >= 4 && r.3 >= 4 && self.solid_panel(rr, col, (d / 2).max(1), None) {
                return;
            } else {
                let old_pen = SelectObject(self.dc, GetStockObject(NULL_PEN));
                let old = SelectObject(self.dc, b);
                RoundRect(self.dc, rr.left, rr.top, rr.right + 1, rr.bottom + 1, d, d);
                SelectObject(self.dc, old);
                SelectObject(self.dc, old_pen);
            }
        }
    }
    fn card(&self, r: R, rad: i32, fill: u32, border: u32) {
        let chamfer = self.cyber || design::shape() == themes::Shape::Chamfer;
        if !chamfer && rad >= 2 && r.2 >= 4 && r.3 >= 4 {
            let radius = self.p(self.surface_radius(r, rad));
            if unsafe { self.solid_panel(self.rect(r), fill, radius, Some(border)) } {
                return;
            }
        }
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
            let translated = if weight == 0 {
                std::borrow::Cow::Borrowed(s)
            } else {
                i18n::tr(s)
            };
            DrawTextW(
                self.dc,
                wide(&translated).as_ptr(),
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
        let w=(content.0-x-21).max(120);
        let mut y=content.1;
        let look=self.prefs.appearance;
        let step=pages::nav_step(content.3).min(if look.compact_nav {31} else {[46,44,38][look.density]});
        c.settings_frame(page,content);
        c.text(R(x+10,y,w-10,32),"Мой Avello",20,c.ink,600,false);
        y+=40;
        let mut item=|label:&str,icon:&str,action:A,active:bool,section:bool|{
            if section {
                c.fill(R(x+8,y+3,w-16,1),0,mix(c.base,c.dim,0.22));
                y+=pages::NAV_GAP;
            }
            let rect=R(x,y,w,step-2);
            c.hit(rect,action);
            if active || c.hover==action {
                let nav=mix(c.base,c.surf,0.36);
                if active {
                    c.card(rect,9,mix(mix(nav,c.surf,0.56),c.accent,0.09),mix(nav,c.accent,0.38));
                    c.fill(R(x+2,y+6,3,(step-14).max(8)),2,c.accent);
                } else {
                    c.card(rect,9,mix(nav,c.surf,0.72*c.hover_t),mix(nav,c.dim,0.20*c.hover_t));
                }
            }
            let downloads=action==A::Page(pages::DOWNLOADS);
            let size=if w<195 || step<27 {12}else{14};
            let icon_col = if active { c.accent } else { c.dim };
            let text_col = if active { c.ink } else { mix(c.dim, c.ink, 0.72) };
            c.icon(R(x+9,y,26,step-2),icon,if look.compact_nav {11}else{size},icon_col);
            c.text(R(x+39,y,w-41-if downloads{56}else{0},step-2),label,size,text_col,if active{600}else{400},false);
            if downloads {
                c.text(R(x+w-58,y,48,step-2),"Ctrl+J",12,if active{c.ink}else{c.dim},400,true);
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
        let home = self.internal_page == 0 && self.current().web.is_none() && !self.launching;
        if !self.appearance_open() {
            self.home_preview.take();
        }
        if home || self.appearance_open() {
            if self.prefs.icons && self.prefs.shortcuts {
                self.tile_icons.load(&self.prefs.tiles);
            }
            if self.scene.is_empty() && self.prefs.wallpaper == themes::IMPORTED {
                let preloaded = self
                    .wallpaper_job
                    .take()
                    .and_then(|job| job.join().ok().flatten())
                    .filter(|(id, _)| id == &self.prefs.theme_id)
                    .map(|(_, pixels)| pixels);
                if let Some(pixels) = preloaded.or_else(|| themes::image(&self.prefs.theme_id)) {
                    self.scene = start::effects(pixels, &self.prefs);
                } else {
                    // Retry on re-entry. A transient read failure must never change the saved theme.
                    self.scene.push(0);
                    self.notify("Фон темы недоступен");
                }
            }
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
        let edge = if glass {
            mix(base, accent, 0.22)
        } else {
            mix(base, dim, 0.22)
        };
        self.motion.update_strip(self.h, self.prefs.motion, w, &self.tabs, self.active);
        if !fresh
            && self.motion.loading.is_some()
            && !self.motion.has_interactive()
            && dirty.top >= self.px(38)
            && dirty.bottom <= self.px(76)
        {
            c.fill(R(0, 38, w + 2, 38), 0, base);
            if self.prefs.glass_skin(){c.glass_strip(w,h,self.internal_page!=0);}
            self.address_strip(&mut c,field);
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
        // Each frame owns its tab hit targets. Retain the rest of the page on partial paints.
        let strip_only = !fresh && self.message.is_empty()
            && dirty.bottom <= (38. * self.scale).ceil() as i32;
        let header_only = !fresh && self.message.is_empty() && dirty.bottom <= self.px(76);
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
        if self.prefs.glass_skin(){c.glass_strip(w,h,self.internal_page!=0);}
        let geo = self.geometry();
        self.tab_strip(&mut c,field);
        if !strip_only {
            self.address_strip(&mut c,field);
        }
        if strip_only || header_only {
            let bottom = self.px(if strip_only {38} else {76});
            let old = self.regions.iter().take_while(|(r,_)|r.1<bottom).count();
            self.regions.splice(..old, c.hits);
            RestoreDC(dc,clip);
            BitBlt(out,dirty.left,dirty.top,dirty.right-dirty.left,dirty.bottom-dirty.top,
                dc,dirty.left,dirty.top,SRCCOPY);
            return;
        }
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
            let (title,glyph) = match self.internal_page {
                5 if self.settings_query.trim().is_empty() => {
                    let (name,icon,_) = pages::GROUPS[self.settings_group];
                    (name,icon)
                }
                5 => ("Результаты поиска","\u{e721}"),
                pages::DOWNLOADS => ("Диспетчер загрузок","\u{e896}"),
                n => { let (_,title,icon)=pages::PAGES[n as usize]; (title,icon) }
            };
            let title_space = match self.internal_page {1 | 3 => 88, pages::DOWNLOADS=>239, _=>52};
            let title_size = if self.internal_page==pages::DOWNLOADS && dw<600 {17} else {22};
            c.icon(R(65,101,30,40),glyph,19,accent);
            c.text(R(104,101,dw-title_space-44,40),title,title_size,ink,600,false);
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
            let style_page = self.appearance_open();
            let settings = if self.internal_page == 5 && !style_page {
                self.settings_rows()
            } else {
                Arc::default()
            };
            let shield = if self.internal_page == 7 {
                self.shield_rows()
            } else {
                vec![]
            };
            if matches!(self.internal_page,1|2|3|5|8) {
                if self.prefs.appearance.strong_focus && GetFocus() == self.passwords.search_edit {
                    c.fill(R(62,148,232+extra,34),12,accent);
                }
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
            let tab_rows = if tabs {
                self.tab_rows()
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
            } else if style_page {
                self.appearance_rows()
            } else if self.internal_page == 5 {
                settings.len()
            } else if matches!(self.internal_page, 1 | 2) {
                link_rows.len()
            } else if tabs {
                tab_rows.len()
            } else {
                self.items().len()
            };
            if len==0 && self.internal_page==pages::DOWNLOADS {
                self.draw_download_empty(&c,228+extra);
            }else if len == 0 {
                let query=self.internal_page==5 || matches!(self.internal_page,1|2|3) && !self.link_search.query(self.internal_page).trim().is_empty();
                c.empty_list(self.internal_page, self.list_top(),228+extra,query);
            }
            let y_base = self.list_top();
            let stride=self.row_height();
            let rows = self.visible_rows();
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
            if style_page {
                self.draw_appearance(&mut c, y_base - self.offset as i32 * stride - shift, dw);
            }
            let end = if style_page { self.offset } else { len.min(self.offset + rows + 2) };
            for i in self.offset..end {
                let y = y_base + (i - self.offset) as i32 * stride - shift;
                let inset=if matches!(self.internal_page,4|5){0}else{(stride-44)/2};
                if self.prefs.appearance.dividers && i+1<len {
                    c.fill(R(74,y+stride-3,208+extra,1),0,mix(base,dim,0.22));
                }
                let y = y+inset;
                let row = R(64, y, 228 + extra, 39);
                if self.internal_page == 12 {
                    let (label, value) = match i {
                        0 => ("Avello Native", updater::CURRENT_VERSION),
                        1 => ("Внутренние страницы", "Без WebView2"),
                        _ => ("Настройки", "Ctrl+,"),
                    };
                    c.list_card(row,false,false);
                    c.text(R(74, y, 98 + extra, 39), label, 13, ink, 500, false);
                    c.text(R(173 + extra, y, 109, 39), value, 12, accent, 500, true);
                    continue;
                }
                if self.internal_page == 11 {
                    match &upd_rows[i] {
                        updater::UpdateRow::CurrentVersion => {
                            c.list_card(row,false,true);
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
                                c.list_card(row,self.hover==a,false);
                            } else {
                                c.list_card(row,false,false);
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
                                    format!("{} v{}", i18n::tr("Установить Avello"), info.version)
                                }
                                updater::Status::Ready { .. } => "Перезапустить и обновить".into(),
                                _ => String::new(),
                            };
                            c.text(row, &label, 13, base, 600, true);
                        }
                        updater::UpdateRow::Progress(pct, detail) => {
                            c.card(row, 10, surf, edge);
                            c.text(
                                R(74, y + 4, 152 + extra, 20),
                                detail,
                                12,
                                ink,
                                500,
                                false,
                            );
                            c.text(
                                R(226 + extra, y + 4, 52, 20),
                                &format!("{pct}%"),
                                12,
                                accent,
                                700,
                                true,
                            );
                            let bar_w = 204 + extra;
                            let fill_w = ((bar_w * (*pct as i32)) / 100).max(8);
                            c.fill(R(74, y + 27, bar_w, 6), 3, mix(base, surf, 0.55));
                            c.fill(R(74, y + 27, fill_w, 6), 3, accent);
                        }
                        updater::UpdateRow::ShowOverlay => {
                            let a = A::Update(9);
                            c.hit(row, a);
                            c.list_card(row, self.hover == a, true);
                            c.icon(R(70, y + 4, 28, 31), "\u{e8a7}", 14, accent);
                            c.text(
                                R(100, y, 184 + extra, 39),
                                "Показать окно обновления",
                                13,
                                ink,
                                600,
                                false,
                            );
                        }
                        updater::UpdateRow::OpenRelease => {
                            let a = A::Update(3);
                            c.hit(row, a);
                            c.list_card(row,self.hover==a,false);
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
                            c.list_card(row,self.hover==a,false);
                            c.icon(R(70, y, 28, 39), "\u{e7a7}", 14, accent);
                            c.text(R(104,y,180+extra,21), &format!("Вернуться к версии {version}"), 13, ink, 500, false);
                            c.text(R(104,y+19,180+extra,18), "С перезапуском браузера. Профиль сохранится", 11, dim, 400, false);
                        }
                        updater::UpdateRow::ToggleAuto => {
                            let a = A::Update(4);
                            let on = self.prefs.auto_update;
                            c.hit(row, a);
                            c.list_card(row,self.hover==a,false);
                            c.text(
                                R(74, y, 159 + extra, 39),
                                "Проверять автоматически",
                                13,
                                ink,
                                500,
                                false,
                            );
                            c.toggle(238+extra,y+20,on,if self.hover==a {surf}else{field});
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
                            c.list_card(row,self.hover==a,true);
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
                        profiles::ProfileRow::Incognito => {
                            let a = A::Incognito;
                            c.hit(row, a);
                            c.list_card(row, self.hover == a, self.profiles.incognito);
                            c.icon(R(70, y + 4, 28, 31), "\u{e72e}", 14, accent);
                            c.text(
                                R(100, y, 128 + extra, 39),
                                "Окно инкогнито",
                                13,
                                ink,
                                600,
                                false,
                            );
                            c.text(R(210 + extra, y, 76, 39), "Ctrl+Shift+N", 11, dim, 500, true);
                        }
                        profiles::ProfileRow::Guest => {
                            let a = A::Profile(1);
                            c.hit(row, a);
                            c.list_card(row,self.hover==a,false);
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
                            c.list_card(row,matches!(self.hover, A::ProfileItem(hi, _) if hi==*idx),is_current);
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
                            c.list_card(row,self.hover==a,true);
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
                            c.list_card(row,self.hover==a,false);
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
                            c.list_card(row,self.hover==a,false);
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
                            c.list_card(row,self.hover==a,false);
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
                            c.list_card(row,matches!(self.hover, A::ExtensionItem(hi, _) if hi == *idx),false);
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
                            c.toggle(sw_r.0+3,y+20,item.enabled,if self.hover==toggle_act {surf}else{field});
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
                            c.list_card(row,self.hover==a,true);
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
                            c.list_card(row,self.hover==a,false);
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
                            c.list_card(row,matches!(self.hover, A::PasswordEntry(hid, _) if hid == *id),false);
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
                            c.list_card(row,self.hover==a,false);
                            c.text(R(74, y, 159 + extra, 39), label, 13, ink, 500, false);
                            c.toggle(238+extra,y+20,on,if self.hover==a {surf}else{field});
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
                                c.list_card(row,self.hover==a,false);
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
                            c.list_card(row,false,true);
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
                            c.list_card(row,self.hover==a,false);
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
                        Row::SitePerm(idx, origin, kind, allow) => {
                            let a = A::Shield(shield::Action::PermToggle(*idx));
                            c.hit(row, a);
                            c.list_card(row, self.hover == a, false);
                            c.icon(R(70, y, 28, 39), "\u{e72e}", 14, if *allow { accent } else { dim });
                            let control_w = 104;
                            let text_w = width - 56 - control_w;
                            c.text(R(104, y, text_w, 21), origin, 13, ink, 500, false);
                            c.text(R(104, y + 19, text_w, 18), kind, 11, dim, 400, false);
                            let pill = R(row.0 + width - control_w - 8, y + 6, control_w, 27);
                            let status = if *allow { "Разрешено" } else { "Запрещено" };
                            let col = if *allow { accent } else { dim };
                            c.fill(pill, 8, mix(field, col, 0.12));
                            c.text(pill, status, 12, col, 600, true);
                        }
                        Row::Entry(time, host, details) => {
                            c.list_card(row,false,false);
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
                        c.list_card(row,false,i==0);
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
                        c.list_card(row,self.hover==a,true);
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
                        c.list_card(row,self.hover==action,j==self.active);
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
                    c.setting_row(R(64,y,228+extra,stride-5),*key,name,value);
                    continue;
                }
                if self.internal_page == 4 {
                    self.draw_download_card(&mut c,&self.downloads[dl_rows[i]],y,228+extra);
                    continue;
                }
                if matches!(self.internal_page, 1 | 2) {
                    let index = link_rows[i];
                    let (title, url) = &self.items()[index];
                    let action = A::Item(index);
                    c.hit(row, action);
                    c.list_card(row,self.hover==action,false);
                    c.icon(R(70, y, 28, 39), if self.internal_page == 1 {"\u{e734}"} else {"\u{e81c}"}, 14, accent);
                    let text_width = (if self.internal_page == 1 { 118 } else { 148 }) + extra;
                    c.text(R(104, y + 1, text_width, 20), if title.is_empty() {url} else {title}, 13, ink, 600, false);
                    c.text(R(104, y + 20, text_width, 18), url, 12, dim, 400, false);
                    if self.internal_page == 1 {
                        c.btn(R(226 + extra, y + 5, 28, 28), "\u{e70f}", A::LinkEdit(index), false);
                    }
                    c.btn(R(256 + extra, y + 4, 30, 30), "\u{e711}", A::LinkRemove(self.internal_page, index), false);
                    continue;
                }
                let (title, action, tab_index) = if tabs {
                    let index = tab_rows[i];
                    (&self.tabs[index].title, A::Select(index), index)
                } else {
                    (&self.items()[i].0, A::Item(i), i)
                };

                let r = R(64, y, 228 + extra, 39);
                c.hit(r, action);
                c.list_card(r,self.hover==action,tabs && tab_index==self.active);
                if tabs {
                    let tab = &self.tabs[tab_index];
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
                        if tab_index == self.active { accent } else { ink },
                        500,
                        false,
                    );
                    if has_audio {
                        let audio = R(226 + extra, y + 5, 28, 28);
                        c.hit(audio, A::Mute(tab_index));
                        if c.hover == A::Mute(tab_index) {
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
                            A::Close(tab_index),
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
            let (mode, ver) = match &self.updater.status {
                updater::Status::Available(info) => (0u8, info.version.as_str()),
                updater::Status::Downloading(info) => (1u8, info.version.as_str()),
                updater::Status::Ready { info, .. } => (2u8, info.version.as_str()),
                _ => (9u8, ""),
            };
            if !ver.is_empty() && mode < 3 {
                let R(bx, by_page, bw, _) = geo.page;
                let by = by_page - 44 - if self.has_find_bar() { 38 } else { 0 };
                c.card(R(bx, by, bw, 38), 12, field, if glass { edge } else { mix(field, accent, 0.3) });
                c.icon(R(bx + 8, by + 2, 32, 34), "\u{e895}", 16, accent);
                let (pct, _) = if mode == 1 {
                    self.update_progress_pct()
                } else {
                    (0, String::new())
                };
                let prompt = match mode {
                    0 => format!("{} v{ver}", i18n::tr("Доступно обновление Avello")),
                    1 => format!("{} v{ver} · {pct}%", i18n::tr("Установка обновления Avello")),
                    _ => format!("{} v{ver}", i18n::tr("Обновление готово к перезапуску ·")),
                };
                c.text(
                    R(bx + 44, by, (bw - 270).max(80), 38),
                    &prompt,
                    13,
                    ink,
                    500,
                    false,
                );
                let (act_op, act_label) = match mode {
                    0 => (1, "Установить"),
                    1 => (9, "Открыть"),
                    _ => (2, "Перезапустить"),
                };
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
                c.text(act_r, act_label, 12, base, 600, true);
                let skip_op = if mode == 1 { 8 } else { 5 };
                let skip_label = if mode == 1 { "Отмена" } else { "Позже" };
                let skip_r = R(bx + bw - 96, by + 5, 88, 28);
                c.hit(skip_r, A::Update(skip_op));
                c.fill(
                    skip_r,
                    9,
                    if self.hover == A::Update(skip_op) {
                        surf
                    } else {
                        mix(field, base, 0.25)
                    },
                );
                c.text(skip_r, skip_label, 12, ink, 500, true);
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
        if home {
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
            let undo = self.link_undo.as_ref().is_some_and(|undo| undo.expires > Instant::now());
            c.hit(tr, if undo { A::UndoLink } else { A::None });
            if undo {
                let button = R(tr.0 + tr.2 - 101, tr.1 + 3, 96, 24);
                c.fill(button, 7, mix(field, accent, if self.hover == A::UndoLink {0.25} else {0.12}));
                c.text(button, "Отменить", 13, accent, 600, true);
            }
            c.fill(R(tr.0 + 11, tr.1 + 11, 7, 7), 3, accent);
            c.text(
                R(tr.0 + 24, tr.1, if undo { 196 } else { 294 }, 30),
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
        let area = c.rect(self.geometry().page);
        let (x, y) = (area.left, area.top);
        let (width, height) = (area.right - x, area.bottom - y);
        let d = c.p(if c.cyber { 2 } else { 28 });
        let region = CreateRoundRectRgn(x, y, x + width + 1, y + height + 1, d, d);
        let clip = SaveDC(c.dc);
        ExtSelectClipRgn(c.dc, region, RGN_AND);
        DeleteObject(region);
        let cyber=self.cyber_home_enabled();
        let plain=self.prefs.wallpaper!=themes::IMPORTED || self.scene.len()!=W*H;
        let light = self.prefs.light;
        let field = design::colors(&self.prefs).field;
        let glass = self.prefs.glass_skin();
        let opacity = self.prefs.skin().and_then(|s|s.glass_opacity)
            .map_or(208, |v| (u16::from(v)*255/100) as u8);
        let edge = mix(field, c.accent, 0.32);
        let backdrop = design::backdrop();
        let cursor = self.home_cursor_norm();
        let parallax = if self.prefs.motion && !plain {
            (
                (-cursor.0 * 10.).round() as i32,
                (-cursor.1 * 8.).round() as i32,
            )
        } else {
            (0, 0)
        };
        if plain {
            if backdrop == themes::Backdrop::Solid {
                c.fill(self.geometry().page,0,if light && self.prefs.skin().is_none(){0xffffff}else{c.base});
            } else {
                c.studio_backdrop(x, y, width, height, dirty, field, backdrop, design::glow());
            }
        } else {
            c.wallpaper(x, y, width, height, dirty, &self.scene, cyber, parallax);
        }
        if self.prefs.motion {
            effects::draw_home_effects(
                c.dc,
                area,
                design::effect(),
                c.accent,
                self.motion.ambient_secs(),
                cursor,
                self.scale,
            );
        }
        let plain = plain && backdrop == themes::Backdrop::Solid;
        if cyber {
            self.cyber_home(c);
            RestoreDC(c.dc,clip);
            return;
        }
        let R(left, top, pw, ph) = self.geometry().page;
        let mid = left + pw / 2;
        let mut now = SYSTEMTIME::default();
        GetLocalTime(&mut now);
        let date = i18n::format_date(
            now.wDayOfWeek as usize,
            now.wDay,
            now.wMonth as usize,
            false,
        );
        let cap=self.tile_capacity();
        let pages=self.prefs.tiles.len().div_ceil(cap).max(1);
        let offset=(self.tile_page%pages)*cap;
        let count=(self.prefs.tiles.len()-offset).min(cap);
        let cols=((pw-32)/86).clamp(2,6);
        let R(_,cy,span,_)=self.search_box();
        if self.profiles.incognito && cy - top >= 198 {
            let bw = span.min(430).max(260);
            let pill = R(mid - bw / 2, (cy - 204).max(top + 10), bw, 26);
            if c.touches(pill, dirty) {
                c.card(pill, 13, mix(c.base, c.accent, 0.14), mix(c.base, c.accent, 0.48));
                c.icon(R(pill.0 + 10, pill.1, 22, 26), "\u{e72e}", 12, c.accent);
                c.text(
                    R(pill.0 + 34, pill.1, bw - 44, 26),
                    "Инкогнито · История, cookie и формы не сохраняются",
                    12,
                    c.ink,
                    500,
                    false,
                );
            }
        }
        let room=self.prefs.room();
        if c.touches(R(mid - 210, cy - 175, 420, 152), dirty) {
            if room {
                c.room_clock(mid,cy,&now,&date);
            } else {
                let time = format!("{:02}:{:02}", now.wHour, now.wMinute);
                let size = self.prefs.skin().map_or(88, |s| i32::from(s.clock_size));
                let written = self.prefs.skin().is_some()
                    && c.studio_clock(mid, cy - 167, &time, &date, size, !plain);
                if !written {
                    if !plain {
                        c.text(R(mid-200,cy-165,400,108),&time,size,0x09091b,500,true);
                        c.text(R(mid-190,cy-64,380,32),&date,17,0x09091b,500,true);
                    }
                    c.text(R(mid-200,cy-167,400,108),&time,size,c.ink,500,true);
                    c.text(R(mid-190,cy-65,380,32),&date,17,c.dim,500,true);
                }
            }
        }
        let search = R(mid - span / 2, cy, span, 58);
        c.hit(search, A::HomeSearch);
        if c.touches(R(search.0 - 4, search.1 - 4, search.2 + 8, search.3 + 8), dirty) {
            if room {
                c.room_search(search, self.home_input);
            } else {
                let hot = c.hover == A::HomeSearch;
                let radius = match design::shape() {
                    themes::Shape::Pill => 29,
                    themes::Shape::Sharp => 4,
                    _ if glass => 20,
                    _ => 24,
                };
                if self.prefs.appearance.strong_focus && self.home_input {
                    c.fill(R(search.0-2, search.1-2, search.2+4, search.3+4), radius+2, c.accent);
                }
                if glass {
                    // An opaque field matches the native edit control during input.
                    let alpha = if self.home_input { 255 } else if hot { opacity.max(240) } else { opacity };
                    c.lens(search, field, alpha, radius, self.home_input);
                } else {
                    let border = if self.home_input || hot { c.accent } else { mix(c.base,c.dim,0.38) };
                    c.card(search, radius, field, border);
                }
            }
            c.icon(R(search.0 + 10, cy, 46, 58), "\u{e721}", 19, if glass {c.accent} else {c.dim});
            c.text(
                R(search.0 + 59, cy - 1, span - 148, 58),
                if self.home_input {""} else {"Поиск или адрес сайта"},
                16,
                c.dim,
                400,
                false,
            );
            let hint = R(mid + span / 2 - 83, cy + 15, 66, 28);
            c.card(hint, 8, mix(field, c.accent, 0.09), mix(field, c.dim, 0.24));
            c.text(hint, "Ctrl+L", 12, c.ink, 600, true);
        }
        if self.prefs.shortcuts {
            let step=(span/cols).min([110,100,88][self.prefs.appearance.density]);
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
                let tile_hit = R(xx-step/2,cy+73+row*94,step,89);
                c.hit(tile_hit,a);
                if !c.touches(R(tile_hit.0 - 2, tile_hit.1 - 2, tile_hit.2 + 4, tile_hit.3 + 4), dirty) {
                    continue;
                }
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
                let dark = favicon.map_or(!light, |icon| icon.1);
                let fill = if dark == !light {
                    if hover { c.surf } else { field }
                } else if dark { 0x212d43 } else { 0xf4f5ff };
                if room { c.room_tile(xx,yy,col,dark,hover); }
                else if glass {
                    c.lens(R(xx-26,yy-2,52,52),fill,if hover || favicon.is_some(){opacity.max(244)}else{opacity},12,hover);
                } else {
                    let tile_rad = match design::shape() {
                        themes::Shape::Pill => 24,
                        themes::Shape::Sharp => 4,
                        themes::Shape::Chamfer => 9,
                        _ => 16,
                    };
                    let tile_rim = if hover {
                        c.accent
                    } else if design::glow() >= 45 {
                        mix(edge, c.accent, 0.30)
                    } else {
                        edge
                    };
                    c.card(R(xx-24,yy,48,48),tile_rad,fill,tile_rim);
                }
                if let Some(icon)=favicon{
                    DrawIconEx(c.dc,c.p(xx-13),c.p(yy+11),icon.0,c.p(26),c.p(26),0,null_mut(),DI_NORMAL);
                }else{
                    c.text(R(xx-24,yy-1,48,48),&letter,if letter.len()==2{17}else{22},if room {color} else if tile.is_none() || hover {c.accent} else if light {color} else {c.ink},700,true);
                }
                if room {
                    let rect=R(xx-step/2+5,yy+55,step-10,22);
                    c.card(rect,6,if hover{0xffcce9}else{0xfff8ff},0x62438f);
                    c.text(rect,label,12,0x482666,600,true);
                    continue;
                }
                if !plain {
                    let bg = if light {0xffffff} else {0x08081b};
                    c.text(R(xx-step/2+2,yy+54,step-4,22),label,13,bg,700,true);
                }
                c.text(R(xx-step/2+2,yy+53,step-4,22),label,13,c.ink,600,true);
            }
        }
        if self.prefs.resource_widget && (cy-top>205 || pw>850) {
            let r=R(left+14,top+13,236,32);
            c.hit(r,A::Page(6));
            if c.touches(R(r.0 - 2, r.1 - 2, r.2 + 4, r.3 + 4), dirty) {
                c.card(r,14,if c.hover==A::Page(6){c.surf}else{field},edge);
                c.fill(R(r.0+12,r.1+13,6,6),3,c.accent);
                c.text(R(r.0+24,r.1,204,32),&self.monitor.rows[0],12,c.ink,600,true);
            }
        }
        let foot=top+ph-40;
        if pw>420 && ph>445 && (pages==1 || !self.prefs.shortcuts){
            let brand_r = R(left+16,foot,224,28);
            if c.touches(brand_r, dirty) {
                c.text(brand_r,if self.prefs.skin().is_some(){"✦   A V E L L O    /    S T U D I O"}else{"✦   A V E L L O"},11,if plain{c.dim}else{c.ink},600,false);
            }
        }
        if pages>1 && self.prefs.shortcuts{
            let rect=R(left+12,foot,100,28);
            c.hit(rect,A::NextLinks);
            if c.touches(R(rect.0 - 2, rect.1 - 2, rect.2 + 4, rect.3 + 4), dirty) {
                c.card(rect,12,field,edge);
                c.text(rect,&format!("{} / {}   →",offset/cap+1,pages),13,c.ink,600,true);
            }
        }
        let wp_rect=R(left+pw-164,foot,150,28);
        c.hit(wp_rect,A::Option(40));
        if c.touches(R(wp_rect.0 - 2, wp_rect.1 - 2, wp_rect.2 + 4, wp_rect.3 + 4), dirty) {
            c.card(wp_rect,12,if c.hover==A::Option(40){c.surf}else{design::colors(&self.prefs).field},mix(c.base,c.dim,0.24));
            c.icon(R(wp_rect.0+12,foot,22,28),"\u{e790}",14,c.accent);
            c.text(R(wp_rect.0+36,foot,108,28),"Галерея тем",13,c.ink,500,true);
        }
        RestoreDC(c.dc,clip);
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
        TIPS_BUF.with(|cell| {
            let mut buf = cell.borrow_mut();
            let Some((dc, _)) = buf.ensure(out, self.px(w), self.px(h)) else {
                return;
            };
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
                    c.list_card(R(5, y, w - 10, 44),false,true);
                } else if p.hover == Some(i) {
                    c.list_card(R(5, y, w - 10, 44),true,false);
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
        });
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
