use super::*;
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
struct Canvas {
    dc: HDC,
    k: f32,
    ink: u32,
    dim: u32,
    surf: u32,
    accent: u32,
    hover: A,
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
            let b = CreateSolidBrush(rgb(col));
            let old = SelectObject(self.dc, b);
            let rr = self.rect(r);
            let d = self.p(rad * 2);
            if rad == 0 {
                FillRect(self.dc, &rr, b);
            } else {
                RoundRect(self.dc, rr.left, rr.top, rr.right, rr.bottom, d, d);
            }
            SelectObject(self.dc, old);
            DeleteObject(b);
        }
    }
    fn text(&self, r: R, s: &str, size: i32, col: u32, weight: i32, center: bool) {
        unsafe {
            let f = font(
                self.p(size),
                weight,
                if weight == 0 {
                    "Segoe MDL2 Assets"
                } else {
                    "Segoe UI"
                },
            );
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
            DeleteObject(f);
        }
    }
    fn icon(&self, r: R, s: &str, size: i32, col: u32) {
        self.text(r, s, size, col, 0, true)
    }
    fn btn(&mut self, r: R, s: &str, a: A, on: bool) {
        self.hit(r, a);
        let hover = a == self.hover;
        if hover || on {
            self.fill(r, 9, if a == A::Quit { 0xca3953 } else { self.surf })
        }
        self.icon(
            r,
            s,
            if matches!(a, A::Min | A::Quit | A::Max) {
                12
            } else {
                16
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
    pub unsafe fn paint(&mut self, out: HDC) {
        let (w, h) = (self.w, self.hgt);
        if w < 1 || h < 1 {
            return;
        }
        let dc = CreateCompatibleDC(out);
        let bitmap = CreateCompatibleBitmap(out, self.px(w) + 2, self.px(h) + 2);
        let old = SelectObject(dc, bitmap);
        SetBkMode(dc, TRANSPARENT as i32);
        SelectObject(dc, GetStockObject(NULL_PEN));
        let (base, surf, ink, dim, accent) = if self.light {
            (0xe9eef6, 0xd6dfed, 0x111a34, 0x465671, 0x006b76)
        } else {
            (0x131724, 0x30364a, 0xeff3ff, 0xaab5cf, 0x78e1d3)
        };
        let mut c = Canvas {
            dc,
            k: self.scale,
            ink,
            dim,
            surf,
            accent,
            hover: self.hover,
            hits: vec![],
        };
        c.fill(R(0, 0, w + 2, h + 2), 0, base);
        c.hit(R(0, 0, w, 48), A::Drag);
        c.text(R(14, 3, 30, 39), "✦", 28, accent, 600, true);
        c.text(R(48, 3, 76, 40), "Avello", 18, ink, 650, false);
        let room = w - 322;
        let count = self.tabs.len() as i32;
        let tw = (room / count).clamp(100, 224);
        let slots = (room / tw).max(1) as usize;
        let start = (self.active + 1).saturating_sub(slots);
        let mut x = 124;
        for (i, t) in self.tabs.iter().enumerate().skip(start).take(slots) {
            let r = R(x, 7, tw - 4, 34);
            c.hit(r, A::Select(i));
            let active = i == self.active;
            if active || self.hover == A::Select(i) || self.hover == A::Close(i) {
                c.fill(r, 11, if active { self.field() } else { surf });
            }
            c.text(
                R(x + 5, 7, 26, 34),
                if t.busy {
                    "◌"
                } else if t.web.is_none() {
                    "✦"
                } else {
                    "●"
                },
                if t.web.is_none() { 17 } else { 11 },
                if active { accent } else { dim },
                500,
                true,
            );
            c.text(
                R(x + 33, 6, tw - 68, 34),
                &t.title,
                13,
                if active { ink } else { dim },
                if active { 600 } else { 400 },
                false,
            );
            let close = R(x + tw - 34, 11, 26, 26);
            c.hit(close, A::Close(i));
            if c.hover == A::Close(i) {
                c.fill(close, 8, surf);
            }
            c.icon(close, "\u{e711}", 10, dim);
            x += tw;
        }
        c.btn(R(x + 2, 8, 32, 32), "\u{e710}", A::New, false);
        c.btn(R(w - 134, 7, 40, 32), "\u{e921}", A::Min, false);
        c.btn(
            R(w - 90, 7, 40, 32),
            if IsZoomed(self.h) != 0 {
                "\u{e923}"
            } else {
                "\u{e922}"
            },
            A::Max,
            false,
        );
        c.btn(R(w - 46, 7, 40, 32), "\u{e8bb}", A::Quit, false);
        for (i, (glyph, action)) in [
            ("\u{e72b}", A::Back),
            ("\u{e72a}", A::Forward),
            ("\u{e72c}", A::Reload),
            ("\u{e80f}", A::Home),
        ]
        .into_iter()
        .enumerate()
        {
            c.btn(R(10 + i as i32 * 36, 54, 34, 34), glyph, action, false);
        }
        let t = &self.tabs[self.active];
        let bar = R(158, 51, w - 211, 40);
        if GetFocus() == self.edit {
            c.fill(R(157, 50, w - 209, 42), 15, accent);
        }
        c.fill(bar, 14, self.field());
        c.hit(bar, A::Focus);
        c.icon(
            R(162, 52, 36, 38),
            if t.web.is_some() {
                "\u{e774}"
            } else {
                "\u{e721}"
            },
            15,
            dim,
        );
        let marked = self.marks.iter().any(|(_, s)| s == &t.url);
        c.btn(
            R(w - 92, 54, 34, 34),
            if marked { "\u{e735}" } else { "\u{e734}" },
            A::Mark,
            marked,
        );
        c.btn(
            R(w - 44, 54, 34, 34),
            if self.light { "\u{e708}" } else { "\u{e706}" },
            A::Theme,
            false,
        );
        for (i, (symbol, a)) in [
            ("\u{e710}", A::New),
            ("\u{e734}", A::Panel(1)),
            ("\u{e81c}", A::Panel(2)),
            ("\u{e8fd}", A::Panel(3)),
        ]
        .into_iter()
        .enumerate()
        {
            c.btn(
                R(10, 103 + 48 * i as i32, 40, 40),
                symbol,
                a,
                match a {
                    A::Panel(p) => p == self.panel,
                    _ => true,
                },
            );
        }
        c.text(
            R(5, h - 54, 50, 34),
            &format!("{}%", t.zoom * 10),
            11,
            dim,
            600,
            true,
        );
        if self.panel != 0 {
            c.text(
                R(70, 102, 180, 40),
                match self.panel {
                    1 => "Закладки",
                    2 => "История",
                    _ => "Вкладки",
                },
                19,
                ink,
                600,
                false,
            );
            c.btn(R(260, 106, 30, 30), "\u{e711}", A::Panel(self.panel), false);
            let tabs = self.panel == 3;
            let len = if tabs {
                self.tabs.len()
            } else {
                self.items().len()
            };
            if len == 0 {
                c.text(R(72, 155, 206, 32), "Здесь пока пусто", 14, dim, 400, false);
            }
            let rows = ((h - 158) / 44).max(1) as usize;
            self.offset = self.offset.min(len.saturating_sub(rows));
            if len > rows {
                let track = h - 158;
                let thumb = (track * rows as i32 / len as i32).max(20);
                let position = (track - thumb) * self.offset as i32 / (len - rows) as i32;
                c.fill(R(295, 150 + position, 3, thumb), 1, dim);
            }
            for i in self.offset..len.min(self.offset + rows) {
                let (title, action) = if tabs {
                    (&self.tabs[i].title, A::Select(i))
                } else {
                    (&self.items()[i].0, A::Item(i))
                };
                let y = 150 + (i - self.offset) as i32 * 44;
                let r = R(64, y, 228, 39);
                c.hit(r, action);
                if self.hover == action || (tabs && i == self.active) {
                    c.fill(r, 9, surf)
                }
                c.text(R(74, y, 206, 39), title, 14, ink, 500, false);
            }
        }
        if t.web.is_none() {
            self.home(&mut c);
        }
        if !self.message.is_empty() {
            c.fill(R(w / 2 - 165, 6, 330, 36), 12, surf);
            c.text(
                R(w / 2 - 160, 6, 320, 36),
                &self.message,
                14,
                accent,
                600,
                true,
            );
        }
        self.regions = c.hits;
        BitBlt(out, 0, 0, self.px(w) + 1, self.px(h) + 1, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        if self.first.elapsed().as_secs() < 5 && self.minute == 61 {
            let _ = std::fs::write(
                path().join("first-paint.txt"),
                format!("{} ms", self.first.elapsed().as_millis()),
            );
            self.minute = 60;
        }
    }

    unsafe fn home(&self, c: &mut Canvas) {
        use landscape::*;
        let R(x, y, width, height) = self.area;
        let d = self.px(28);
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
        let sw = ((width as f32 / height as f32) * H as f32).min(W as f32) as i32;
        let sh = ((height as f32 / width as f32) * W as f32).min(H as f32) as i32;
        SetStretchBltMode(c.dc, COLORONCOLOR);
        StretchDIBits(
            c.dc,
            x,
            y,
            width,
            height,
            (W as i32 - sw) / 2,
            (H as i32 - sh) / 2,
            sw,
            sh,
            self.scene.as_ptr() as _,
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        let left = if self.panel == 0 { 60 } else { 304 };
        let mid = (left + self.w - 10) / 2;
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
        let cy = 100 + (self.hgt - 110) * 43 / 100;
        let span = 600.min(self.w - left - 68);
        c.text(
            R(mid - 200, cy - 167, 400, 108),
            &format!("{:02}:{:02}", now.wHour, now.wMinute),
            88,
            0xffffff,
            500,
            true,
        );
        c.text(
            R(mid - 190, cy - 65, 380, 32),
            &date,
            17,
            0xe5eafe,
            500,
            true,
        );
        let search = R(mid - span / 2, cy, span, 58);
        c.hit(search, A::Focus);
        c.fill(
            search,
            24,
            if c.hover == A::Focus {
                0xffffff
            } else {
                0xf1f3fc
            },
        );
        c.icon(R(search.0 + 10, cy, 46, 58), "\u{e721}", 19, 0x485572);
        c.text(
            R(search.0 + 59, cy - 1, span - 148, 58),
            "Поиск или адрес сайта",
            16,
            0x525b76,
            400,
            false,
        );
        c.fill(R(mid + span / 2 - 78, cy + 15, 60, 28), 8, 0xe0e5f1);
        c.text(
            R(mid + span / 2 - 78, cy + 15, 60, 28),
            "Ctrl + L",
            12,
            0x525d79,
            600,
            true,
        );
        let step = (span / 5).min(99);
        for (i, (label, _, color)) in LINKS.iter().enumerate() {
            let xx = mid + (i as i32 - 2) * step;
            let a = A::Link(i);
            let yy = cy + 87 - if c.hover == a { 3 } else { 0 };
            c.hit(R(xx - step / 2, cy + 77, step, 90), a);
            c.fill(
                R(xx - 24, yy, 48, 48),
                16,
                if c.hover == a { 0xffffff } else { 0xe8ebf7 },
            );
            c.text(
                R(xx - 24, yy - 1, 48, 48),
                ["G", "▶", "GH", "P", "W"][i],
                if i == 2 { 17 } else { 22 },
                *color,
                700,
                true,
            );
            c.text(
                R(xx - step / 2, yy + 54, step, 22),
                label,
                13,
                0x222644,
                700,
                true,
            );
            c.text(
                R(xx - step / 2, yy + 53, step, 22),
                label,
                13,
                0xffffff,
                600,
                true,
            );
        }
        c.text(
            R(left + 26, self.hgt - 60, 210, 30),
            "✦   A V E L L O    /    N A T I V E",
            12,
            0xe5eafe,
            600,
            false,
        );
        c.text(
            R(self.w - 168, self.hgt - 60, 136, 30),
            "Сумерки   ·   01",
            13,
            0xe5eafe,
            500,
            true,
        );
        SelectClipRgn(c.dc, null_mut());
    }
}
