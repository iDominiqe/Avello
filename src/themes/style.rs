use super::*;

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    #[default]
    Classic,
    Glass,
    Arcade,
    Sakura,
}

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Shape {
    #[default]
    Rounded,
    Pill,
    Chamfer,
    Sharp,
}

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Backdrop {
    #[default]
    Solid,
    Aurora,
    Mesh,
}

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    #[default]
    None,
    Sakura,
    Rain,
    Fireflies,
    Snow,
    Sparks,
}

#[derive(Default, Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Typeface {
    #[default]
    System,
    Rounded,
    Mono,
}
impl Typeface {
    pub fn family(self) -> &'static str {
        match self {
            Self::System => "Segoe UI",
            Self::Rounded => "Segoe UI Variable Display",
            Self::Mono => "Consolas",
        }
    }
}

// Fixed-size declarative tokens. No executable code, font files or web URLs.
#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Style {
    pub layout: Layout,
    pub font: Typeface,
    pub radius: u8,
    // Retained only for compatibility with existing 1.15.0 gallery IDs.
    #[serde(default)]
    depth: u8,
    pub search_width: u16,
    pub clock_size: u8,
    pub colors: Swatches,
    // Optional for local Studio themes. Omit when unset to preserve package IDs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glass_opacity: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shape: Option<Shape>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backdrop: Option<Backdrop>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glow: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub effect: Option<Effect>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Swatches {
    pub window: u32,
    pub field: u32,
    pub text: u32,
    pub secondary: u32,
    pub hover: u32,
    pub accent: u32,
}
fn luminance(rgb: u32) -> f32 {
    let channel = |shift: u32| {
        let s = ((rgb >> shift) & 255) as f32 / 255.;
        if s <= 0.04045 {
            s / 12.92
        } else {
            ((s + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
}

pub(crate) fn contrast_ratio(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

fn adjust_for_contrast(color: u32, backgrounds: &[u32; 3], min_ratio: f32, light_bg: bool) -> u32 {
    if backgrounds.iter().all(|&bg| contrast_ratio(bg, color) >= min_ratio) {
        return color;
    }
    let target = if light_bg { 0x090d16 } else { 0xf5f8ff };
    for step in 1..=32 {
        let candidate = landscape::mix(color, target, step as f32 / 32.);
        if backgrounds.iter().all(|&bg| contrast_ratio(bg, candidate) >= min_ratio) {
            return candidate;
        }
    }
    if light_bg { 0x101828 } else { 0xf4f7ff }
}

impl Swatches {
    pub(super) fn from_accent(accent: u32, light: bool) -> Self {
        let base_window = if light { 0xedf2f9 } else { 0x111623 };
        let base_field = if light { 0xffffff } else { 0x20273b };
        let base_hover = if light { 0xd7e1ef } else { 0x2f3a54 };
        let mut s = Self {
            window: landscape::mix(base_window, accent, if light { 0.06 } else { 0.09 }),
            field: landscape::mix(base_field, accent, if light { 0.02 } else { 0.08 }),
            hover: landscape::mix(base_hover, accent, if light { 0.14 } else { 0.18 }),
            text: if light { 0x141d31 } else { 0xf1f5ff },
            secondary: if light { 0x455670 } else { 0xaebad3 },
            accent,
        };
        s.ensure_contrast(light);
        s
    }

    pub(super) fn contrast_ok(self, light: bool) -> bool {
        let bgs = [self.window, self.field, self.hover];
        (luminance(self.window) > luminance(self.text)) == light
            && bgs.iter().all(|&bg| {
                contrast_ratio(bg, self.text) >= 4.5
                    && contrast_ratio(bg, self.secondary) >= 2.7
                    && contrast_ratio(bg, self.accent) >= 2.7
            })
    }

    pub(super) fn ensure_contrast(&mut self, light: bool) {
        if luminance(self.window) == luminance(self.text)
            || ((luminance(self.window) > luminance(self.text)) != light)
        {
            self.text = if light { 0x141d31 } else { 0xf1f5ff };
        }
        let bgs = [self.window, self.field, self.hover];
        self.text = adjust_for_contrast(self.text, &bgs, 4.6, light);
        self.secondary = adjust_for_contrast(self.secondary, &bgs, 2.8, light);
        self.accent = adjust_for_contrast(self.accent, &bgs, 2.8, light);
        if !self.contrast_ok(light) {
            *self = Self::from_accent(self.accent, light);
        }
    }
}

impl Style {
    pub fn effective_shape(self) -> Shape {
        self.shape.unwrap_or(match self.layout {
            Layout::Arcade => Shape::Chamfer,
            Layout::Glass => Shape::Pill,
            Layout::Classic | Layout::Sakura => Shape::Rounded,
        })
    }

    pub fn effective_backdrop(self) -> Backdrop {
        self.backdrop.unwrap_or(match self.layout {
            Layout::Classic => Backdrop::Solid,
            Layout::Glass | Layout::Sakura => Backdrop::Aurora,
            Layout::Arcade => Backdrop::Mesh,
        })
    }

    pub fn effective_glow(self) -> u8 {
        self.glow.map(|v| v.min(100)).unwrap_or(match self.layout {
            Layout::Arcade => 75,
            Layout::Glass | Layout::Sakura => 40,
            Layout::Classic => 15,
        })
    }

    pub fn effective_effect(self) -> Effect {
        self.effect.unwrap_or(match self.layout {
            Layout::Sakura => Effect::Sakura,
            Layout::Arcade => Effect::Sparks,
            Layout::Glass => Effect::Fireflies,
            Layout::Classic => Effect::None,
        })
    }

    pub(super) fn from_prefs(p: &Prefs) -> Self {
        let c = design::colors(p);
        let fallback_layout = if design::cyber(p) {
            Layout::Arcade
        } else if p.room() {
            Layout::Sakura
        } else if p.glass {
            Layout::Glass
        } else {
            Layout::Classic
        };
        let fallback_font = match p.ui_family() {
            "Consolas" => Typeface::Mono,
            "Segoe UI Variable Display" => Typeface::Rounded,
            _ => Typeface::System,
        };
        let mut s = p.skin().unwrap_or(Self {
            layout: fallback_layout,
            font: fallback_font,
            radius: p.ui_radius().min(28),
            depth: 0,
            search_width: 600,
            clock_size: 86,
            colors: Swatches {
                window: c.base,
                field: c.field,
                text: c.ink,
                secondary: c.dim,
                hover: c.surface,
                accent: c.accent,
            },
            glass_opacity: p.glass.then_some(84),
            shape: None,
            backdrop: None,
            glow: None,
            effect: None,
        });
        if p.appearance.font != 0 {
            s.font = fallback_font;
        }
        if p.appearance.radius != 0 {
            s.radius = p.appearance.radius.min(28);
        }
        s.colors.accent = c.accent;
        s.colors.ensure_contrast(p.light);
        s
    }

    pub fn valid(self, light: bool) -> bool {
        let c = self.colors;
        self.radius <= 28
            && self.depth <= 24
            && self.glass_opacity.is_none_or(|v| (65..=100).contains(&v))
            && self.glow.is_none_or(|v| v <= 100)
            && (420..=740).contains(&self.search_width)
            && (54..=94).contains(&self.clock_size)
            && [c.window, c.field, c.text, c.secondary, c.hover, c.accent]
                .iter()
                .all(|&v| v <= 0xffffff)
            && c.contrast_ok(light)
    }
    pub fn palette(self) -> design::Colors {
        let c = self.colors;
        design::Colors {
            base: c.window,
            field: c.field,
            ink: c.text,
            dim: c.secondary,
            surface: c.hover,
            accent: c.accent,
        }
    }
}
#[derive(Clone, Default)]
pub struct Applied {
    pub name: String,
    pub style: Option<Style>,
    pub accent: usize,
}

impl Theme {
    pub(super) fn configure(&self, p: &mut Prefs) {
        p.appearance.auto = false;
        p.appearance.font = 0;
        p.appearance.radius = 0;
        p.palette = self.ui_palette();
        p.light = design::THEMES[p.palette].6;
        p.accent = self.accent;
        p.dim_percent = self.dim;
        p.blur_radius = 0;
        p.wallpaper = if self.image.is_empty() {
            start::PLAIN
        } else {
            IMPORTED
        };
        p.glass = self.style.is_some_and(|s| s.layout == Layout::Glass);
        p.applied = self.applied();
    }
    fn applied(&self) -> Applied {
        Applied {
            name: self.name.clone(),
            style: self.style,
            accent: self.accent,
        }
    }
}

// Record only the four controls a package can override. Native light/dark
// share one entry so an automatic Windows mode change keeps personal choices.
#[derive(Serialize, Deserialize, Clone, Copy)]
pub struct ThemeChoices {
    accent: usize,
    font: usize,
    radius: u8,
    glass: bool,
}

impl Prefs {
    fn remember_style(&mut self) {
        if (self.theme_id.is_empty() && self.skin().is_some())
            || (!self.theme_id.is_empty() && !valid_id(&self.theme_id))
        {
            return;
        }
        self.theme_choices.insert(self.theme_id.clone(), ThemeChoices {
            accent: self.accent,
            font: self.appearance.font,
            radius: self.appearance.radius,
            glass: self.glass,
        });
    }
    fn recall_style(&mut self) {
        if let Some(choice) = self.theme_choices.get(&self.theme_id) {
            if choice.accent < design::ACCENTS { self.accent = choice.accent; }
            self.appearance.font = choice.font;
            self.appearance.radius = choice.radius;
            self.appearance.normalize();
            self.glass = choice.glass;
        }
    }
    pub(super) fn select_package(&mut self, theme: &Theme, id: String) {
        self.remember_style();
        theme.configure(self);
        self.theme_id = id;
        self.recall_style();
    }
    pub fn skin(&self) -> Option<Style> {
        self.applied.style
    }
    pub fn glass_skin(&self) -> bool {
        self.glass
            && self
                .skin()
                .is_some_and(|s| matches!(s.layout, Layout::Glass | Layout::Classic))
    }
    pub fn room(&self) -> bool {
        self.skin()
            .map_or(self.palette == design::ROOM, |s| s.layout == Layout::Sakura)
    }
    pub fn theme_name(&self) -> &str {
        if !self.applied.name.is_empty() {
            &self.applied.name
        } else {
            design::THEMES[design::theme_index(self)].0
        }
    }
    pub fn restore_theme(&mut self) {
        if self.theme_id.is_empty() {
            return;
        }
        if valid_id(&self.theme_id) {
            let file = root().join(&self.theme_id).join("theme.json");
            if let Some(t) = read_manifest(&file) {
                if t.ui_palette() == self.palette {
                    self.applied = t.applied();
                    return;
                }
                // Older versions allowed changing the palette separately.
                if self.wallpaper == IMPORTED {
                    return;
                }
            }
        }
        self.native_theme(usize::from(self.light));
    }
    pub fn native_theme(&mut self, i: usize) {
        self.remember_style();
        self.theme_id.clear();
        self.appearance.auto = false;
        self.applied = Applied::default();
        self.light = i == 1;
        self.palette = usize::from(self.light);
        self.accent = design::DEFAULT_ACCENT;
        self.appearance.font = 0;
        self.appearance.radius = 0;
        self.glass = false;
        self.recall_style();
        self.wallpaper = start::PLAIN;
        self.dim_percent = 0;
        self.blur_radius = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn vision() -> Theme {
        parse(include_bytes!("../../docs/vision.json")).unwrap()
    }
    #[test]
    fn installed_and_native_overrides_survive_switching_and_restart() {
        let mut p = Prefs::default();
        let theme = vision();
        p.accent = 8;
        p.appearance.font = 2;
        p.select_package(&theme, "a".repeat(64));
        p.accent = 4;
        p.appearance.font = 3;
        p.appearance.radius = 16;
        p.glass = false;
        p.select_package(&theme, "b".repeat(64));
        assert_eq!(p.accent, theme.accent);
        assert!(p.glass);
        let mut p: Prefs = serde_json::from_value(serde_json::to_value(p).unwrap()).unwrap();
        p.native_theme(0);
        assert_eq!((p.accent, p.appearance.font, p.appearance.radius), (8, 2, 0));
        p.select_package(&theme, "a".repeat(64));
        assert_eq!((p.accent, p.appearance.font, p.appearance.radius), (4, 3, 16));
        assert!(!p.glass);
        for i in 0..design::ACCENTS {
            p.accent = i;
            assert_eq!(design::colors(&p).accent, design::accent_color(&p, i));
        }
    }
    #[test]
    fn native_reset_preserves_site_settings_and_shortcuts() {
        let mut p = Prefs::default();
        assert_eq!(p.wallpaper, start::PLAIN);
        assert!(!p.glass);
        p.sites = profile::SiteAppearance::Dark;
        let links = p.tiles.len();
        vision().configure(&mut p);
        assert!(p.glass_skin());
        p.theme_id = "A".repeat(64);
        for n in 0..=1 {
            p.native_theme(n);
            assert_eq!(p.accent, design::DEFAULT_ACCENT);
            assert!(p.skin().is_none() && p.theme_id.is_empty());
            assert!(!p.glass && p.wallpaper == start::PLAIN);
            assert_eq!(p.tiles.len(), links);
            assert_eq!(p.sites, profile::SiteAppearance::Dark);
            assert_eq!(p.light, n == 1);
        }
    }
    #[test]
    fn legacy_manifest_keeps_its_identity_and_radius() {
        let mut theme = vision();
        let mut value = serde_json::to_value(&theme).unwrap();
        assert!(value["style"].get("glass_opacity").is_none());
        value["style"]["glass_opacity"] = serde_json::json!(75);
        theme = parse(&serde_json::to_vec(&value).unwrap()).unwrap();
        assert_eq!(theme.style.unwrap().glass_opacity, Some(75));
        for radius in [0, 3, 12, 14, 22, 28] {
            theme.style.as_mut().unwrap().radius = radius;
            let mut p = Prefs::default();
            theme.configure(&mut p);
            let steps = p.radius_steps();
            let (labels, selected) = p.radius_labels();
            assert!(steps.windows(2).all(|v| v[0] < v[1]));
            assert_eq!(steps[selected], radius);
            assert_eq!(labels[selected], radius.to_string());
            p.appearance.radius = 8;
            assert_eq!(p.ui_radius(), 8);
            assert!(p.radius_steps().contains(&radius));
        }
    }

    #[test]
    fn reject_bad_tokens_and_executable_fields() {
        let original = serde_json::to_value(vision()).unwrap();
        for (key, bad) in [
            ("glass_opacity", serde_json::json!(64)),
            ("glass_opacity", serde_json::json!(101)),
            ("depth", serde_json::json!(25)),
            ("radius", serde_json::json!(90)),
            ("font", serde_json::json!("https://example.com/file")),
            ("script", serde_json::json!("code")),
            ("search_width", serde_json::json!(0)),
            ("clock_size", serde_json::json!(1)),
        ] {
            let mut t = original.clone();
            t["style"][key] = bad;
            assert!(parse(&serde_json::to_vec(&t).unwrap()).is_err());
        }
        let mut t = original;
        t["style"]["colors"]["text"] = t["style"]["colors"]["window"].clone();
        assert!(parse(&serde_json::to_vec(&t).unwrap()).is_err());
    }
    #[test]
    fn legacy_packages_keep_their_identity() {
        let t = parse(include_bytes!("../../Themes/room.json")).unwrap();
        assert!(t.style.is_none());
        assert_eq!(t.ui_palette(), design::ROOM);
        assert!(serde_json::to_value(t).unwrap().get("style").is_none());
    }

    #[test]
    fn theme_editor_harmony_and_contrast_always_produce_valid_style() {
        for light in [false, true] {
            for accent in [0x2784ff, 0x12cc89, 0xffd32e, 0xff4258, 0x9a6aff] {
                let mut s = Style::from_prefs(&Prefs {
                    light,
                    ..Default::default()
                });
                s.colors = Swatches::from_accent(accent, light);
                assert!(s.valid(light));
                s.colors.text = s.colors.window;
                s.colors.secondary = s.colors.field;
                s.colors.accent = s.colors.hover;
                s.colors.ensure_contrast(light);
                assert!(s.valid(light));
            }
        }
    }

    #[test]
    fn shape_backdrop_and_glow_preserve_legacy_ids_and_validate() {
        let base = vision();
        let val = serde_json::to_value(&base).unwrap();
        assert!(val["style"].get("shape").is_none());
        assert!(val["style"].get("backdrop").is_none());
        assert!(val["style"].get("glow").is_none());

        let mut custom = val;
        custom["style"]["shape"] = serde_json::json!("chamfer");
        custom["style"]["backdrop"] = serde_json::json!("mesh");
        custom["style"]["glow"] = serde_json::json!(85);
        let parsed = parse(&serde_json::to_vec(&custom).unwrap()).unwrap();
        let st = parsed.style.unwrap();
        assert_eq!(st.effective_shape(), Shape::Chamfer);
        assert_eq!(st.effective_backdrop(), Backdrop::Mesh);
        assert_eq!(st.effective_glow(), 85);

        let mut bad = custom;
        bad["style"]["glow"] = serde_json::json!(101);
        assert!(parse(&serde_json::to_vec(&bad).unwrap()).is_err());
    }
}
