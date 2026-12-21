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
impl Style {
    pub fn valid(self, light: bool) -> bool {
        let c = self.colors;
        let luminance = |rgb: u32| {
            let channel = |shift: u32| {
                let s = ((rgb >> shift) & 255) as f32 / 255.;
                if s <= 0.04045 {
                    s / 12.92
                } else {
                    ((s + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        };
        let contrast = |a, b| {
            let (a, b) = (luminance(a), luminance(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        self.radius <= 28
            && self.depth <= 24
            && self.glass_opacity.is_none_or(|v| (65..=100).contains(&v))
            && (420..=740).contains(&self.search_width)
            && (54..=94).contains(&self.clock_size)
            && [c.window, c.field, c.text, c.secondary, c.hover, c.accent]
                .iter()
                .all(|&v| v <= 0xffffff)
            && (luminance(c.window) > luminance(c.text)) == light
            && [c.window, c.field, c.hover].iter().all(|&bg| {
                contrast(bg, c.text) >= 4.5
                    && contrast(bg, c.secondary) >= 2.7
                    && contrast(bg, c.accent) >= 2.7
            })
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

impl Prefs {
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
        self.theme_id.clear();
        self.appearance.auto = false;
        self.applied = Applied::default();
        self.light = i == 1;
        self.palette = usize::from(self.light);
        self.accent = 0;
        self.glass = false;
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
}
