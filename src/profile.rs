use super::*;
use serde::{Deserialize, Serialize};
use std::fs;
#[derive(Serialize, Deserialize, Default, Clone, Debug)]
#[serde(default)]
pub struct Saved {
    pub title: String,
    pub url: String,
    pub pinned: bool,
    pub zoom: i32,
}
fn safe_url(s: &str) -> bool {
    pages::Page::parse(s).is_some()
        || (allowed(s)
            && url::Url::parse(s).is_ok_and(|u| u.username().is_empty() && u.password().is_none()))
}
impl Saved {
    pub fn of(t: &Tab) -> Self {
        if !safe_url(&t.url) {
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
        if let Some(page) = pages::Page::parse(&self.url) {
            tab.title = page.title().into();
            tab.url = page.url().into();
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
#[derive(Serialize, Deserialize, Clone)]
#[serde(default)]
pub struct Prefs {
    pub shield: shield::Config,
    pub passwords: bool,
    pub forms: bool,
    pub light: bool,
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
    pub exceptions: Vec<String>,
    pub sleep_minutes: u64,
    pub accent: usize,
    pub motion: bool,
    pub glass: bool,
    pub wallpaper: usize,
    pub auto_update: bool,
    pub target_hz: u32,
    pub download_threads: usize,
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
    }
    pub fn reset_performance(&mut self) {
        self.mode = policy::Mode::Balanced;
        self.saver = true;
        self.sleep_minutes = 5;
        self.gaming = false;
        self.cpu_count = 0;
        self.ram_gb = 0;
        self.target_hz = 0;
        self.download_threads = 6;
    }
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            shield: Default::default(),
            passwords: true,
            forms: true,
            light: false,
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
            exceptions: vec![],
            sleep_minutes: 5,
            accent: 0,
            motion: true,
            glass: true,
            wallpaper: 0,
            auto_update: true,
            target_hz: 0,
            download_threads: 6,
        }
    }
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
}
impl Profile {
    pub fn load() -> Self {
        let f = path().join("profile.json");
        let mut data: Self = fs::read(&f)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_else(|| {
                if f.exists() {
                    let _ = fs::copy(&f, path().join("profile.invalid.json"));
                }
                Self::default()
            });
        data.prefs.accent %= design::ACCENTS;
        if data.prefs.wallpaper > start::CUSTOM {
            data.prefs.wallpaper = 0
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
        data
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
    use std::io::Write;
    let dest = path().join(file);
    let temp = dest.with_extension("tmp");
    let mut out = fs::File::create(&temp)?;
    out.write_all(&serde_json::to_vec(value)?)?;
    out.sync_all()?;
    drop(out);
    fs::rename(temp, dest)
}
impl Browser {
    pub fn save(&mut self) {
        if !self.dirty {
            return;
        }
        let snapshot = Profile {
            prefs: self.prefs.clone(),
            history: self.history.clone(),
            active: if self.prefs.restore { self.active } else { 0 },
            tabs: self
                .tabs
                .iter()
                .filter(|t| self.prefs.restore || t.pinned)
                .map(Saved::of)
                .collect(),
        };
        if write_json("profile.json", &snapshot).is_ok() {
            self.dirty = false
        } else {
            self.notify("Ошибка сохранения профиля");
            self.redraw()
        }
    }
    pub fn remember(&mut self, j: usize) {
        if self.prefs.history && safe_url(&self.tabs[j].url) {
            let t = &self.tabs[j];
            self.history.retain(|(_, s)| s != &t.url);
            self.history.insert(0, (t.title.clone(), t.url.clone()));
            self.history.truncate(500);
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
    fn legacy_sidebar_preferences_are_ignored_but_other_preferences_remain() {
        let prefs: Prefs = serde_json::from_str(
            r#"{"dock":{"hidden":false,"vertical":true,"width":420},"glass":false}"#,
        )
        .unwrap();
        assert!(!prefs.glass);
        assert!(serde_json::to_value(&prefs).unwrap().get("dock").is_none());
    }

    #[test]
    fn native_page_tabs_restore_without_webview_urls() {
        let mut source = Tab::blank(7);
        source.url = "avello://settings".into();
        source.title = "Не доверять сохранённому заголовку".into();
        let saved = Saved::of(&source);
        let restored = saved.tab(7);

        assert_eq!(restored.url, "avello://settings");
        assert_eq!(restored.title, "Настройки");
        assert!(restored.web.is_none());
        assert!(Saved::of(&restored).url == "avello://settings");
        assert!(Saved::of(&Tab {
            url: "avello://settings?external=true".into(),
            ..Tab::blank(8)
        })
        .url
        .is_empty());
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
        modified.sleep_minutes = 30;
        modified.reset_performance();
        let defaults = Prefs::default();
        assert_eq!(modified.mode, defaults.mode);
        assert_eq!(modified.saver, defaults.saver);
        assert_eq!(modified.gaming, defaults.gaming);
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
