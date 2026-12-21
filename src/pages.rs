//! Internal pages are native tabs. No privileged URL is handed to WebView2.
use super::*;

pub const PAGES: [(&str, &str, &str); 13] = [
    ("", "", ""),
    ("avello://bookmarks", "Закладки", "\u{e734}"),
    ("avello://history", "История", "\u{e81c}"),
    ("avello://tabs", "Все вкладки", "\u{e8f1}"),
    ("avello://downloads", "Загрузки", "\u{e896}"),
    ("avello://settings", "Настройки", "\u{e713}"),
    ("avello://performance", "Диспетчер задач", "\u{e9d9}"),
    ("avello://shield", "Avello Shield", "\u{e72e}"),
    ("avello://passwords", "Пароли и формы", "\u{e8d7}"),
    ("avello://extensions", "Расширения", "\u{e74c}"),
    ("avello://profiles", "Профили", "\u{e77b}"),
    ("avello://updates", "Обновления", "\u{e895}"),
    ("avello://about", "О браузере", "\u{e946}"),
];
pub type Rows = Arc<[(usize, &'static str, String)]>;
pub const DOWNLOADS: u8 = 4;
pub const LIBRARY: [u8; 4] = [1, 2, DOWNLOADS, 3];
pub const TOOLS: [u8; 7] = [6, 7, 8, 9, 10, 11, 12];
pub const NAV_GAP: i32 = 8;
pub fn nav_step(height: i32) -> i32 {
    let rows = LIBRARY.len() + GROUPS.len() + TOOLS.len();
    ((height - 40 - 2 * NAV_GAP) / rows as i32).clamp(18, 44)
}
pub const GROUPS: [(&str, &str, &[usize]); 5] = [
    ("Основные", "\u{e80f}", &[52, 1, 2, 3, 16, 30, 42, 27, 28]),
    (
        "Внешний вид",
        "\u{e790}",
        &[40, 51, 0, 41, 9, 43, 44, 45, 10, 11, 46, 47, 48, 5, 22, 29],
    ),
    ("Новая вкладка", "\u{e710}", &[4, 31, 34]),
    (
        "Производительность",
        "\u{e9d9}",
        &[6, 49, 50, 13, 15, 32, 33, 35, 39, 14],
    ),
    ("Приватность", "\u{e72e}", &[7, 8, 38, 24, 25, 26]),
];
pub fn route(url: &str) -> u8 {
    let input = url.trim().trim_end_matches('/');
    PAGES
        .iter()
        .position(|p| p.0.eq_ignore_ascii_case(input))
        .unwrap_or(0) as u8
}
// Reuse the active utility tab first, even for sessions restored from older versions.
fn utility_index(tabs: &[Tab], active: usize) -> Option<usize> {
    let native = |t: &Tab| t.web.is_none() && route(&t.url) != 0;
    if tabs.get(active).is_some_and(native) {
        Some(active)
    } else {
        tabs.iter().position(native)
    }
}

pub struct Layout {
    pub page: R,
    pub content: R,
}
pub fn content(R(x, y, w, h): R) -> R {
    let width = (w - 48).clamp(320, 1030);
    let nav = if width < 800 { 200 } else { 236 };
    R(
        x + (w - width) / 2 + nav,
        y + 24,
        width - nav,
        (h - 48).max(1),
    )
}
impl Browser {
    pub fn geometry(&self) -> Layout {
        let mut page = R(6, 76, (self.w - 12).max(1), (self.hgt - 82).max(1));
        if self.has_password_offer() || self.has_update_banner() {
            page.1 += 44;
            page.3 = (page.3 - 44).max(1);
        }
        if self.has_find_bar() {
            page.1 += 38;
            page.3 = (page.3 - 38).max(1);
        }
        Layout {
            page,
            content: content(page),
        }
    }
    pub fn site_tab(&self) -> &Tab {
        let current = self.current();
        if current.web.is_some() {
            return current;
        }
        current
            .source_id
            .and_then(|id| self.tabs.iter().find(|t| t.id == id && t.web.is_some()))
            .unwrap_or(current)
    }
    pub fn open_page(&mut self, page: u8) {
        self.finish_startup();
        let Some(&(url, title, _)) = PAGES.get(page as usize).filter(|p| !p.0.is_empty()) else {
            return;
        };
        let site = self.site_tab();
        let source = site.web.is_some().then_some(site.id);
        let index = if let Some(i) = utility_index(&self.tabs, self.active) {
            let tab = &mut self.tabs[i];
            tab.source_id = source;
            tab.url = url.into();
            tab.title = title.into();
            i
        } else {
            self.next += 1;
            self.tabs.push(Tab {
                title: title.into(),
                url: url.into(),
                source_id: source,
                ..Tab::blank(self.next)
            });
            self.tabs.len() - 1
        };
        self.dirty = true;
        self.launching = false;
        self.activate(index);
        self.redraw();
    }
    pub fn enter_page(&mut self, page: u8) {
        self.internal_page = page;
        self.scroll = Default::default();
        self.offset = 0;
        self.passwords.revealed = None;
        if matches!(page, 1 | 2 | 3 | 4 | 5 | 8) {
            let text = match page {
                1..=3 => self.link_search.query(page),
                4 => &self.transfers.query,
                5 => &self.settings_query,
                _ => &self.passwords.query,
            };
            unsafe {
                let h = self.passwords.search_edit;
                let cue = match page {
                    1 => "Поиск закладок",
                    2 => "Поиск по истории",
                    3 => "Поиск по вкладкам",
                    4 => "Поиск по имени файла",
                    5 => "Поиск по всем настройкам",
                    _ => "Поиск паролей",
                };
                SendMessageW(h, EM_SETCUEBANNER, 1, i18n::wide_tr(cue).as_ptr() as isize);
                SetWindowTextW(h, wide(text).as_ptr());
            }
        }
        match page {
            4 => self.tick_downloads(),
            6 => self.monitor.update(&self.tabs),
            9 if !self.extensions.synced => self.sync_extensions(),
            10 => self.refresh_profiles(),
            _ => {}
        }
    }
    pub fn list_top(&self) -> i32 {
        match self.internal_page {
            DOWNLOADS => 278,
            1|2|3|5|8 => 190,
            _ => 150,
        }
    }
    pub fn visible_rows(&self) -> usize {
        // The viewport starts at y=98 and reserves six pixels for the lower edge.
        ((self.geometry().content.3 + 92 - self.list_top()) / self.row_height()).max(1) as usize
    }
    pub fn row_height(&self) -> i32 {
        if self.internal_page == DOWNLOADS {
            68
        } else if self.appearance_open() {
            let area = self.geometry().content;
            appearance::stride(area.2,area.3)
        } else if self.internal_page == 5 && self.geometry().content.3 >= 550 {
            [72, 64, 44][self.prefs.appearance.density]
        } else if self.internal_page == 5 {
            44
        } else {
            [56,50,44][self.prefs.appearance.density]
        }
    }
    pub fn settings_rows(&mut self) -> Rows {
        if let Some(rows)=&self.settings_cache {return Arc::clone(rows);}
        let rows:Rows=self.build_settings_rows().into();
        self.settings_cache=Some(Arc::clone(&rows));
        rows
    }
    fn build_settings_rows(&self) -> Vec<(usize, &'static str, String)> {
        let items = self.options();
        let query = self.settings_query.trim().to_lowercase();
        let mut rows = Vec::new();
        for (group, (section, _, keys)) in GROUPS.iter().enumerate() {
            if query.is_empty() && group != self.settings_group {
                continue;
            }
            for &key in *keys {
                let Some((_, label, value)) = items.iter().find(|entry| entry.0 == key) else {
                    continue;
                };
                let alias = match key {
                    0 => "авто windows тема темы палитра белая светлая тёмная темная light dark",
                    38 => "блокировка рекламы трекеры cookies ютуб youtube совместимость защита сайтов",
                    32 => "cpu ядра",
                    33 => "ram озу оперативная память",
                    41 => "сайт как в avello цвет системное тёмное темное светлое",
                    29 => "fps герц",
                    51 => "редактор тем конструктор цвета палитра обои студия studio",
                    52 => "язык русский english deutsch español français language sprache idioma langue",
                    6 => "турбо игровой экономия баланс",
                    49 => "турбо ускорение dns preload prefetch соединение",
                    50 => "скачивание скорость сеть турбо",
                    30 => "скачивание",
                    42 => "видео картинка в картинке media picture in picture pip окно",
                    _ => "",
                };
                if query.is_empty()
                    || format!(
                        "{section} {label} {value} {alias} {} {} {} {} {}",
                        hint(key),
                        i18n::tr(section),
                        i18n::tr(label),
                        i18n::tr(&value),
                        i18n::tr(hint(key)),
                    )
                    .to_lowercase()
                    .contains(&query)
                {
                    rows.push((key, *label, value.clone()));
                }
            }
        }
        rows
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn navigation_covers_every_page_and_fits_small_windows() {
        let mut links = LIBRARY.to_vec();
        links.push(5); // Settings categories share a single route.
        links.extend(TOOLS);
        links.sort_unstable();
        assert_eq!(links, (1..PAGES.len() as u8).collect::<Vec<_>>());
        assert_eq!(route("avello://downloads"), DOWNLOADS);
        for h in [390, 410, 550, 910] {
            let count = (LIBRARY.len() + GROUPS.len() + TOOLS.len()) as i32;
            assert!(40 + 2 * NAV_GAP + nav_step(h) * count <= h);
        }
    }
    #[test]
    fn shared_utility_tab_preserves_web_tabs() {
        let mut tabs = vec![Tab::blank(1), Tab::blank(2), Tab::blank(3)];
        tabs[0].url = "https://example.org/".into();
        assert_eq!(utility_index(&tabs, 0), None);
        tabs[1].url = PAGES[5].0.into();
        for p in &PAGES[1..] {
            assert_eq!(utility_index(&tabs, 0), Some(1));
            tabs[1].url = p.0.into();
        }
        tabs[2].url = PAGES[8].0.into();
        assert_eq!(utility_index(&tabs, 2), Some(2));
    }
    #[test]
    fn only_internal_addresses() {
        for (i, (url, _, _)) in PAGES.iter().enumerate().skip(1) {
            assert_eq!(route(url), i as u8);
            assert!(!navigable(url));
            assert_eq!(resolve(url, 0), *url);
        }
        assert_eq!(route("avello://settings.evil"), 0);
        assert_eq!(route("https://example.com/avello://settings"), 0);
    }
    #[test]
    fn categories_cover_all_retained_settings_once() {
        let mut ids = GROUPS
            .iter()
            .flat_map(|g| g.2.iter().copied())
            .collect::<Vec<_>>();
        ids.sort_unstable();
        assert_eq!(
            ids,
            (0..53)
                .filter(|i| !matches!(i, 12 | 17..=21 | 23 | 36 | 37))
                .collect::<Vec<_>>()
        );
    }
    #[test]
    fn native_tabs_round_trip_without_webview() {
        for &(url, title, _) in PAGES.iter().skip(1) {
            let mut t = Tab::blank(1);
            t.url = url.into();
            t.source_id = Some(55);
            let restored = Saved::of(&t).tab(2);
            assert_eq!(restored.title, title);
            assert_eq!(restored.url, url);
            assert!(restored.web.is_none() && restored.source_id.is_none());
        }
    }
    #[test]
    fn old_sidebar_preferences_only_keep_previews() {
        let prefs: Prefs = serde_json::from_str(
            r#"{"dock":{"hidden":false,"vertical":true,"preview":true},"engine":1}"#,
        )
        .unwrap();
        assert!(prefs.preview);
        assert_eq!(prefs.engine, 1);
        let saved = serde_json::to_value(&prefs).unwrap();
        assert!(saved.get("dock").is_none());
        assert_eq!(saved["preview"], true);
        assert!(!Prefs::default().preview);
    }
    #[test]
    fn layout_inside_page() {
        for w in [778, 1024, 1920, 3840] {
            let r = content(R(6, 76, w, 458));
            assert!(r.0 >= 206 && r.2 >= 500 && r.0 + r.2 <= 6 + w && r.1 + r.3 <= 534);
        }
    }
}

pub fn hint(key: usize) -> &'static str {
    match key {
        43 => "Интервалы между пунктами настроек и ярлыками",
        44 => "Надписи и поля ввода браузера",
        45 => "Радиус углов карточек и кнопок",
        46 => "Выделять активное поле более толстой рамкой",
        47 => "Разделять пункты настроек тонкими линиями",
        48 => "Уменьшить значки и отступы в списке разделов",
        42 => "Показывать играющее видео поверх окон · Ctrl+Shift+M",
        41 => "Сайты с автоматической темой учитывают этот выбор",
        40 => "Примерка, установка и обновление с GitHub",
        51 => "Создание тем, палитры цветов, макетов и экспорт .json",
        52 => "Выбор языка интерфейса браузера",
        0 => "Avello Dark или Avello Light без эффектов",
        1 => "Открывать вкладки предыдущего сеанса при запуске",
        2 => "Используется для запросов из адресной строки",
        3 => "Начальный размер текста и изображений на сайтах",
        4 => "Показывать быстрые ссылки на стартовой странице",
        5 => "Значки сайтов во вкладках и на стартовой странице",
        6 => "Экономия, баланс, турбо или игровой режим",
        49 => "По наведению · «Баланс» и «Турбо» без лимита трафика",
        50 => "Временно снижать скорость многопоточных скачиваний",
        7 => "Сохранять посещённые страницы в этом профиле",
        8 => "Удалить список посещений, сохранив закладки",
        9 => "Цвет активной вкладки, кнопок и переключателей",
        10 => "Плавные переходы при наведении и смене вкладок",
        11 => "Полупрозрачные элементы интерфейса",
        13 => "Время ожидания перед приостановкой фоновых страниц",
        14 => "Вернуть стандартные параметры производительности",
        15 => "Сайты, которые всегда остаются активными",
        16 => "Отправлять запросы Google во время набора текста",
        22 => "Показывать миниатюры при наведении на вкладку",
        24 => "Автозаполнение и сохранённые учётные записи",
        25 => "Установка и управление дополнениями",
        26 => "Отдельные сеансы и данные браузера",
        27 => "Автоматически проверять новые версии Avello",
        28 => "Текущая версия и проверка обновлений",
        29 => "Частота обновления анимаций интерфейса",
        30 => "Параллельные части файла на совместимых серверах",
        31 => "Изменить адреса и порядок быстрых ссылок",
        32 => "Количество доступных браузеру логических процессоров",
        33 => "Ограничение памяти для процессов браузера",
        34 => "Показывать нагрузку на стартовой странице",
        35 => "Снижать фоновую активность во время игры",
        38 => "Реклама, трекеры и совместимость с отдельными сайтами",
        39 => "Состояние вкладок и использование ресурсов",
        _ => "",
    }
}

#[derive(Default)]
pub struct Scroll {
    pub start: Option<Instant>,
    from: f32,
    pub target: f32,
    duration_ms: f32,
}
impl Scroll {
    pub fn position(&self) -> f32 {
        if self.start.is_none() { return self.target; }
        let t = design::progress_ms(self.start, self.duration_ms);
        self.from + (self.target - self.from) * t
    }
    pub fn finish_if_due(&mut self) {
        if self.start.is_some_and(|t| t.elapsed().as_secs_f32() * 1000. >= self.duration_ms) {
            self.start = None;
        }
    }
    pub fn wheel(&mut self, delta: i32, limit: usize, animate: bool) -> bool {
        let max = limit as f32;
        let now = self.position().clamp(0., max);
        let change = delta as f32 / 40.;
        let target = self.target.clamp(0., max);
        // A reversal takes effect where the list is now, not at the end
        // of the previous gesture. Extra input at an edge must not restart it.
        let base = if (target - now) * change < 0. { now } else { target };
        let next = (base + change).clamp(0., max);
        if self.target == next && (animate || self.start.is_none()) { return false; }
        self.target = next;
        self.from = now;
        self.duration_ms = if delta.unsigned_abs() < 120 { 72. } else { 150. };
        self.start = (animate && (now - self.target).abs() > 0.001).then(Instant::now);
        true
    }
}

#[test]
fn precision_wheel_stops_at_edges_and_reverses_without_jumping() {
    let mut s = Scroll::default();
    assert!(!s.wheel(-15, 10, true));
    assert!(s.wheel(120, 3, true));
    let initial = s.start;
    assert!(!s.wheel(12, 3, true));
    assert_eq!(s.start, initial);
    s.start = Some(Instant::now() - std::time::Duration::from_millis(60));
    assert!(s.wheel(-20, 3, true));
    assert!((s.from - s.target - 0.5).abs() < 0.001);
    assert!(s.duration_ms < 100.);
    s.start = Some(Instant::now() - std::time::Duration::from_millis(100));
    s.finish_if_due();
    assert!(s.start.is_none());
    assert_eq!(s.position(), s.target);
    assert!(s.wheel(-20, 1, false));
    assert_eq!(s.position(), 0.5);
}
#[test]
fn precise_wheel_and_limits() {
    let mut s = Scroll::default();
    s.wheel(10, 9, false);
    assert_eq!(s.position(), 0.25);
    s.wheel(120, 9, false);
    assert_eq!(s.position(), 3.25);
    s.wheel(1000, 9, false);
    assert_eq!(s.position(), 9.);
    s.wheel(-120, 9, true);
    assert_eq!(s.target, 6.);
    s.wheel(-120, 0, true);
    assert_eq!(s.position(), 0.);
}
