use super::*;
use crate::downloads::{self, Control::*};

thread_local! {
    static DOWNLOAD_BUF: RefCell<BackBuffer> = RefCell::new(BackBuffer::default());
}

pub(super) fn clear_cache() {
    DOWNLOAD_BUF.with(|cell| *cell.borrow_mut() = BackBuffer::default());
}

fn file_badge(c: &Canvas, d: &web::Download, x: i32, y: i32) {
    let (icon, color) = match downloads::category(&d.name) {
        1 => ("\u{e8d5}", 0xe6a441),
        2 => ("\u{e714}", 0xb878ea),
        3 => ("\u{e8d6}", 0xf56f94),
        4 => ("\u{eb9f}", 0x1cb49d),
        5 => ("\u{e8a5}", 0x5693ed),
        6 => ("\u{e71d}", 0x9380f0),
        _ => ("\u{e8a5}", c.accent),
    };
    let r = R(x, y, 36, 36);
    c.fill(r, 10, mix(c.base, color, 0.17));
    c.icon(r, icon, 17, mix(color, c.ink, 0.19));
}

fn progress_strip(c: &Canvas, d: &web::Download, x: i32, y: i32, w: i32) {
    let segments = match &d.kind {
        web::DownloadKind::Multi(job) => job.segments(),
        _ => vec![d.progress],
    };
    let n = segments.len() as i32;
    for (idx, part) in segments.into_iter().enumerate() {
        let left = idx as i32 * w / n;
        let len = (idx as i32 + 1) * w / n - left - if n > 1 { 3 } else { 0 };
        c.fill(R(x + left, y, len, 4), 2, mix(c.base, c.dim, 0.24));
        let pixels = (len as f32 * part.clamp(0., 1.)).round() as i32;
        if pixels > 0 {
            c.fill(
                R(x + left, y, pixels, 4),
                2,
                if d.running { c.accent } else { c.dim },
            );
        }
    }
}

fn filter_button(
    c: &mut Canvas,
    r: R,
    icon: &str,
    label: &str,
    control: downloads::Control,
    field: u32,
) {
    let a = A::Downloads(control);
    c.hit(r, a);
    c.card(
        r,
        8,
        if c.hover == a { c.surf } else { field },
        mix(c.base, c.dim, 0.19),
    );
    c.icon(R(r.0 + 3, r.1, 28, r.3), icon, 14, c.accent);
    c.text(
        R(r.0 + 32, r.1, r.2 - 54, r.3),
        label,
        13,
        c.ink,
        500,
        false,
    );
    c.icon(R(r.0 + r.2 - 24, r.1, 20, r.3), "\u{e70d}", 10, c.dim);
}

impl Browser {
    pub(super) fn draw_download_header(&self, c: &mut Canvas, w: i32, field: u32) {
        let m = &self.transfers;
        let active = self.downloads.iter().filter(|d| d.running).count();
        let waiting = self.downloads.iter().filter(|d| d.queued.is_some()).count();
        let paused = self
            .downloads
            .iter()
            .filter(|d| d.resumable && d.queued.is_none())
            .count();
        let done = self.downloads.iter().filter(|d| d.completed).count();
        let right = 64 + w;
        let live = active + waiting != 0;
        if live || paused != 0 {
            let action = A::Downloads(if live { PauseAll } else { ResumeAll });
            let r = R(right - 221, 106, 146, 30);
            c.hit(r, action);
            c.fill(
                r,
                9,
                mix(
                    c.base,
                    c.accent,
                    if c.hover == action { 0.24 } else { 0.12 },
                ),
            );
            c.icon(
                R(r.0 + 5, 106, 28, 30),
                if live { "\u{e769}" } else { "\u{e768}" },
                13,
                c.accent,
            );
            c.text(
                R(r.0 + 34, 106, 109, 30),
                if live {
                    "Пауза для всех"
                } else {
                    "Продолжить все"
                },
                12,
                c.ink,
                600,
                false,
            );
        }
        if self
            .downloads
            .iter()
            .any(|d| matches!(d.kind, web::DownloadKind::Past))
        {
            c.btn(
                R(right - 68, 106, 30, 30),
                "\u{e74d}",
                A::Downloads(Clear),
                false,
            );
        }

        let speed = *m.speeds.last().unwrap();
        c.card(
            R(64, 152, w - 214, 43),
            10,
            mix(field, c.accent, 0.05),
            mix(field, c.accent, 0.18),
        );
        c.icon(R(71, 152, 34, 43), "\u{e896}", 17, c.accent);
        c.text(
            R(108, 152, 114, 43),
            &format!("{}/с", downloads::format_size(speed)),
            17,
            c.ink,
            600,
            false,
        );
        let graph_width = w - 388;
        let peak = m.speeds.iter().max().copied().unwrap_or(0).max(1) as f32;
        for (i, s) in m.speeds.iter().enumerate() {
            let x = 223 + i as i32 * graph_width / 48;
            let width = (223 + (i as i32 + 1) * graph_width / 48 - x - 1).max(1);
            let h = if *s == 0 {
                2
            } else {
                (26. * (*s as f32 / peak)).round().max(3.) as i32
            };
            c.fill(
                R(x, 187 - h, width, h),
                1,
                if *s == 0 {
                    mix(field, c.dim, 0.33)
                } else {
                    c.accent
                },
            );
        }
        let focus = unsafe { GetFocus() } == self.passwords.search_edit;
        c.card(
            R(right - 206, 152, 206, 43),
            10,
            field,
            if focus {
                c.accent
            } else {
                mix(field, c.dim, 0.21)
            },
        );
        c.icon(R(right - 202, 152, 28, 43), "\u{e721}", 14, c.dim);

        let third = (w - 16) / 3;
        filter_button(
            c,
            R(64, 202, third, 32),
            "\u{e71c}",
            downloads::TYPES[m.filter],
            Type,
            field,
        );
        filter_button(
            c,
            R(72 + third, 202, third, 32),
            "\u{e8fd}",
            &format!("Одновременно  {}", self.prefs.parallel_downloads),
            Slots,
            field,
        );
        let limit = downloads::rate_label(self.prefs.download_kib);
        let label = if w > 610 {
            format!("Avello  ·  {limit}")
        } else {
            limit
        };
        filter_button(
            c,
            R(80 + third * 2, 202, w - 16 - third * 2, 32),
            "\u{e9d9}",
            &label,
            Rate,
            field,
        );
        let counts = [self.downloads.len(), active, waiting, paused, done];
        let units = [0, 16, 39, 59, 80, 100];
        for (i, title) in downloads::STATES.iter().enumerate() {
            let a = A::Downloads(State(i));
            let x = 64 + w * units[i] / 100;
            let bw = 64 + w * units[i + 1] / 100 - x;
            let r = R(x, 241, bw - 3, 28);
            let on = m.state == i;
            c.hit(r, a);
            if on || a == c.hover {
                c.fill(
                    r,
                    8,
                    if on {
                        mix(c.base, c.accent, 0.16)
                    } else {
                        c.surf
                    },
                );
            }
            c.text(
                r,
                &format!("{}  {}", title, counts[i]),
                if w < 600 { 12 } else { 13 },
                if on { c.ink } else { c.dim },
                if on { 600 } else { 500 },
                true,
            );
        }
    }

    pub(super) fn draw_download_empty(&self, c: &Canvas, w: i32) {
        let blank = self.downloads.is_empty();
        c.list_card(R(64, 278, w, 135), false, false);
        c.icon(
            R(64, 292, w, 38),
            if blank { "\u{e896}" } else { "\u{e71c}" },
            26,
            c.accent,
        );
        c.text(
            R(64, 335, w, 24),
            if blank {
                "Загрузок пока нет"
            } else {
                "По этому фильтру файлов нет"
            },
            16,
            c.ink,
            600,
            true,
        );
        c.text(
            R(64, 362, w, 22),
            if blank {
                "Начните скачивание на сайте. Ход загрузки появится здесь."
            } else {
                "Проверьте строку поиска, состояние и тип файла."
            },
            13,
            c.dim,
            400,
            true,
        );
    }

    pub(super) fn draw_download_card(&self, c: &mut Canvas, d: &web::Download, y: i32, w: i32) {
        let right = 64 + w;
        let live = d.running || d.resumable;
        c.hit(R(64,y,w,62),A::DownloadMenu(d.id));
        let label_w = w - if d.completed { 180 } else { 144 };
        c.list_card(
            R(64, y, w, 62),
            matches!(c.hover,A::Download(id,_) | A::DownloadMenu(id) if id==d.id),
            d.running,
        );
        file_badge(c, d, 76, y + 13);
        c.text(R(124, y + 5, label_w, 23), &d.name, 14, c.ink, 600, false);
        let color = if d.completed {
            mix(0x18b487, c.ink, 0.27)
        } else if d.running {
            c.accent
        } else {
            c.dim
        };
        c.text(
            R(124, y + 28, label_w, 19),
            &d.status,
            12,
            color,
            400,
            false,
        );
        if live {
            progress_strip(c, d, 124, y + 50, label_w);
            if !matches!(d.kind, web::DownloadKind::Stream(_)) {
                c.btn(
                    R(right - 76, y + 14, 32, 32),
                    if d.running || d.queued.is_some() {
                        "\u{e769}"
                    } else {
                        "\u{e768}"
                    },
                    A::Download(d.id, 0),
                    false,
                );
            }
            c.btn(
                R(right - 40, y + 14, 32, 32),
                "\u{e711}",
                A::Download(d.id, 1),
                false,
            );
        } else {
            if d.completed {
                c.btn(
                    R(right - 112, y + 14, 32, 32),
                    "\u{e8e5}",
                    A::Download(d.id, 2),
                    false,
                );
                c.btn(
                    R(right - 76, y + 14, 32, 32),
                    "\u{e838}",
                    A::Download(d.id, 3),
                    false,
                );
            }
            c.btn(
                R(right - 40, y + 14, 32, 32),
                "\u{e711}",
                A::Download(d.id, 4),
                false,
            );
        }
    }

    pub unsafe fn draw_download_popup(&self, out: HDC) {
        let w = self.popup.width;
        let h = self.compact_height();
        DOWNLOAD_BUF.with(|cell| {
            let mut buffer = cell.borrow_mut();
            let Some((dc, _)) = buffer.ensure(out, self.px(w), self.px(h)) else {
                return;
            };
            self.draw_download_popup_into(out, dc, w, h);
        });
    }

    unsafe fn draw_download_popup_into(&self, out: HDC, dc: HDC, w: i32, h: i32) {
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
            cyber: design::cyber(&self.prefs),
            ink,
            dim,
            surf: surface,
            accent,
            hover: A::None,
            hover_t: 1.,
            base,
            hits: vec![],
        };
        c.fill(R(0, 0, w, h), 0, mix(dim, accent, 0.35));
        c.card(R(0, 0, w, h), design::menu_radius(), field, mix(dim, accent, 0.35));
        c.text(R(17, 1, w - 64, 40), "Загрузки", 16, ink, 600, false);
        c.icon(R(w - 47, 1, 36, 40), "\u{e711}", 13, dim);
        if self.downloads.is_empty() {
            c.list_card(R(8, 42, w - 16, 56), false, false);
            c.icon(R(17, 49, 34, 39), "\u{e8a5}", 18, accent);
            c.text(
                R(49, 42, w - 58, 56),
                "Загрузок пока нет",
                14,
                dim,
                400,
                false,
            );
        }
        for (i, d) in self.downloads.iter().take(4).enumerate() {
            let y = 42 + i as i32 * 56;
            c.list_card(R(7, y, w - 14, 55), self.popup.hover == Some(i), false);
            file_badge(&c, d, 16, y + 10);
            c.text(R(63, y + 3, w - 119, 22), &d.name, 13, ink, 600, false);
            let label = if d.running && d.speed() > 0 {
                format!(
                    "{}%  ·  {}/с{}",
                    (d.progress * 100.) as u32,
                    downloads::format_size(d.speed()),
                    downloads::eta(d.total, d.got, d.speed())
                        .map_or(String::new(), |s| format!("  ·  {s}"))
                )
            } else {
                d.status.clone()
            };
            c.text(R(63, y + 24, w - 119, 18), &label, 12, dim, 400, false);
            if d.running || d.resumable {
                progress_strip(&c, d, 63, y + 45, w - 119);
            }
            c.icon(
                R(w - 47, y, 36, 56),
                if d.running || d.queued.is_some() {
                    "\u{e769}"
                } else if d.resumable {
                    "\u{e768}"
                } else if d.completed {
                    "\u{e838}"
                } else {
                    "\u{e76c}"
                },
                15,
                accent,
            );
        }
        c.fill(R(16, h - 41, w - 32, 1), 0, mix(field, dim, 0.22));
        c.text(
            R(0, h - 41, w, 40),
            "Все загрузки     Ctrl + J",
            13,
            accent,
            600,
            true,
        );
        BitBlt(out, 0, 0, self.px(w), self.px(h), dc, 0, 0, SRCCOPY);
    }
}
