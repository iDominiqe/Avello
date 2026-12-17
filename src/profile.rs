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
    allowed(s)
        && url::Url::parse(s).is_ok_and(|u| u.username().is_empty() && u.password().is_none())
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
        if safe_url(&self.url) {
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
    pub dock: dock::Config,
    pub restore: bool,
    pub history: bool,
    pub engine: usize,
    pub zoom: i32,
    pub icons: bool,
    pub shortcuts: bool,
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
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            shield: Default::default(),
            passwords: true,
            forms: true,
            light: false,
            dock: Default::default(),
            restore: true,
            history: true,
            engine: 0,
            zoom: 10,
            icons: true,
            shortcuts: true,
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
        data.prefs.dock.validate();
        data.prefs.accent %= design::ACCENTS;
        data.prefs.wallpaper %= landscape::WALLPAPERS;
        data.prefs.engine %= ENGINES.len();
        data.prefs.zoom = data.prefs.zoom.clamp(5, 20);
        if !matches!(data.prefs.target_hz, 0 | 60 | 120 | 144 | 240) {
            data.prefs.target_hz = 0;
        }
        data.prefs.download_threads = data.prefs.valid_threads();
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
}
