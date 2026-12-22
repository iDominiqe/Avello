use super::*;
use serde::{Deserialize, Serialize};
use std::fs;
mod recovery;
pub use recovery::Recovery;
pub const CLOSED_LIMIT: usize = 25;

// Old profiles wrote site_scheme=0 even when the user never selected Light.
// A distinct field lets those profiles follow Avello on upgrade and preserves
// explicit overrides selected in the new menu on subsequent restarts.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SiteAppearance {
    #[default]
    Browser,
    Light,
    Dark,
    System,
}
impl SiteAppearance {
    pub fn label(self) -> &'static str {
        match self {
            Self::Browser => "Как в Avello",
            Self::Light => "Светлое",
            Self::Dark => "Тёмное",
            Self::System => "Как в Windows",
        }
    }
    pub fn preferred(self, light:bool) -> COREWEBVIEW2_PREFERRED_COLOR_SCHEME {
        match self {
            Self::Browser if light => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
            Self::Browser | Self::Dark => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
            Self::Light => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
            Self::System => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
        }
    }
}
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Saved {
    pub title: String,
    pub url: String,
    pub pinned: bool,
    pub zoom: i32,
}
fn safe_url(s: &str) -> bool {
    allowed(s)
        && url::Url::parse(s).is_ok_and(|u| u.username().is_empty() && u.password().is_none())
}
impl Saved {
    pub fn of(t: &Tab) -> Self {
        if !safe_url(&t.url) && pages::route(&t.url)==0 {
            return Self {
                pinned: t.pinned,
                ..Default::default()
            };
        }
        Self {
            title: t.title.clone(),
            url: t.url.clone(),
            pinned: t.pinned,
            zoom: t.zoom,
        }
    }
    pub fn tab(self, id: u64) -> Tab {
        let mut tab = Tab::blank(id);
        tab.pinned = self.pinned;
        if pages::route(&self.url)!=0 {
            let (url,title,_)=pages::PAGES[pages::route(&self.url) as usize];
            tab.title=title.into();tab.url=url.into();
        } else if safe_url(&self.url) {
            tab.title = if self.title.is_empty() {
                self.url.clone()
            } else {
                self.title
            };
            tab.url = self.url;
            if (3..=30).contains(&self.zoom) {
                tab.zoom = self.zoom;
            }
        }
        tab
    }
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct SitePerm {
    pub origin: String,
    pub kind: String,
    pub allow: bool,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Prefs {
    pub shield: shield::Config,
    pub passwords: bool,
    pub forms: bool,
    pub light: bool,
    pub palette: usize,
    pub sites: SiteAppearance,
    pub appearance: appearance::Settings,
    #[serde(alias="dock",deserialize_with="read_preview")]
    pub preview: bool,
    pub auto_pip: bool,
    pub restore: bool,
    pub history: bool,
    pub engine: usize,
    pub zoom: i32,
    pub icons: bool,
    pub shortcuts: bool,
    pub dim_percent: u8,
    pub blur_radius: u8,
    pub resource_widget: bool,
    pub gaming: bool,
    pub tiles: Vec<start::Tile>,
    pub cpu_count: usize,
    pub ram_gb: usize,
    pub saver: bool,
    pub google_tips: bool,
    pub mode: policy::Mode,
    pub preload: turbo::Preload,
    pub page_priority: bool,
    pub exceptions: Vec<String>,
    pub sleep_minutes: u64,
    pub accent: usize,
    pub motion: bool,
    pub glass: bool,
    pub wallpaper: usize,
    pub theme_id:String,
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub theme_choices: std::collections::BTreeMap<String, themes::ThemeChoices>,
    #[serde(skip)]
    pub applied:themes::Applied,
    pub auto_update: bool,
    pub target_hz: u32,
    pub download_threads: usize,
    pub parallel_downloads: usize,
    pub download_kib: usize,
    #[serde(default)]
    pub lang: i18n::Lang,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub site_perms: Vec<SitePerm>,
}
impl Prefs {
    pub fn valid_threads(&self) -> usize {
        match self.download_threads {
            1 | 4 | 6 | 8 => self.download_threads,
            _ => 6,
        }
    }
    pub fn delay(&self) -> u64 {
        match self.sleep_minutes {
            1 | 5 | 15 | 30 => self.sleep_minutes,
            _ => 5,
        }
    }
    pub fn migrate_mode(&mut self) {
        if !self.saver && self.mode == policy::Mode::Balanced {
            self.mode = policy::Mode::Fast;
        }
        self.saver = self.mode.saves_memory();
        self.sleep_minutes = self.delay();
        self.download_threads = self.valid_threads();
        if !downloads::PARALLEL.contains(&self.parallel_downloads) {
            self.parallel_downloads = 3;
        }
        if !downloads::RATES.contains(&self.download_kib) {
            self.download_kib = 0;
        }
    }
    pub fn reset_performance(&mut self) {
        self.mode = policy::Mode::Balanced;
        self.preload = turbo::Preload::Off;
        self.page_priority = false;
        self.saver = true;
        self.sleep_minutes = 5;
        self.gaming = false;
        self.cpu_count = 0;
        self.ram_gb = 0;
        self.target_hz = 0;
        self.download_threads = 6;
        self.parallel_downloads = 3;
        self.download_kib = 0;
    }
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            shield: Default::default(),
            passwords: true,
            forms: true,
            light: false,
            palette: 0,
            sites: SiteAppearance::Browser,
            appearance: Default::default(),
            preview: false,
            auto_pip: false,
            restore: true,
            history: true,
            engine: 0,
            zoom: 10,
            icons: true,
            shortcuts: true,
            dim_percent: 0,
            blur_radius: 0,
            resource_widget: false,
            gaming: false,
            tiles: start::defaults(),
            cpu_count: 0,
            ram_gb: 0,
            saver: true,
            google_tips: false,
            mode: Default::default(),
            preload: Default::default(),
            page_priority: false,
            exceptions: vec![],
            sleep_minutes: 5,
            accent: design::DEFAULT_ACCENT,
            motion: true,
            glass: false,
            wallpaper: start::PLAIN,
            applied: Default::default(),
            theme_id:String::new(),
            theme_choices: Default::default(),
            auto_update: true,
            target_hz: 0,
            download_threads: 6,
            parallel_downloads: 3,
            download_kib: 0,
            lang: i18n::Lang::Ru,
            site_perms: vec![],
        }
    }
}
fn read_preview<'de, D:serde::Deserializer<'de>>(d:D)->Result<bool,D::Error>{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Value { Current(bool), Legacy{ #[serde(default)] preview:bool } }
    Ok(match Value::deserialize(d)? {Value::Current(v)=>v,Value::Legacy{preview}=>preview})
}
pub const ENGINES: [(&str, &str); 3] = [
    ("Google", "https://www.google.com/search?"),
    ("DuckDuckGo", "https://duckduckgo.com/?"),
    ("Bing", "https://www.bing.com/search?"),
];
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Profile {
    pub prefs: Prefs,
    pub tabs: Vec<Saved>,
    pub active: usize,
    pub history: Links,
    pub closed: VecDeque<(Saved, usize)>,
}
impl Profile {
    fn normalize(&mut self) {
        let data = self;
        data.prefs.palette=design::theme_index(&data.prefs);
        data.prefs.light=design::THEMES[data.prefs.palette].6;
        if data.prefs.theme_id.is_empty() {
            data.prefs.palette = usize::from(data.prefs.light);
        }
        data.prefs.accent %= design::ACCENTS;
        data.prefs.appearance.normalize();
        if data.prefs.wallpaper != themes::IMPORTED || !themes::valid_id(&data.prefs.theme_id) {
            data.prefs.wallpaper = start::PLAIN;
        }
        data.prefs.dim_percent = data.prefs.dim_percent.min(75);
        data.prefs.blur_radius = data.prefs.blur_radius.min(24);
        data.prefs.tiles.retain(start::valid);
        data.prefs.tiles.truncate(start::MAX);
        if !limits::RAM.contains(&data.prefs.ram_gb) {
            data.prefs.ram_gb = 0
        }
        data.prefs.engine %= ENGINES.len();
        data.prefs.zoom = data.prefs.zoom.clamp(5, 20);
        if !matches!(data.prefs.target_hz, 0 | 60 | 120 | 144 | 240) {
            data.prefs.target_hz = 0;
        }
        data.prefs.download_threads = data.prefs.valid_threads();
        data.prefs.migrate_mode();
        data.history.retain(|(_, s)| safe_url(s));
        data.history.truncate(500);
        if !data.prefs.history || !data.prefs.restore {
            data.closed.clear();
        } else {
            data.closed.retain(|(t, _)| safe_url(&t.url) || pages::route(&t.url) != 0);
            while data.closed.len() > CLOSED_LIMIT {
                data.closed.pop_front();
            }
        }
    }
    pub fn restore(&mut self) -> (Vec<Tab>, usize) {
        let mut tabs: Vec<Tab> = std::mem::take(&mut self.tabs)
            .into_iter()
            .enumerate()
            .filter(|(_, t)| self.prefs.restore || t.pinned)
            .map(|(i, t)| t.tab(i as u64 + 1))
            .collect();
        if tabs.is_empty() {
            tabs.push(Tab::blank(1))
        }
        let id = tabs[self.active.min(tabs.len() - 1)].id;
        tabs.sort_by_key(|t| !t.pinned);
        let idx = tabs.iter().position(|t| t.id == id).unwrap_or(0);
        (tabs, idx)
    }
}
pub fn write_json(file: &str, value: &impl Serialize) -> std::io::Result<()> {
    write_atomic(&path(), file, &serde_json::to_vec(value)?)
}
pub(crate) fn write_atomic(dir: &std::path::Path, file: &str, bytes: &[u8]) -> std::io::Result<()> {
    write_temp(dir, file, bytes, true)
}
pub(crate) fn write_fast(dir: &std::path::Path, file: &str, bytes: &[u8]) -> std::io::Result<()> {
    write_temp(dir, file, bytes, false)
}
fn write_temp(dir: &std::path::Path, file: &str, bytes: &[u8], sync: bool) -> std::io::Result<()> {
    use std::io::Write;
    let dest = dir.join(file);
    let temp = dest.with_extension("tmp");
    let mut out = fs::File::create(&temp)?;
    out.write_all(bytes)?;
    if sync {
        out.sync_all()?;
    }
    drop(out);
    fs::rename(temp, dest)
}
impl Browser {
    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        if self.profiles.guest {
            self.dirty = false;
            return;
        }
        let snapshot = Profile {
            prefs: self.prefs.clone(),
            history: self.history.clone(),
            closed: if self.prefs.history && self.prefs.restore {
                self.closed.clone()
            } else {
                VecDeque::new()
            },
            active: if self.prefs.restore { self.active } else { 0 },
            tabs: self
                .tabs
                .iter()
                .filter(|t| self.prefs.restore || t.pinned)
                .map(Saved::of)
                .collect(),
        };
        match self.recovery.save(&snapshot) {
            Ok(()) => self.dirty = false,
            Err(msg) => {
                self.notify(msg);
                self.redraw()
            }
        }
    }
    pub fn remember(&mut self, j: usize) {
        if self.profiles.guest || self.profiles.incognito {
            return;
        }
        if self.prefs.history && safe_url(&self.tabs[j].url) {
            let t = &self.tabs[j];
            self.history.retain(|(_, s)| s != &t.url);
            self.history.insert(0, (t.title.clone(), t.url.clone()));
            self.history.truncate(500);
            self.link_search.invalidate(2);
        }
    }
}
pub fn reorder(tabs: &mut Vec<Tab>, active: &mut usize, from: usize, to: usize) {
    if from >= tabs.len() || to >= tabs.len() {
        return;
    }
    let selected = tabs[*active].id;
    let tab = tabs.remove(from);
    let boundary = tabs.iter().take_while(|t| t.pinned).count();
    let pos = if tab.pinned {
        to.min(boundary)
    } else {
        to.max(boundary)
    };
    tabs.insert(pos, tab);
    *active = tabs.iter().position(|t| t.id == selected).unwrap();
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn migrate_backgrounds_and_site_preference() {
        for wallpaper in [0, 1, 2, 3, 4, 5, 6, 7, 100] {
            for old_mode in 0..=2 {
                let mut p: Profile = serde_json::from_value(serde_json::json!({
                    "prefs": {"wallpaper":wallpaper, "palette":3, "site_scheme":old_mode,
                              "parallax":true, "video_path":"obsolete.mp4"}
                })).unwrap();
                p.normalize();
                assert_eq!(p.prefs.wallpaper, start::PLAIN);
                assert_eq!(p.prefs.palette, 0);
                assert_eq!(p.prefs.sites, SiteAppearance::Browser);
                let saved = serde_json::to_value(&p.prefs).unwrap();
                for obsolete in ["parallax", "video_path", "site_scheme"] {
                    assert!(saved.get(obsolete).is_none());
                }
            }
        }
        let mut p = Profile::default();
        p.prefs.theme_id = "a".repeat(64);
        p.prefs.wallpaper = themes::IMPORTED;
        p.prefs.palette = design::ROOM;
        p.normalize();
        assert_eq!(p.prefs.wallpaper, themes::IMPORTED);
        assert_eq!(p.prefs.palette, design::ROOM);
        assert!(p.prefs.light);
    }
    #[test]
    fn site_appearance_round_trip() {
        use SiteAppearance::{Browser, Dark, Light, System};
        let dark = COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK;
        let light = COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT;
        let auto = COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO;
        for (mode, on_dark, on_light) in [
            (Browser, dark, light), (Dark, dark, dark),
            (Light, light, light), (System, auto, auto),
        ] {
            let mut prefs = Prefs::default();
            prefs.sites = mode;
            let saved: Prefs = serde_json::from_slice(&serde_json::to_vec(&prefs).unwrap()).unwrap();
            assert_eq!(saved.sites.preferred(false), on_dark);
            assert_eq!(saved.sites.preferred(true), on_light);
        }
    }
    #[test]
    fn lazy_restore() {
        let mut p = Profile::default();
        p.tabs = vec![
            Saved {
                url: "https://example.org/".into(),
                zoom: 13,
                ..Default::default()
            },
            Saved {
                pinned: true,
                ..Default::default()
            },
        ];
        let mut copy: Profile = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        let (tabs, i) = copy.restore();
        assert_eq!(i, 1);
        assert!(tabs[0].pinned);
        assert_eq!(tabs[i].zoom, 13);
        assert!(tabs[i].web.is_none());
        p.prefs.restore = false;
        assert_eq!(p.restore().0.len(), 1)
    }
    #[test]
    fn credentials_and_local_files_are_not_restored() {
        for u in [
            "https://user:pass@example.org",
            "file:///test",
            "javascript:void(0)",
        ] {
            assert!(Saved {
                url: u.into(),
                ..Default::default()
            }
            .tab(1)
            .url
            .is_empty())
        }
    }
    #[test]
    fn pin_and_move_preserve_selection() {
        let mut tabs = vec![Tab::blank(1), Tab::blank(2), Tab::blank(3)];
        let mut active = 1;
        tabs[2].pinned = true;
        reorder(&mut tabs, &mut active, 2, 0);
        assert_eq!(active, 2);
        reorder(&mut tabs, &mut active, 2, 0);
        assert_eq!(tabs[0].id, 3);
        assert_eq!(active, 1);
    }
    #[test]
    fn mode_migration_and_restart_roundtrip() {
        // Legacy profile with saver=false and missing mode migrates to Turbo (Mode::Fast).
        let mut legacy: Profile = serde_json::from_str(r#"{"prefs":{"saver":false}}"#).unwrap();
        legacy.prefs.migrate_mode();
        assert_eq!(legacy.prefs.mode, policy::Mode::Fast);
        assert!(!legacy.prefs.saver);

        // Benchmark/new profile specifying only mode keeps saver synchronized.
        let mut eco: Profile =
            serde_json::from_str(r#"{"prefs":{"sleep_minutes":1,"mode":"Eco"}}"#).unwrap();
        eco.prefs.migrate_mode();
        assert_eq!(eco.prefs.mode, policy::Mode::Eco);
        assert!(eco.prefs.saver);
        assert_eq!(eco.prefs.delay(), 1);

        // "Turbo" alias and "Gaming" serialize/deserialize cleanly across restarts.
        let mut gaming: Profile =
            serde_json::from_str(r#"{"prefs":{"mode":"Gaming","gaming":true}}"#).unwrap();
        gaming.prefs.migrate_mode();
        assert_eq!(gaming.prefs.mode, policy::Mode::Gaming);
        assert!(gaming.prefs.saver);
        assert!(gaming.prefs.gaming);

        let turbo: Profile = serde_json::from_str(r#"{"prefs":{"mode":"Turbo"}}"#).unwrap();
        assert_eq!(turbo.prefs.mode, policy::Mode::Fast);

        // Reset restores all performance & limit fields to defaults cleanly.
        let mut modified = gaming.prefs.clone();
        modified.cpu_count = 2;
        modified.ram_gb = 4;
        modified.target_hz = 144;
        modified.download_threads = 8;
        modified.parallel_downloads = 6;
        modified.download_kib = 1024;
        modified.sleep_minutes = 30;
        modified.reset_performance();
        let defaults = Prefs::default();
        assert_eq!(modified.mode, defaults.mode);
        assert_eq!(modified.saver, defaults.saver);
        assert_eq!(modified.gaming, defaults.gaming);
        assert_eq!(modified.parallel_downloads, defaults.parallel_downloads);
        assert_eq!(modified.download_kib, defaults.download_kib);
        assert_eq!(
            (
                modified.cpu_count,
                modified.ram_gb,
                modified.sleep_minutes,
                modified.target_hz,
                modified.download_threads
            ),
            (
                defaults.cpu_count,
                defaults.ram_gb,
                defaults.sleep_minutes,
                defaults.target_hz,
                defaults.download_threads
            )
        );
    }
}
