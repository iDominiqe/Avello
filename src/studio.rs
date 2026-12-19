//! Personalization, site rail and named tab collections. Only the active look
//! lives in the existing profile fields so native theme controls still work.
use super::*;
use serde::{Deserialize, Serialize};
macro_rules! art {
    ($name:literal,$file:literal) => {
        (
            $name,
            include_bytes!(concat!("../assets/avello/", $file, ".jpg")),
            include_bytes!(concat!("../assets/avello/", $file, "-sm.jpg")),
        )
    };
}
pub const ART: [(&str, &[u8], &[u8]); 7] = [
    art!("Сумерки", "dusk"),
    art!("Олень", "stag"),
    art!("Бухта", "bay"),
    art!("Цветение", "blossom"),
    art!("Побережье", "coast"),
    art!("Полночь", "midnight"),
    art!("Сияние", "aurora"),
];
pub const FIRST: usize = themes::IMPORTED + 1;
pub const LAST: usize = FIRST + ART.len() - 1;
pub const CLOCKS: [&str; 4] = ["Классика", "Карточки", "Неделя", "Мир"];

#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
struct Look {
    palette: usize,
    accent: usize,
    wallpaper: usize,
    theme_id: String,
    dim: u8,
    blur: u8,
    clock: usize,
}
impl Default for Look {
    fn default() -> Self {
        Self {
            palette: 2,
            accent: 1,
            wallpaper: FIRST + 5,
            theme_id: String::new(),
            dim: 20,
            blur: 0,
            clock: 1,
        }
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Collection {
    name: String,
    tabs: Vec<Saved>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub rail: bool,
    pub pins: Vec<start::Tile>,
    pub game: bool,
    pub clock: usize,
    pub note: String,
    other: Look,
    sets: Vec<Collection>,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            rail: true,
            pins: start::defaults().into_iter().take(3).collect(),
            game: false,
            clock: 0,
            note: String::new(),
            other: Look::default(),
            sets: vec![],
        }
    }
}
fn clean(s: &str) -> String {
    s.trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(96)
        .collect()
}
impl Config {
    pub fn validate(&mut self) {
        self.pins.retain(start::valid);
        self.pins.truncate(start::MAX);
        self.clock %= CLOCKS.len();
        self.note = clean(&self.note);
        let l = &mut self.other;
        l.palette %= design::THEMES.len();
        l.accent %= design::ACCENTS;
        l.clock %= CLOCKS.len();
        l.dim = l.dim.min(75);
        l.blur = l.blur.min(24);
        if l.wallpaper > LAST || (l.wallpaper == themes::IMPORTED && !themes::valid_id(&l.theme_id))
        {
            l.wallpaper = 0
        }
        self.sets.truncate(20);
        for set in &mut self.sets {
            set.name = clean(&set.name);
            set.tabs
                .retain(|t| t.url.len() <= 4096 && profile::safe_url(&t.url));
            set.tabs.truncate(100);
        }
        self.sets
            .retain(|s| !s.tabs.is_empty() && !s.name.is_empty());
    }
}
fn swap(p: &mut Prefs) {
    use std::mem::swap;
    let l = &mut p.studio.other;
    swap(&mut p.palette, &mut l.palette);
    swap(&mut p.accent, &mut l.accent);
    swap(&mut p.wallpaper, &mut l.wallpaper);
    swap(&mut p.theme_id, &mut l.theme_id);
    swap(&mut p.dim_percent, &mut l.dim);
    swap(&mut p.blur_radius, &mut l.blur);
    swap(&mut p.studio.clock, &mut l.clock);
    p.light = design::THEMES[p.palette].6;
    p.studio.game = !p.studio.game;
}
#[derive(Default)]
pub struct State {
    pub open: Option<u64>,
    pub icons: start::Icons,
    pub drag: Option<(usize, i32, i32)>,
    pub page: usize,
    pub thumbs: Vec<Vec<u32>>,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cmd {
    Show,
    Close,
    Game,
    Mode(bool),
    Rail,
    Pin(usize),
    Fresh(usize),
    Menu(usize),
    Edit(usize),
    Remove(usize),
    Add,
    Tile(usize),
    Tab(usize),
    Next,
    Wall(usize),
    Accent(usize),
    Clock(usize),
    Note,
    Sets,
    Save,
    Set(usize),
    Restore(usize),
    Forget(usize),
}
use Cmd::*;

impl Collection {
    fn restore_missing(&self, tabs: &mut Vec<super::Tab>, next: &mut u64) -> Option<usize> {
        let first = tabs.len();
        for saved in &self.tabs {
            if profile::safe_url(&saved.url) && !tabs.iter().any(|t| t.url == saved.url) {
                *next += 1;
                let mut tab = saved.clone().tab(*next);
                tab.pinned = false;
                tabs.push(tab);
            }
        }
        (first < tabs.len()).then_some(first)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_sites_restore_lazily_once_with_zoom() {
        let saved = |s: &str| Saved {
            url: s.into(),
            zoom: 14,
            pinned: true,
            ..Default::default()
        };
        let mut tabs = vec![saved("https://example.org/").tab(1)];
        let mut next = 1;
        let group = Collection {
            name: "Example".into(),
            tabs: vec![
                saved("https://example.org/"),
                saved("https://example.net/"),
                saved("https://example.net/"),
                saved("file:///local"),
            ],
        };
        assert_eq!(group.restore_missing(&mut tabs, &mut next), Some(1));
        assert_eq!(group.restore_missing(&mut tabs, &mut next), None);
        assert_eq!((next, tabs.len(), tabs[1].zoom), (2, 2, 14));
        assert!(tabs[0].pinned && !tabs[1].pinned && tabs[1].web.is_none());
    }
    #[test]
    fn both_looks_survive_restart_without_changing_performance() {
        let mut p = Prefs::default();
        let gaming = p.gaming;
        p.wallpaper = start::CUSTOM;
        p.blur_radius = 7;
        p.studio.clock = 3;
        swap(&mut p);
        assert_eq!(p.studio.clock, 1);
        p.wallpaper = LAST;
        p.accent = 5;
        let mut p: Prefs = serde_json::from_slice(&serde_json::to_vec(&p).unwrap()).unwrap();
        p.studio.validate();
        swap(&mut p);
        assert_eq!(
            (p.wallpaper, p.blur_radius, p.studio.clock),
            (start::CUSTOM, 7, 3)
        );
        swap(&mut p);
        assert_eq!((p.wallpaper, p.accent, p.gaming), (LAST, 5, gaming));
    }
    #[test]
    fn malformed_collections_and_unsafe_links_are_discarded() {
        let mut p:Prefs=serde_json::from_str(r#"{"studio":{"pins":[{"title":"bad","url":"file:///local"}],"clock":99,"other":{"wallpaper":500},"sets":[{"name":"Test","tabs":[{"url":"https://user:secret@example.com/","title":"","pinned":false,"zoom":10}]}]}}"#).unwrap();
        p.studio.validate();
        assert!(p.studio.pins.is_empty() && p.studio.sets.is_empty());
        swap(&mut p);
        assert_eq!(p.wallpaper, 0);
        assert!(p.studio.other.clock < CLOCKS.len());
    }
    #[test]
    fn embedded_art_decodes_offline() {
        for (index, (label, full, thumb)) in ART.iter().enumerate() {
            assert_eq!(start::name(index + FIRST), *label);
            for pic in [full, thumb] {
                let pixels = start::embedded(pic, 144, 81).unwrap();
                assert_eq!(pixels.len(), 144 * 81);
                assert!(pixels.iter().any(|c| *c != pixels[0]));
            }
        }
    }
}

impl Browser {
    pub fn in_studio(&self) -> bool {
        self.studio.open == Some(self.current().id)
            && self.current().url.is_empty()
            && self.current().web.is_none()
    }
    pub fn rail_slots(&self) -> usize {
        ((self.hgt - 374) / 42).max(1) as usize
    }
    fn pin_site(&mut self, t: start::Tile) {
        let pins = &mut self.prefs.studio.pins;
        if !start::valid(&t) {
            return;
        }
        if pins.iter().any(|p| p.url == t.url) {
            return self.notify("Сайт уже на панели");
        }
        if pins.len() >= start::MAX {
            return self.notify("На панели уже 48 сайтов");
        }
        pins.push(t);
        self.studio.page = (pins.len() - 1) / self.rail_slots();
        self.prefs.studio.rail = true;
        self.studio.icons.reset();
    }
    pub fn studio_action(&mut self, cmd: Cmd) {
        let before = self.active_colors();
        let cfg = &self.prefs.studio;
        match cmd {
            Show => {
                self.launching = false;
                if !self.current().url.is_empty() || self.current().web.is_some() {
                    if let Some(i) = self.tabs.iter().position(|t| {
                        t.url.is_empty()
                            && t.web.is_none()
                            && !t.pinned
                            && Some(t.id) != self.focus.tab
                    }) {
                        self.activate(i)
                    } else {
                        self.new_tab()
                    }
                }
                self.home_input = false;
                self.focus.tab = None;
                self.studio.open = Some(self.current().id);
                unsafe {
                    SetFocus(self.h);
                }
                if self.studio.thumbs.is_empty() {
                    self.studio.thumbs = ART
                        .iter()
                        .map(|a| start::embedded(a.2, 144, 81).unwrap_or_default())
                        .collect()
                }
            }
            Close => self.studio.open = None,
            Mode(value) if value == cfg.game => return,
            Mode(_) | Game => {
                swap(&mut self.prefs);
                self.scene.clear();
                self.notify(if self.prefs.studio.game {
                    "Оформление Game"
                } else {
                    "Обычное оформление"
                });
            }
            Rail => self.prefs.studio.rail = !cfg.rail,
            Wall(n) if n == 0 || (FIRST..=LAST).contains(&n) => {
                self.prefs.wallpaper = n;
                self.scene.clear();
            }
            Accent(n) if n < design::ACCENTS => self.prefs.accent = n,
            Clock(n) if n < CLOCKS.len() => self.prefs.studio.clock = n,
            Note => {
                if let Some(note) = extensions::prompt_text(
                    self.h,
                    &self.prefs,
                    "Заметка на новой вкладке · очистите для удаления",
                    &cfg.note,
                ) {
                    self.prefs.studio.note = clean(&note)
                }
            }
            Pin(i) | Fresh(i) => {
                let Some(t) = cfg.pins.get(i) else { return };
                let url = t.url.clone();
                if cmd == Pin(i) {
                    if let Some(j) = self.tabs.iter().position(|t| t.url == url) {
                        return self.activate(j);
                    }
                }
                if cmd == Fresh(i)
                    || !self.current().url.is_empty()
                    || self.in_focus()
                    || self.in_studio()
                {
                    self.new_tab()
                }
                return self.navigate(url);
            }
            Menu(i) => {
                let Some(t) = cfg.pins.get(i) else { return };
                let a = actions::choose(
                    self.h,
                    &[
                        (&t.title, A::None),
                        ("Открыть в новой вкладке", A::Studio(Fresh(i))),
                        ("Изменить…", A::Studio(Edit(i))),
                        ("Убрать с панели", A::Studio(Remove(i))),
                    ],
                );
                return self.act(a);
            }
            Add | Edit(_) => {
                let initial = if let Edit(i) = cmd {
                    cfg.pins.get(i)
                } else {
                    None
                };
                let active = allowed(&self.site_tab().url).then_some(self.site_tab().url.as_str());
                let Some(t) = extensions::prompt_tile(self.h, &self.prefs, initial, active) else {
                    return;
                };
                if let Edit(i) = cmd {
                    if cfg
                        .pins
                        .iter()
                        .enumerate()
                        .any(|(j, p)| i != j && p.url == t.url)
                    {
                        return self.notify("Сайт уже на панели");
                    }
                    if let Some(p) = self.prefs.studio.pins.get_mut(i) {
                        *p = t;
                        self.studio.icons.reset()
                    }
                } else {
                    self.pin_site(t)
                }
            }
            Remove(i) if i < cfg.pins.len() => {
                self.prefs.studio.pins.remove(i);
                self.studio.icons.reset()
            }
            Tile(i) => {
                if let Some(t) = self.prefs.tiles.get(i).cloned() {
                    self.pin_site(t)
                }
            }
            Tab(i) => {
                if let Some(t) = self.tabs.get(i).and_then(|t| start::tile("", &t.url)) {
                    self.pin_site(t)
                }
            }
            Next => {
                self.studio.page =
                    (self.studio.page + 1) % cfg.pins.len().div_ceil(self.rail_slots()).max(1)
            }
            Sets => {
                let names: Vec<_> = cfg
                    .sets
                    .iter()
                    .map(|s| format!("{}  ·  {}", s.name, s.tabs.len()))
                    .collect();
                let mut items = vec![
                    ("Сохранить открытые сайты…", A::Studio(Save)),
                    ("", A::None),
                ];
                items.extend(
                    names
                        .iter()
                        .enumerate()
                        .map(|(i, n)| (n.as_str(), A::Studio(Set(i)))),
                );
                let a = actions::choose(self.h, &items);
                return self.act(a);
            }
            Save => {
                let mut tabs = vec![];
                for t in &self.tabs {
                    if profile::safe_url(&t.url)
                        && t.url.len() <= 4096
                        && !tabs.iter().any(|s: &Saved| s.url == t.url)
                    {
                        let mut s = Saved::of(t);
                        s.pinned = false;
                        tabs.push(s);
                    }
                }
                if tabs.is_empty() {
                    return self.notify("Сначала откройте сайт");
                }
                if tabs.len() > 100 || cfg.sets.len() >= 20 {
                    return self.notify("До 20 наборов по 100 сайтов");
                }
                let Some(name) =
                    extensions::prompt_text(self.h, &self.prefs, "Название набора вкладок", "")
                else {
                    return;
                };
                let name = clean(&name);
                if name.is_empty() {
                    return;
                }
                if cfg.sets.iter().any(|s| s.name == name) {
                    return self.notify("Такой набор уже есть");
                }
                self.prefs.studio.sets.push(Collection { name, tabs });
                self.notify("Набор сохранён")
            }
            Set(i) if i < cfg.sets.len() => {
                let a = actions::choose(
                    self.h,
                    &[
                        (&cfg.sets[i].name, A::None),
                        ("Открыть недостающие сайты", A::Studio(Restore(i))),
                        ("Удалить набор…", A::Studio(Forget(i))),
                    ],
                );
                return self.act(a);
            }
            Restore(i) if i < cfg.sets.len() => {
                let Some(first) = cfg.sets[i].restore_missing(&mut self.tabs, &mut self.next)
                else {
                    return self.notify("Все сайты уже открыты");
                };
                self.activate(first)
            }
            Forget(i) if i < cfg.sets.len() => {
                if unsafe {
                    MessageBoxW(
                        self.h,
                        wide("Удалить набор? Открытые вкладки сохранятся.").as_ptr(),
                        wide(&cfg.sets[i].name).as_ptr(),
                        MB_YESNO | MB_DEFBUTTON2 | MB_ICONQUESTION,
                    )
                } != IDYES
                {
                    return;
                }
                self.prefs.studio.sets.remove(i);
            }
            _ => return,
        }
        if matches!(cmd, Mode(_) | Game | Accent(_)) {
            self.theme();
            self.motion.start_theme(self.h, self.prefs.motion, before);
        }
        self.layout(true);
        self.dirty = true;
        self.save();
        self.redraw();
    }
}
