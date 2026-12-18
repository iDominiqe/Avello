#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Settings,
    History,
    Downloads,
    Bookmarks,
    Extensions,
    Passwords,
    Performance,
    Shield,
    Profiles,
    Updates,
    Tabs,
    About,
}

impl Page {
    pub fn url(self) -> &'static str {
        match self {
            Self::Settings => "avello://settings",
            Self::History => "avello://history",
            Self::Downloads => "avello://downloads",
            Self::Bookmarks => "avello://bookmarks",
            Self::Extensions => "avello://extensions",
            Self::Passwords => "avello://passwords",
            Self::Performance => "avello://performance",
            Self::Shield => "avello://shield",
            Self::Profiles => "avello://profiles",
            Self::Updates => "avello://updates",
            Self::Tabs => "avello://tabs",
            Self::About => "avello://about",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Settings => "Настройки",
            Self::History => "История",
            Self::Downloads => "Загрузки",
            Self::Bookmarks => "Закладки",
            Self::Extensions => "Расширения",
            Self::Passwords => "Пароли",
            Self::Performance => "Диспетчер ресурсов",
            Self::Shield => "Блокировка рекламы",
            Self::Profiles => "Профили",
            Self::Updates => "Обновления",
            Self::Tabs => "Вкладки",
            Self::About => "О браузере",
        }
    }

    pub fn panel(self) -> u8 {
        match self {
            Self::Bookmarks => 1,
            Self::History => 2,
            Self::Tabs => 3,
            Self::Downloads => 4,
            Self::Settings => 5,
            Self::Performance => 6,
            Self::Shield => 7,
            Self::Passwords => 8,
            Self::Extensions => 9,
            Self::Profiles => 10,
            Self::Updates => 11,
            Self::About => 12,
        }
    }

    pub fn from_panel(panel: u8) -> Option<Self> {
        match panel {
            1 => Some(Self::Bookmarks),
            2 => Some(Self::History),
            3 => Some(Self::Tabs),
            4 => Some(Self::Downloads),
            5 => Some(Self::Settings),
            6 => Some(Self::Performance),
            7 => Some(Self::Shield),
            8 => Some(Self::Passwords),
            9 => Some(Self::Extensions),
            10 => Some(Self::Profiles),
            11 => Some(Self::Updates),
            12 => Some(Self::About),
            _ => None,
        }
    }

    pub fn parse(url: &str) -> Option<Self> {
        Some(match url {
            "avello://settings" => Self::Settings,
            "avello://history" => Self::History,
            "avello://downloads" => Self::Downloads,
            "avello://bookmarks" => Self::Bookmarks,
            "avello://extensions" => Self::Extensions,
            "avello://passwords" => Self::Passwords,
            "avello://performance" => Self::Performance,
            "avello://shield" => Self::Shield,
            "avello://profiles" => Self::Profiles,
            "avello://updates" => Self::Updates,
            "avello://tabs" => Self::Tabs,
            "avello://about" => Self::About,
            _ => return None,
        })
    }
}

pub const SETTINGS_CATEGORIES: [&str; 12] = [
    "Основные",
    "Внешний вид",
    "Стартовая страница",
    "Производительность",
    "Конфиденциальность",
    "Блокировка рекламы",
    "Пароли",
    "Загрузки",
    "Расширения",
    "Профили",
    "Обновления",
    "О браузере",
];

pub fn option_category(index: usize) -> Option<usize> {
    Some(match index {
        1 | 2 | 7 => 0,
        0 | 3 | 5 | 9 | 10 | 11 | 12 | 29 | 36 | 37 => 1,
        4 | 31 => 2,
        6 | 13 | 14 | 32 | 33 | 34 | 35 => 3,
        8 | 16 => 4,
        15 => 5,
        24 => 6,
        30 => 7,
        25 => 8,
        26 => 9,
        27 | 28 => 10,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_routes_round_trip_without_web_urls() {
        for page in [
            Page::Settings,
            Page::History,
            Page::Downloads,
            Page::Bookmarks,
            Page::Extensions,
            Page::Passwords,
            Page::Performance,
            Page::Shield,
            Page::Profiles,
            Page::Updates,
            Page::Tabs,
            Page::About,
        ] {
            assert_eq!(Page::parse(page.url()), Some(page));
            assert!(!page.url().starts_with("http"));
        }
        assert_eq!(Page::parse("avello://settings/unknown"), None);
    }

    #[test]
    fn every_visible_setting_has_a_category_and_sidebar_options_are_hidden() {
        for index in 0..38 {
            assert_eq!(
                option_category(index).is_some(),
                !(17..=23).contains(&index),
                "setting index {index}"
            );
        }
    }
}
