//! Native appearance preferences. Website colors still follow the WebView2 profile.
use super::*;
use serde::{Deserialize, Serialize};
use windows_sys::Win32::System::Registry::*;

pub const FONTS: [&str; 5] = ["Шрифт темы", "Segoe UI", "Tahoma", "Verdana", "Consolas"];
pub const DENSITY: [&str; 3] = ["Свободно", "Обычно", "Плотно"];
pub const RADII: [u8; 4] = [4, 8, 12, 16];
pub const ROW: i32 = 52;
// Keep 32 logical pixels per swatch, including the endpoints, at the narrowest two-column width.
pub const SPLIT: i32 = 714;
pub const PANEL_ROWS: usize = 11;
pub fn stride(width: i32, height: i32) -> i32 {
    if width >= SPLIT {
        ((height - 98) / PANEL_ROWS as i32).clamp(ROW, 66)
    } else {
        ROW
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Settings {
    pub auto: bool,
    pub density: usize,
    pub font: usize,
    pub radius: u8,
    pub strong_focus: bool,
    pub dividers: bool,
    pub compact_nav: bool,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            auto: false,
            density: 1,
            font: 0,
            radius: 0,
            strong_focus: false,
            dividers: false,
            compact_nav: false,
        }
    }
}
impl Settings {
    pub fn normalize(&mut self) {
        if self.density >= DENSITY.len() {
            self.density = 1;
        }
        if self.font >= FONTS.len() {
            self.font = 0;
        }
        if !RADII.contains(&self.radius) {
            self.radius = 0;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Mode(usize),
    Tone(usize),
    Density(usize),
    Font(usize),
    Radius(usize),
}
impl Choice {
    pub fn slider(self) -> bool {
        matches!(self, Self::Density(_) | Self::Radius(_))
    }
}

fn windows_light() -> Option<bool> {
    let mut value = 0u32;
    let mut size = std::mem::size_of_val(&value) as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize").as_ptr(),
            wide("AppsUseLightTheme").as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then_some(value != 0)
}

impl Prefs {
    pub fn ui_family(&self) -> &'static str {
        if self.appearance.font == 0 {
            self.skin().map_or("Segoe UI", |s| s.font.family())
        } else {
            FONTS[self.appearance.font]
        }
    }
    pub fn ui_radius(&self) -> u8 {
        match self.appearance.radius {
            0 => self.skin().map_or(12, |s| s.radius),
            r => r,
        }
    }
    pub fn radius_steps(&self) -> Vec<u8> {
        let mut steps = RADII.to_vec();
        if let Some(style) = self.skin() {
            if let Err(i) = steps.binary_search(&style.radius) {
                steps.insert(i, style.radius);
            }
        }
        steps
    }
    pub fn radius_labels(&self) -> (Vec<String>, usize) {
        let steps = self.radius_steps();
        let selected = steps
            .iter()
            .position(|r| *r == self.ui_radius())
            .unwrap_or(2);
        (steps.iter().map(u8::to_string).collect(), selected)
    }
    pub fn mode_index(&self) -> Option<usize> {
        if !self.theme_id.is_empty() || self.skin().is_some() {
            None
        } else if self.appearance.auto {
            Some(0)
        } else {
            Some(if self.light { 1 } else { 2 })
        }
    }
    pub fn sync_system_theme(&mut self) -> bool {
        if !self.appearance.auto || self.mode_index() != Some(0) {
            return false;
        }
        let Some(light) = windows_light() else {
            return false;
        };
        if self.light == light {
            return false;
        }
        self.light = light;
        self.palette = usize::from(light);
        true
    }
    fn switch_mode(&mut self, mode: usize, light: bool) {
        let native = self.mode_index().is_some();
        let (accent, glass) = (self.accent, self.glass);
        self.native_theme(usize::from(light));
        if native {
            self.accent = accent;
            self.glass = glass;
        }
        self.appearance.auto = mode == 0;
    }
}

impl Browser {
    pub fn appearance_open(&self) -> bool {
        self.internal_page == 5 && self.settings_group == 1 && self.settings_query.trim().is_empty()
    }
    pub fn appearance_rows(&self) -> usize {
        if self.geometry().content.2 >= SPLIT {
            PANEL_ROWS
        } else {
            PANEL_ROWS * 2
        }
    }
    // The physical hit regions are shared by pointer clicks and drags, including at non-100% DPI.
    pub fn slider_at(&self, drag: Choice, x: i32) -> Option<Choice> {
        if !self.appearance_open() {
            return None;
        }
        self.regions
            .iter()
            .filter_map(|(r, action)| {
                let A::Look(candidate) = *action else {
                    return None;
                };
                if std::mem::discriminant(&drag) != std::mem::discriminant(&candidate) || r.3 <= 0 {
                    return None;
                }
                Some(((x - x.clamp(r.0, r.0 + r.2 - 1)).abs(), candidate))
            })
            .min_by_key(|pair| pair.0)
            .map(|pair| pair.1)
    }
    pub fn change_appearance(&mut self, choice: Choice) {
        let old = self.active_colors();
        let p = &mut self.prefs;
        let a = &mut p.appearance;
        match choice {
            Choice::Mode(i @ 0..=2) => {
                let light = if i == 0 {
                    windows_light().unwrap_or(p.light)
                } else {
                    i == 1
                };
                p.switch_mode(i, light);
                self.scene = Vec::new();
                paint::release_studio_layers();
            }
            Choice::Tone(i) if i < design::ACCENTS => p.accent = i,
            Choice::Font(i) if i < FONTS.len() => a.font = i,
            Choice::Density(i) if i < DENSITY.len() && a.density != i => a.density = i,
            Choice::Radius(i) => {
                let Some(&radius) = p.radius_steps().get(i) else {
                    return;
                };
                let value = if p.skin().is_some_and(|s| s.radius == radius) {
                    0
                } else {
                    radius
                };
                if p.appearance.radius == value {
                    return;
                }
                p.appearance.radius = value;
            }
            _ => return,
        }
        self.settings_cache = None;
        if matches!(choice, Choice::Mode(_) | Choice::Tone(_)) {
            self.motion.start_theme(self.h, self.prefs.motion, old);
        }
        if choice.slider() {
            design::set_theme(&self.prefs);
        } else {
            self.theme();
            if self.edit_family != self.prefs.ui_family() {
                self.layout(true);
            }
        }
        self.dirty = true;
        // Persist a drag once on release, instead of rewriting the profile at each stop.
        if self.style_drag.is_none() {
            self.save();
        }
    }
    pub fn look_menu(&mut self, key: usize) {
        let a = &self.prefs.appearance;
        let (radii, selected_radius) = self.prefs.radius_labels();
        let radius_labels: Vec<_> = radii.iter().map(String::as_str).collect();
        let (labels, selected, choice): (&[&str], usize, fn(usize) -> Choice) = match key {
            43 => (&DENSITY, a.density, Choice::Density),
            44 => (&FONTS, a.font, Choice::Font),
            45 => (&radius_labels, selected_radius, Choice::Radius),
            9 => (&design::ACCENT_NAMES, self.prefs.accent, Choice::Tone),
            _ => return,
        };
        let names: Vec<_> = labels
            .iter()
            .enumerate()
            .map(|(i, label)| format!("{}{}", if i == selected { "✓  " } else { "     " }, label))
            .collect();
        let items: Vec<_> = names
            .iter()
            .enumerate()
            .map(|(i, s)| (s.as_str(), A::Look(choice(i))))
            .collect();
        if let A::Look(c) = actions::choose(self.h, &items) {
            self.change_appearance(c);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panel_height_fits_or_scrolls() {
        for width in [530, SPLIT - 1, SPLIT, 794] {
            for height in 300..1100 {
                let row = stride(width, height);
                let viewport = height - 98;
                if width >= SPLIT && viewport >= ROW * PANEL_ROWS as i32 {
                    assert!(row * PANEL_ROWS as i32 <= viewport);
                } else {
                    assert_eq!(row, ROW);
                }
            }
        }
    }

    #[test]
    fn accent_text_contrast_on_native_backgrounds() {
        fn luminance(rgb: u32) -> f64 {
            let channel = |shift: u32| {
                let c = ((rgb >> shift) & 255) as f64 / 255.;
                if c <= 0.04045 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * channel(16) + 0.7152 * channel(8) + 0.0722 * channel(0)
        }
        for light in [true, false] {
            for accent in 0..design::ACCENTS {
                let c = design::colors(&Prefs {
                    light,
                    accent,
                    ..Default::default()
                });
                for bg in [c.base, c.field] {
                    let (a, b) = (luminance(c.accent), luminance(bg));
                    assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5);
                }
            }
        }
    }

    #[test]
    fn overrides_round_trip_and_follow_manual_mode() {
        let mut p = Prefs::default();
        p.accent = 8;
        p.appearance.font = 2;
        p.appearance.radius = 16;
        p.appearance.density = 2;
        p.switch_mode(0, true);
        assert_eq!(p.mode_index(), Some(0));
        let mut copy: Prefs = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(p.appearance, copy.appearance);
        copy.switch_mode(2, false);
        assert!(!copy.sync_system_theme());
        assert!(!copy.light);
        assert_eq!(copy.accent, 8);
        assert_eq!(copy.ui_family(), "Tahoma");
        assert_eq!(copy.ui_radius(), 16);
        assert_eq!(copy.mode_index(), Some(2));
        assert_eq!(
            copy.sites.preferred(copy.light),
            COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK
        );
    }
    #[test]
    fn invalid_settings_recover_to_theme_defaults() {
        let mut a: Settings =
            serde_json::from_str(r#"{"radius":255,"font":22,"density":123}"#).unwrap();
        a.normalize();
        assert_eq!(a, Settings::default());
    }
}
