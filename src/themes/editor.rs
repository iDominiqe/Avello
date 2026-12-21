//! Interactive Studio theme editor with live preview, color picker, and package export.
use super::*;
use super::preview::snapshots;
use super::style::{contrast_ratio, Backdrop, Layout, Shape, Style, Swatches, Typeface};
use windows_sys::Win32::UI::Controls::Dialogs::{
    ChooseColorW, CC_ANYCOLOR, CC_FULLOPEN, CC_RGBINIT, CHOOSECOLORW,
};

const EDIT_NAME_ID: usize = 1001;
const LOG_W: i32 = 960;
const LOG_H: i32 = 784;

struct Preset {
    label: &'static str,
    light: bool,
    layout: Layout,
    shape: Shape,
    backdrop: Backdrop,
    effect: Effect,
    glow: u8,
    radius: u8,
    colors: Swatches,
}

const PRESETS: [Preset; 6] = [
    Preset {
        label: "Кибер",
        light: false,
        layout: Layout::Arcade,
        shape: Shape::Chamfer,
        backdrop: Backdrop::Mesh,
        effect: Effect::Rain,
        glow: 80,
        radius: 10,
        colors: Swatches {
            window: 0x080b14,
            field: 0x12182b,
            text: 0xeef6ff,
            secondary: 0x91a7cc,
            hover: 0x1d2945,
            accent: 0x2ee6d6,
        },
    },
    Preset {
        label: "Сакура",
        light: true,
        layout: Layout::Sakura,
        shape: Shape::Pill,
        backdrop: Backdrop::Aurora,
        effect: Effect::Sakura,
        glow: 45,
        radius: 22,
        colors: Swatches {
            window: 0xfef4f8,
            field: 0xffffff,
            text: 0x2f1829,
            secondary: 0x7c5472,
            hover: 0xfce3ee,
            accent: 0xd9428c,
        },
    },
    Preset {
        label: "Аврора",
        light: false,
        layout: Layout::Glass,
        shape: Shape::Pill,
        backdrop: Backdrop::Aurora,
        effect: Effect::Fireflies,
        glow: 55,
        radius: 20,
        colors: Swatches {
            window: 0x0e1320,
            field: 0x182136,
            text: 0xf0f6ff,
            secondary: 0x9cb1d4,
            hover: 0x23314f,
            accent: 0x52d1ff,
        },
    },
    Preset {
        label: "Закат",
        light: false,
        layout: Layout::Glass,
        shape: Shape::Rounded,
        backdrop: Backdrop::Mesh,
        effect: Effect::Sparks,
        glow: 60,
        radius: 16,
        colors: Swatches {
            window: 0x16101c,
            field: 0x241a2e,
            text: 0xf9f1f7,
            secondary: 0xb9a2c9,
            hover: 0x342442,
            accent: 0xff7a59,
        },
    },
    Preset {
        label: "Изумруд",
        light: false,
        layout: Layout::Classic,
        shape: Shape::Rounded,
        backdrop: Backdrop::Aurora,
        effect: Effect::Fireflies,
        glow: 50,
        radius: 14,
        colors: Swatches {
            window: 0x0a1612,
            field: 0x132620,
            text: 0xebf8f3,
            secondary: 0x92baa9,
            hover: 0x1c382f,
            accent: 0x2ceaa3,
        },
    },
    Preset {
        label: "Нордик",
        light: true,
        layout: Layout::Glass,
        shape: Shape::Pill,
        backdrop: Backdrop::Aurora,
        effect: Effect::Snow,
        glow: 30,
        radius: 18,
        colors: Swatches {
            window: 0xeff4fa,
            field: 0xffffff,
            text: 0x141d31,
            secondary: 0x4b5f7a,
            hover: 0xdbe5f4,
            accent: 0x2d6cdf,
        },
    },
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Hit {
    None,
    Base(bool),
    LayoutBtn(usize),
    ShapeBtn(usize),
    BackdropBtn(usize),
    EffectBtn(usize),
    PresetBtn(usize),
    FontBtn(usize),
    Swatch(usize),
    AutoContrast,
    Harmony,
    Step(usize, i32),
    PickWallpaper,
    ClearWallpaper,
    PreviewTab(usize),
    Reset,
    Export,
    Cancel,
    Apply,
}

pub(super) struct Draft {
    pub(super) name: String,
    pub(super) light: bool,
    pub(super) style: Style,
    pub(super) dim: u8,
    pub(super) image_data: Vec<u8>,
    pub(super) decoded_raw: Option<Vec<u32>>,
}

impl Draft {
    pub(super) fn from_browser(b: &Browser) -> Self {
        let p = &b.prefs;
        let base_name = if p.applied.name.is_empty() {
            "Моя тема".to_owned()
        } else {
            let trimmed: String = p.applied.name.chars().take(28).collect();
            format!("{trimmed} · Своя")
        };
        let mut style = Style::from_prefs(p);
        if p.glass && style.glass_opacity.is_none() {
            style.glass_opacity = Some(84);
        }
        let image_data = if p.wallpaper == IMPORTED && valid_id(&p.theme_id) {
            let file = root().join(&p.theme_id).join("image.jpg");
            fs::metadata(&file)
                .ok()
                .filter(|m| m.len() <= MAX as u64)
                .and_then(|_| fs::read(&file).ok())
                .filter(|d| is_supported_image(d))
                .unwrap_or_default()
        } else {
            vec![]
        };
        let decoded_raw = if !image_data.is_empty() && valid_id(&p.theme_id) {
            image(&p.theme_id)
        } else {
            None
        };
        Self {
            name: base_name,
            light: p.light,
            style,
            dim: p.dim_percent.min(75),
            image_data,
            decoded_raw,
        }
    }

    pub(super) fn sanitized_name(&self) -> String {
        let cleaned: String = self
            .name
            .chars()
            .filter(|c| !c.is_control())
            .take(40)
            .collect();
        let trimmed = cleaned.trim();
        if trimmed.is_empty() {
            "Моя тема".into()
        } else {
            trimmed.into()
        }
    }

    pub(super) fn into_theme(&self, image_name: String) -> Theme {
        Theme {
            name: self.sanitized_name(),
            image: image_name,
            palette: usize::from(self.light),
            accent: 0,
            dim: self.dim.min(75),
            style: Some(self.style),
        }
    }

    pub(super) fn build_bundle(&self) -> Result<(Bundle, Vec<u32>), String> {
        let mut style = self.style;
        style.colors.ensure_contrast(self.light);
        let mut theme = Theme {
            name: self.sanitized_name(),
            image: if self.image_data.is_empty() {
                String::new()
            } else {
                "image.jpg".into()
            },
            palette: usize::from(self.light),
            accent: 0,
            dim: self.dim.min(75),
            style: Some(style),
        };
        let raw = serde_json::to_vec(&theme).map_err(|_| "Не удалось собрать тему")?;
        theme = parse(&raw)?;
        let mut prefs = Prefs::default();
        theme.configure(&mut prefs);
        let pixels = if let Some(decoded) = &self.decoded_raw {
            start::effects(decoded.clone(), &prefs)
        } else if !self.image_data.is_empty() {
            let temp = path().join("theme-editor.tmp");
            fs::write(&temp, &self.image_data).map_err(|_| "Ошибка чтения обоев")?;
            let decoded = start::decode(&temp);
            let _ = fs::remove_file(temp);
            start::effects(decoded.ok_or("Некорректная картинка")?, &prefs)
        } else {
            vec![]
        };
        Ok((
            Bundle {
                theme,
                data: self.image_data.clone(),
            },
            pixels,
        ))
    }
}

fn is_supported_image(data: &[u8]) -> bool {
    data.starts_with(&[255, 216, 255]) || data.starts_with(b"\x89PNG\r\n\x1a\n")
}

fn swatch_get(c: Swatches, i: usize) -> u32 {
    match i {
        0 => c.window,
        1 => c.field,
        2 => c.hover,
        3 => c.accent,
        4 => c.text,
        _ => c.secondary,
    }
}

fn swatch_set(c: &mut Swatches, i: usize, val: u32) {
    let val = val & 0xffffff;
    match i {
        0 => c.window = val,
        1 => c.field = val,
        2 => c.hover = val,
        3 => c.accent = val,
        4 => c.text = val,
        _ => c.secondary = val,
    }
}

struct EditorState<'a> {
    browser: &'a mut Browser,
    draft: Draft,
    preview_page: usize,
    frames: Option<([paint::BackBuffer; 2], [HDC; 2])>,
    buf: paint::BackBuffer,
    font: HFONT,
    edit_bg: u32,
    edit_ink: u32,
    edit: HWND,
    hits: Vec<(R, Hit)>,
    hover: Hit,
    custom_colors: [u32; 16],
    k: f32,
    result: usize, // 0 = open, 1 = apply, 2 = cancel
}

impl<'a> EditorState<'a> {
    fn px(&self, v: i32) -> i32 {
        (v as f32 * self.k).round() as i32
    }

    fn preview_dims(&self) -> (i32, i32) {
        (self.px(526).max(64), self.px(420).max(48))
    }

    unsafe fn rebuild_preview(&mut self) {
        let mut preview_prefs = self.browser.prefs.clone();
        let mut preview_theme = self.draft.into_theme(if self.draft.image_data.is_empty() {
            String::new()
        } else {
            "image.jpg".into()
        });
        preview_theme.accent = 0;
        preview_theme.configure(&mut preview_prefs);
        let mut pixels = if let Some(raw) = &self.draft.decoded_raw {
            start::effects(raw.clone(), &preview_prefs)
        } else {
            vec![]
        };
        let (pw, ph) = self.preview_dims();
        self.frames = snapshots(self.browser, &mut preview_prefs, &mut pixels, pw, ph);
    }

    unsafe fn pick_color(&mut self, h: HWND, idx: usize) {
        let cur = swatch_get(self.draft.style.colors, idx);
        let mut cc = CHOOSECOLORW {
            lStructSize: std::mem::size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: h,
            hInstance: null_mut(),
            rgbResult: rgb(cur),
            lpCustColors: self.custom_colors.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR,
            lCustData: 0,
            lpfnHook: None,
            lpTemplateName: null(),
        };
        if ChooseColorW(&mut cc) != 0 {
            let picked = rgb(cc.rgbResult) & 0xffffff;
            swatch_set(&mut self.draft.style.colors, idx, picked);
            self.rebuild_preview();
            InvalidateRect(h, null(), 0);
        }
    }

    unsafe fn pick_wallpaper(&mut self, h: HWND) {
        let Some(file) = transfer::pick_open_file(
            h,
            "Изображения (*.jpg;*.jpeg;*.png)\0*.jpg;*.jpeg;*.png\0\0",
            "Выберите обои для темы",
        ) else {
            return;
        };
        let Ok(meta) = fs::metadata(&file) else {
            return;
        };
        if meta.len() > MAX as u64 {
            let _ = MessageBoxW(
                h,
                wide("Размер файла обоев не должен превышать 8 МиБ.").as_ptr(),
                wide("Редактор тем").as_ptr(),
                MB_OK | MB_ICONWARNING,
            );
            return;
        }
        let Ok(data) = fs::read(&file) else {
            return;
        };
        if !is_supported_image(&data) {
            let _ = MessageBoxW(
                h,
                wide("Поддерживаются только изображения JPEG и PNG.").as_ptr(),
                wide("Редактор тем").as_ptr(),
                MB_OK | MB_ICONWARNING,
            );
            return;
        }
        let Some(decoded) = start::decode(&file) else {
            let _ = MessageBoxW(
                h,
                wide("Не удалось декодировать изображение.").as_ptr(),
                wide("Редактор тем").as_ptr(),
                MB_OK | MB_ICONWARNING,
            );
            return;
        };
        self.draft.image_data = data;
        self.draft.decoded_raw = Some(decoded);
        self.rebuild_preview();
        InvalidateRect(h, null(), 0);
    }

    unsafe fn export_json(&mut self, h: HWND) {
        let mut style = self.draft.style;
        style.colors.ensure_contrast(self.draft.light);
        let default_base: String = self
            .draft
            .sanitized_name()
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c.to_ascii_lowercase()
                } else {
                    '-'
                }
            })
            .collect();
        let slug = default_base.trim_matches('-');
        let stem = if slug.is_empty() { "avello-theme" } else { slug };
        let Some(dest) = transfer::pick_save_file(
            h,
            "Тема Avello (*.json)\0*.json\0\0",
            &format!("{stem}.json"),
            "json",
            "Экспорт темы Avello",
        ) else {
            return;
        };
        let image_name = if self.draft.image_data.is_empty() {
            String::new()
        } else {
            let ext = if self.draft.image_data.starts_with(b"\x89PNG\r\n\x1a\n") {
                "png"
            } else {
                "jpg"
            };
            let base_stem = dest
                .file_stem()
                .and_then(|s| s.to_str())
                .filter(|s| safe_part(s))
                .unwrap_or("wallpaper");
            let sidecar = format!("{base_stem}.{ext}");
            if fs::write(dest.with_file_name(&sidecar), &self.draft.image_data).is_err() {
                let _ = MessageBoxW(
                    h,
                    wide("Не удалось сохранить файл обоев рядом с темой.").as_ptr(),
                    wide("Экспорт темы").as_ptr(),
                    MB_OK | MB_ICONWARNING,
                );
                return;
            }
            sidecar
        };
        let mut draft_export = self.draft.into_theme(image_name);
        draft_export.style = Some(style);
        let Ok(json) = serde_json::to_vec_pretty(&draft_export) else {
            return;
        };
        if fs::write(&dest, json).is_ok() {
            let _ = MessageBoxW(
                h,
                i18n::wide_tr("Тема успешно экспортирована в файл .json.").as_ptr(),
                i18n::wide_tr("Экспорт темы").as_ptr(),
                MB_OK | MB_ICONINFORMATION,
            );
        } else {
            let _ = MessageBoxW(
                h,
                i18n::wide_tr("Не удалось записать файл темы.").as_ptr(),
                i18n::wide_tr("Экспорт темы").as_ptr(),
                MB_OK | MB_ICONWARNING,
            );
        }
    }

    unsafe fn handle_hit(&mut self, h: HWND, hit: Hit) {
        match hit {
            Hit::None => return,
            Hit::Base(light) => {
                if self.draft.light != light {
                    self.draft.light = light;
                    self.draft.style.colors =
                        Swatches::from_accent(self.draft.style.colors.accent, light);
                    self.rebuild_preview();
                }
            }
            Hit::LayoutBtn(i) => {
                let layout = [Layout::Classic, Layout::Glass, Layout::Arcade, Layout::Sakura][i];
                self.draft.style.layout = layout;
                if layout == Layout::Glass && self.draft.style.glass_opacity.is_none() {
                    self.draft.style.glass_opacity = Some(84);
                }
                self.rebuild_preview();
            }
            Hit::ShapeBtn(i) => {
                let shape = [Shape::Rounded, Shape::Pill, Shape::Chamfer, Shape::Sharp][i];
                self.draft.style.shape = Some(shape);
                self.rebuild_preview();
            }
            Hit::BackdropBtn(i) => {
                let bd = [Backdrop::Solid, Backdrop::Aurora, Backdrop::Mesh][i];
                self.draft.style.backdrop = Some(bd);
                self.rebuild_preview();
            }
            Hit::EffectBtn(i) => {
                let eff = [
                    Effect::None,
                    Effect::Sakura,
                    Effect::Rain,
                    Effect::Fireflies,
                    Effect::Snow,
                    Effect::Sparks,
                ][i];
                self.draft.style.effect = Some(eff);
                self.rebuild_preview();
            }
            Hit::PresetBtn(i) => {
                if let Some(p) = PRESETS.get(i) {
                    self.draft.light = p.light;
                    self.draft.style.layout = p.layout;
                    self.draft.style.shape = Some(p.shape);
                    self.draft.style.backdrop = Some(p.backdrop);
                    self.draft.style.effect = Some(p.effect);
                    self.draft.style.glow = Some(p.glow);
                    self.draft.style.radius = p.radius;
                    self.draft.style.colors = p.colors;
                    self.draft.style.colors.ensure_contrast(p.light);
                    self.draft.style.glass_opacity = (p.layout == Layout::Glass).then_some(84);
                    self.rebuild_preview();
                }
            }
            Hit::FontBtn(i) => {
                self.draft.style.font = [Typeface::System, Typeface::Rounded, Typeface::Mono][i];
                self.rebuild_preview();
            }
            Hit::Swatch(i) => {
                self.pick_color(h, i);
                return;
            }
            Hit::AutoContrast => {
                self.draft.style.colors.ensure_contrast(self.draft.light);
                self.rebuild_preview();
            }
            Hit::Harmony => {
                self.draft.style.colors =
                    Swatches::from_accent(self.draft.style.colors.accent, self.draft.light);
                self.rebuild_preview();
            }
            Hit::Step(kind, delta) => {
                match kind {
                    0 => {
                        let v = (i32::from(self.draft.style.radius) + delta * 2).clamp(0, 28) as u8;
                        self.draft.style.radius = v;
                    }
                    1 => {
                        let cur = i32::from(self.draft.style.effective_glow());
                        let v = (cur + delta * 15).clamp(0, 100) as u8;
                        self.draft.style.glow = Some(v);
                    }
                    2 => {
                        let v =
                            (i32::from(self.draft.style.clock_size) + delta * 4).clamp(54, 94) as u8;
                        self.draft.style.clock_size = v;
                    }
                    3 => {
                        let v = (i32::from(self.draft.style.search_width) + delta * 20)
                            .clamp(420, 740) as u16;
                        self.draft.style.search_width = v;
                    }
                    4 => {
                        self.draft.style.glass_opacity = match self.draft.style.glass_opacity {
                            None if delta > 0 => Some(65),
                            None => None,
                            Some(65) if delta < 0 => None,
                            Some(v) => Some((i32::from(v) + delta * 5).clamp(65, 100) as u8),
                        };
                    }
                    _ => {
                        self.draft.dim = (i32::from(self.draft.dim) + delta * 5).clamp(0, 75) as u8;
                    }
                }
                self.rebuild_preview();
            }
            Hit::PickWallpaper => {
                self.pick_wallpaper(h);
                return;
            }
            Hit::ClearWallpaper => {
                if !self.draft.image_data.is_empty() {
                    self.draft.image_data.clear();
                    self.draft.decoded_raw = None;
                    self.rebuild_preview();
                }
            }
            Hit::PreviewTab(p) => {
                self.preview_page = p;
            }
            Hit::Reset => {
                self.draft = Draft::from_browser(self.browser);
                SetWindowTextW(self.edit, wide(&self.draft.name).as_ptr());
                self.rebuild_preview();
            }
            Hit::Export => {
                self.export_json(h);
                return;
            }
            Hit::Cancel => {
                self.result = 2;
                return;
            }
            Hit::Apply => {
                self.result = 1;
                return;
            }
        }
        InvalidateRect(h, null(), 0);
    }

    unsafe fn paint(&mut self, out: HDC) {
        let mut r = RECT::default();
        GetClientRect(GetParent(self.edit), &mut r);
        let cw = r.right.max(1);
        let ch = r.bottom.max(1);
        let Some((dc, _)) = self.buf.ensure(out, cw, ch) else {
            return;
        };
        let c = self.draft.style.colors;
        let bg = c.window;
        let card = c.field;
        let surf = c.hover;
        let ink = c.text;
        let dim = c.secondary;
        let accent = c.accent;
        let edge = landscape::mix(card, dim, 0.28);
        let mut hits: Vec<(R, Hit)> = Vec::with_capacity(48);
        let px = |v: i32| (v as f32 * self.k).round() as i32;

        SetBkMode(dc, TRANSPARENT as i32);
        SelectObject(dc, GetStockObject(NULL_PEN));
        let brush = GetStockObject(DC_BRUSH);

        let rect_fill = |x: i32, y: i32, w: i32, h: i32, rad: i32, col: u32| {
            SetDCBrushColor(dc, rgb(col));
            let rr = RECT {
                left: px(x),
                top: px(y),
                right: px(x + w),
                bottom: px(y + h),
            };
            if rad <= 0 {
                FillRect(dc, &rr, brush);
            } else {
                let old = SelectObject(dc, brush);
                let d = px(rad * 2);
                RoundRect(dc, rr.left, rr.top, rr.right, rr.bottom, d, d);
                SelectObject(dc, old);
            }
        };
        let rect_card = |x: i32, y: i32, w: i32, h: i32, rad: i32, fill: u32, rim: u32| {
            rect_fill(x, y, w, h, rad, rim);
            if w > 2 && h > 2 {
                rect_fill(x + 1, y + 1, w - 2, h - 2, (rad - 1).max(0), fill);
            }
        };
        let draw_text = |x: i32, y: i32, w: i32, h: i32, s: &str, col: u32, center: bool| {
            SetTextColor(dc, rgb(col));
            let mut rr = RECT {
                left: px(x),
                top: px(y),
                right: px(x + w),
                bottom: px(y + h),
            };
            let flags = DT_SINGLELINE
                | DT_VCENTER
                | DT_END_ELLIPSIS
                | DT_NOPREFIX
                | if center { DT_CENTER } else { 0 };
            DrawTextW(dc, i18n::wide_tr(s).as_ptr(), -1, &mut rr, flags);
        };
        let pill_btn = |hits: &mut Vec<(R, Hit)>, x: i32, y: i32, w: i32, h: i32, title: &str, hit: Hit, active: bool, primary: bool| {
            let hot = self.hover == hit;
            let (fill, rim, text_col) = if primary {
                (
                    if hot { landscape::mix(accent, ink, 0.16) } else { accent },
                    accent,
                    bg,
                )
            } else if active {
                (landscape::mix(card, accent, 0.22), accent, accent)
            } else if hot {
                (surf, landscape::mix(surf, dim, 0.35), ink)
            } else {
                (landscape::mix(card, bg, 0.35), edge, ink)
            };
            rect_card(x, y, w, h, 8, fill, rim);
            draw_text(x + 4, y, w - 8, h, title, text_col, true);
            hits.push((R(px(x), px(y), px(w), px(h)), hit));
        };

        let old_font = SelectObject(dc, self.font);
        rect_fill(0, 0, LOG_W, LOG_H, 0, bg);
        rect_card(14, 14, 384, 710, 12, card, edge);
        draw_text(28, 25, 76, 28, "Название", dim, false);
        rect_card(108, 24, 276, 30, 8, bg, landscape::mix(edge, accent, 0.3));

        // Base mode
        draw_text(28, 62, 76, 26, "База", dim, false);
        pill_btn(&mut hits, 108, 62, 134, 26, "Тёмная", Hit::Base(false), !self.draft.light, false);
        pill_btn(&mut hits, 248, 62, 136, 26, "Светлая", Hit::Base(true), self.draft.light, false);

        // Layout
        draw_text(28, 94, 76, 26, "Макет", dim, false);
        for (i, label) in ["Классика", "Стекло", "Неон", "Сакура"].into_iter().enumerate() {
            let active = matches!(
                (i, self.draft.style.layout),
                (0, Layout::Classic) | (1, Layout::Glass) | (2, Layout::Arcade) | (3, Layout::Sakura)
            );
            pill_btn(&mut hits, 108 + i as i32 * 70, 94, 66, 26, label, Hit::LayoutBtn(i), active, false);
        }

        // Shape
        draw_text(28, 126, 76, 26, "Форма", dim, false);
        let cur_shape = self.draft.style.effective_shape();
        for (i, label) in ["Скругл.", "Капсула", "Скос", "Чёткая"].into_iter().enumerate() {
            let active = matches!(
                (i, cur_shape),
                (0, Shape::Rounded) | (1, Shape::Pill) | (2, Shape::Chamfer) | (3, Shape::Sharp)
            );
            pill_btn(&mut hits, 108 + i as i32 * 70, 126, 66, 26, label, Hit::ShapeBtn(i), active, false);
        }

        // Backdrop gradient
        draw_text(28, 158, 76, 26, "Градиент", dim, false);
        let cur_backdrop = self.draft.style.effective_backdrop();
        for (i, label) in ["Сплошной", "Аврора", "Неон"].into_iter().enumerate() {
            let active = matches!(
                (i, cur_backdrop),
                (0, Backdrop::Solid) | (1, Backdrop::Aurora) | (2, Backdrop::Mesh)
            );
            pill_btn(&mut hits, 108 + i as i32 * 93, 158, 89, 26, label, Hit::BackdropBtn(i), active, false);
        }

        // Living ambient effect
        draw_text(28, 190, 76, 26, "Эффект", dim, false);
        let cur_effect = self.draft.style.effective_effect();
        for (i, label) in ["Нет", "Сакура", "Дождь", "Огни", "Снег", "Искры"].into_iter().enumerate() {
            let active = matches!(
                (i, cur_effect),
                (0, Effect::None)
                    | (1, Effect::Sakura)
                    | (2, Effect::Rain)
                    | (3, Effect::Fireflies)
                    | (4, Effect::Snow)
                    | (5, Effect::Sparks)
            );
            pill_btn(&mut hits, 108 + i as i32 * 46, 190, 44, 26, label, Hit::EffectBtn(i), active, false);
        }

        // Font
        draw_text(28, 222, 76, 26, "Шрифт", dim, false);
        for (i, label) in ["System", "Rounded", "Mono"].into_iter().enumerate() {
            let active = matches!(
                (i, self.draft.style.font),
                (0, Typeface::System) | (1, Typeface::Rounded) | (2, Typeface::Mono)
            );
            pill_btn(&mut hits, 108 + i as i32 * 93, 222, 89, 26, label, Hit::FontBtn(i), active, false);
        }

        // One-click designer presets
        draw_text(28, 256, 356, 18, "Готовые палитры (в 1 клик)", dim, false);
        for (i, pr) in PRESETS.iter().enumerate() {
            let px_x = 28 + i as i32 * 60;
            let hit = Hit::PresetBtn(i);
            let hot = self.hover == hit;
            rect_card(
                px_x,
                277,
                56,
                26,
                8,
                if hot { surf } else { landscape::mix(card, pr.colors.window, 0.55) },
                if hot { pr.colors.accent } else { edge },
            );
            rect_card(px_x + 4, 284, 10, 12, 5, pr.colors.accent, pr.colors.accent);
            draw_text(px_x + 14, 277, 40, 26, pr.label, ink, true);
            hits.push((R(px(px_x), px(277), px(56), px(26)), hit));
        }

        // Color swatches (2x3)
        draw_text(28, 311, 356, 18, "Цвета палитры (клик для выбора RGB)", dim, false);
        let swatch_names = ["Фон окна", "Карточки", "Наведение", "Акцент", "Текст", "Подписи"];
        for (i, title) in swatch_names.into_iter().enumerate() {
            let col = i as i32 % 2;
            let row = i as i32 / 2;
            let sx = 28 + col * 180;
            let sy = 333 + row * 34;
            let hit = Hit::Swatch(i);
            let hot = self.hover == hit;
            let val = swatch_get(c, i);
            rect_card(
                sx,
                sy,
                174,
                29,
                8,
                if hot { surf } else { landscape::mix(card, bg, 0.35) },
                if hot { accent } else { edge },
            );
            rect_card(sx + 7, sy + 5, 19, 19, 9, val, dim);
            draw_text(sx + 31, sy, 81, 29, title, ink, false);
            draw_text(sx + 110, sy, 58, 29, &format!("#{val:06X}"), dim, true);
            hits.push((R(px(sx), px(sy), px(174), px(29)), hit));
        }

        pill_btn(&mut hits, 28, 441, 174, 26, "Автоконтраст", Hit::AutoContrast, false, false);
        pill_btn(&mut hits, 208, 441, 176, 26, "Гармония от акцента", Hit::Harmony, false, false);

        // Steppers
        let glass_txt = match self.draft.style.glass_opacity {
            Some(v) => format!("{v}%"),
            None => "Выкл".into(),
        };
        let steppers = [
            ("Скругление углов", format!("{} px", self.draft.style.radius)),
            ("Свечение акцента", format!("{}%", self.draft.style.effective_glow())),
            ("Размер часов", format!("{} px", self.draft.style.clock_size)),
            ("Ширина поиска", format!("{} px", self.draft.style.search_width)),
            ("Прозрачность стекла", glass_txt),
            ("Затемнение обоев", format!("{}%", self.draft.dim)),
        ];
        for (idx, (label, val)) in steppers.into_iter().enumerate() {
            let sy = 477 + idx as i32 * 33;
            draw_text(28, sy, 180, 27, label, ink, false);
            pill_btn(&mut hits, 214, sy, 32, 27, "−", Hit::Step(idx, -1), false, false);
            rect_card(250, sy, 98, 27, 7, bg, edge);
            draw_text(252, sy, 94, 27, &val, accent, true);
            pill_btn(&mut hits, 352, sy, 32, 27, "+", Hit::Step(idx, 1), false, false);
        }

        // Wallpaper row
        let has_wp = !self.draft.image_data.is_empty();
        pill_btn(
            &mut hits,
            28,
            679,
            if has_wp { 226 } else { 356 },
            34,
            if has_wp { "Заменить обои…" } else { "Выбрать обои (.jpg / .png)…" },
            Hit::PickWallpaper,
            false,
            false,
        );
        if has_wp {
            pill_btn(&mut hits, 262, 679, 122, 34, "Убрать фон", Hit::ClearWallpaper, false, false);
        }

        // Right panel: preview + diagnostics
        rect_card(412, 14, 534, 710, 12, card, edge);
        pill_btn(&mut hits, 426, 26, 134, 30, "Новая вкладка", Hit::PreviewTab(0), self.preview_page == 0, false);
        pill_btn(&mut hits, 566, 26, 114, 30, "Настройки", Hit::PreviewTab(1), self.preview_page == 1, false);

        let contrast_ok = c.contrast_ok(self.draft.light);
        let text_ratio = contrast_ratio(c.window, c.text)
            .min(contrast_ratio(c.field, c.text))
            .min(contrast_ratio(c.hover, c.text));
        let accent_ratio = contrast_ratio(c.window, c.accent).min(contrast_ratio(c.field, c.accent));
        let status = if contrast_ok {
            format!("Контраст OK ({text_ratio:.1}:1)")
        } else {
            format!("Низкий контраст ({text_ratio:.1}:1)")
        };
        rect_card(
            694,
            26,
            238,
            30,
            8,
            landscape::mix(card, if contrast_ok { accent } else { 0xe56b6f }, 0.14),
            if contrast_ok { accent } else { 0xe56b6f },
        );
        draw_text(700, 26, 226, 30, &status, if contrast_ok { accent } else { 0xe56b6f }, true);

        // Live preview bitmap
        rect_card(424, 66, 510, 426, 10, bg, edge);
        if let Some((_, dcs)) = &self.frames {
            let (pw, ph) = self.preview_dims();
            let dst_w = px(504).min(pw);
            let dst_h = px(420).min(ph);
            SetStretchBltMode(dc, HALFTONE as i32);
            StretchBlt(
                dc,
                px(427),
                px(69),
                dst_w,
                dst_h,
                dcs[self.preview_page],
                0,
                0,
                pw,
                ph,
                SRCCOPY,
            );
        }

        // Token summary card
        rect_card(424, 504, 510, 206, 10, bg, edge);
        let layout_name = match self.draft.style.layout {
            Layout::Classic => "Классика",
            Layout::Glass => "Стекло",
            Layout::Arcade => "Неон / Киберпанк",
            Layout::Sakura => "Сакура",
        };
        let shape_name = match cur_shape {
            Shape::Rounded => "Скругл.",
            Shape::Pill => "Капсула",
            Shape::Chamfer => "Скос",
            Shape::Sharp => "Чёткая",
        };
        let bd_name = match cur_backdrop {
            Backdrop::Solid => "Сплошной",
            Backdrop::Aurora => "Аврора",
            Backdrop::Mesh => "Неон",
        };
        let eff_name = match cur_effect {
            Effect::None => "Нет",
            Effect::Sakura => "Сакура",
            Effect::Rain => "Дождь",
            Effect::Fireflies => "Огни",
            Effect::Snow => "Снег",
            Effect::Sparks => "Искры",
        };
        let wp_label = if self.draft.image_data.is_empty() {
            "Без обоев".into()
        } else {
            format!("Обои: {} КиБ", (self.draft.image_data.len() / 1024).max(1))
        };
        draw_text(
            440,
            516,
            478,
            24,
            &format!("Пакет: {}  ·  {layout_name}", self.draft.sanitized_name()),
            ink,
            false,
        );
        draw_text(
            440,
            544,
            478,
            22,
            &format!(
                "{shape_name}  ·  {bd_name}  ·  {eff_name}  ·  {}%",
                self.draft.style.effective_glow()
            ),
            accent,
            false,
        );
        draw_text(
            440,
            570,
            478,
            22,
            &format!(
                "Скругление {} px  ·  Часы {} px  ·  Поиск {} px  ·  {wp_label}",
                self.draft.style.radius, self.draft.style.clock_size, self.draft.style.search_width
            ),
            dim,
            false,
        );
        draw_text(
            440,
            596,
            478,
            22,
            &format!(
                "Контраст текста {text_ratio:.1}:1 (мин. 4.5)  ·  Акцента {accent_ratio:.1}:1 (мин. 2.7)"
            ),
            dim,
            false,
        );
        for i in 0..6 {
            rect_card(440 + i as i32 * 44, 634, 36, 22, 6, swatch_get(c, i), edge);
        }

        // Bottom actions bar
        pill_btn(&mut hits, 14, 736, 174, 34, "Экспорт в .json…", Hit::Export, false, false);
        pill_btn(&mut hits, 198, 736, 134, 34, "Сбросить", Hit::Reset, false, false);
        pill_btn(&mut hits, 638, 736, 114, 34, "Отмена", Hit::Cancel, false, false);
        pill_btn(&mut hits, 762, 736, 184, 34, "Сохранить и применить", Hit::Apply, false, true);

        SelectObject(dc, old_font);
        BitBlt(out, 0, 0, cw, ch, dc, 0, 0, SRCCOPY);
        self.hits = hits;
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    if m == WM_NCCREATE {
        SetWindowLongPtrW(
            h,
            GWLP_USERDATA,
            (*(l as *const CREATESTRUCTW)).lpCreateParams as isize,
        );
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut EditorState<'_>;
    if let Some(s) = ptr.as_mut() {
        match m {
            WM_CLOSE => {
                s.result = 2;
                return 0;
            }
            WM_CTLCOLOREDIT if l as HWND == s.edit => {
                let hdc = w as HDC;
                SetBkMode(hdc, OPAQUE as i32);
                SetTextColor(hdc, rgb(s.edit_ink));
                SetBkColor(hdc, rgb(s.edit_bg));
                SetDCBrushColor(hdc, rgb(s.edit_bg));
                return GetStockObject(DC_BRUSH) as isize;
            }
            WM_COMMAND if w >> 16 == EN_CHANGE as usize && l as HWND == s.edit => {
                let len = GetWindowTextLengthW(s.edit);
                let mut buf = vec![0u16; len.max(0) as usize + 1];
                let got = GetWindowTextW(s.edit, buf.as_mut_ptr(), buf.len() as i32);
                if got >= 0 {
                    s.draft.name = String::from_utf16_lossy(&buf[..got as usize]);
                    InvalidateRect(h, null(), 0);
                }
                return 0;
            }
            WM_MOUSEMOVE => {
                let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
                let hover = s
                    .hits
                    .iter()
                    .rev()
                    .find(|(r, _)| r.has(x, y))
                    .map_or(Hit::None, |(_, hit)| *hit);
                if hover != s.hover {
                    s.hover = hover;
                    InvalidateRect(h, null(), 0);
                }
                return 0;
            }
            WM_LBUTTONUP => {
                let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
                if let Some((_, hit)) = s.hits.iter().rev().find(|(r, _)| r.has(x, y)).copied() {
                    s.handle_hit(h, hit);
                }
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(h, &mut ps);
                let c = s.draft.style.colors;
                s.edit_bg = c.window;
                s.edit_ink = c.text;
                s.paint(dc);
                EndPaint(h, &ps);
                return 0;
            }
            _ => {}
        }
    }
    DefWindowProcW(h, m, w, l)
}

pub(super) fn open(b: &mut Browser) {
    unsafe {
        let draft = Draft::from_browser(b);
        let parent = b.h;
        let mon = MonitorFromWindow(parent, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let work_h = if GetMonitorInfoW(mon, &mut mi) != 0 {
            (mi.rcWork.bottom - mi.rcWork.top - 48).max(480) as f32
        } else {
            752.0
        };
        let k = b.scale.min(work_h / LOG_H as f32);
        let colors = design::colors(&b.prefs);
        let px = |x: i32| (x as f32 * k).round() as i32;
        let instance = GetModuleHandleW(null());
        let cls = wide("AvelloThemeEditor");
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(proc),
            hInstance: instance,
            hIcon: LoadIconW(instance, 1 as _),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: cls.as_ptr(),
            ..Default::default()
        });
        let mut r = RECT::default();
        GetWindowRect(parent, &mut r);
        let mut wr = RECT {
            left: 0,
            top: 0,
            right: px(LOG_W),
            bottom: px(LOG_H),
        };
        let style = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_CLIPCHILDREN;
        AdjustWindowRectEx(&mut wr, style, 0, 0);
        let win_w = wr.right - wr.left;
        let win_h = wr.bottom - wr.top;
        let font = paint::font(px(13), 500, design::family());

        let initial_name = draft.name.clone();
        let mut state = EditorState {
            browser: b,
            draft,
            preview_page: 0,
            frames: None,
            buf: paint::BackBuffer::default(),
            font,
            edit_bg: colors.base,
            edit_ink: colors.ink,
            edit: null_mut(),
            hits: vec![],
            hover: Hit::None,
            custom_colors: [0x242c40; 16],
            k,
            result: 0,
        };
        state.rebuild_preview();

        let h = CreateWindowExW(
            0,
            cls.as_ptr(),
            i18n::wide_tr("Avello Studio · Редактор тем").as_ptr(),
            style,
            (r.left + r.right - win_w) / 2,
            (r.top + r.bottom - win_h) / 2,
            win_w,
            win_h,
            parent,
            null_mut(),
            instance,
            (&mut state as *mut EditorState<'_>).cast(),
        );
        if h.is_null() {
            DeleteObject(font);
            return;
        }
        design::apply_dwm(h, state.draft.light, colors.base);
        let edit = CreateWindowExW(
            0,
            wide("EDIT").as_ptr(),
            wide(&initial_name).as_ptr(),
            WS_CHILD | WS_VISIBLE | WS_TABSTOP | ES_AUTOHSCROLL as u32,
            px(114),
            px(29),
            px(264),
            px(20),
            h,
            EDIT_NAME_ID as HMENU,
            instance,
            null(),
        );
        SendMessageW(edit, WM_SETFONT, font as usize, 1);
        SendMessageW(edit, EM_LIMITTEXT, 40, 0);
        state.edit = edit;

        EnableWindow(parent, 0);
        ShowWindow(h, SW_SHOW);
        let mut msg = MSG::default();
        #[allow(clippy::while_immutable_condition)] // Mutated via GWLP_USERDATA in DispatchMessageW
        while state.result == 0 {
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                PostQuitMessage(msg.wParam as i32);
                break;
            }
            if msg.message == WM_KEYDOWN && msg.wParam == 27 && msg.hwnd != edit {
                state.result = 2;
                break;
            }
            if IsDialogMessageW(h, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        let apply = state.result == 1;
        let built = if apply {
            Some(state.draft.build_bundle())
        } else {
            None
        };
        drop(state);
        EnableWindow(parent, 1);
        SetActiveWindow(parent);
        DestroyWindow(h);
        DeleteObject(font);

        if let Some(res) = built {
            match res {
                Ok((bundle, pixels)) => {
                    if let Err(err) = b.save_and_apply_bundle(bundle, pixels) {
                        b.notify(&err);
                    } else {
                        b.notify("Тема сохранена и применена");
                    }
                }
                Err(err) => b.notify(&err),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draft_builds_and_roundtrips_valid_theme_bundle() {
        let mut style = Style::from_prefs(&Prefs::default());
        style.layout = Layout::Arcade;
        style.font = Typeface::Rounded;
        style.radius = 14;
        style.search_width = 620;
        style.clock_size = 82;
        style.colors = Swatches::from_accent(0x20e1d3, false);
        style.glass_opacity = Some(80);
        let mut draft = Draft {
            name: "  Custom Neon  ".into(),
            light: false,
            style,
            dim: 25,
            image_data: vec![],
            decoded_raw: None,
        };
        assert_eq!(draft.sanitized_name(), "Custom Neon");
        let (bundle, pixels) = draft.build_bundle().unwrap();
        assert!(pixels.is_empty());
        assert_eq!(bundle.theme.name, "Custom Neon");
        assert!(bundle.theme.style.unwrap().valid(false));

        // Even empty name falls back cleanly without failing validation.
        draft.name = "   \n\t  ".into();
        assert_eq!(draft.sanitized_name(), "Моя тема");
    }
}
