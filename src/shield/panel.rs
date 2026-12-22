use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Site,
    Help,
    Pause,
    Log,
    ClearLog,
    Update,
    Compatibility,
    Reload,
    Mode,
    Cookies,
    Youtube,
    PermToggle(usize),
    PermClear,
}

pub enum Row {
    Site(String, u64),
    Totals([u64; 3]),
    Control(
        Action,
        &'static str,
        &'static str,
        &'static str,
        &'static str,
    ),
    SitePerm(usize, String, &'static str, bool),
    Section(String),
    Domain(Arc<str>, u64),
    Entry(String, Arc<str>, String),
}

impl Blocked {
    fn row(&self) -> Row {
        let why = match self.reason {
            Reason::Ad => "Реклама · встроенные правила",
            Reason::EasyAd => "Реклама · EasyList",
            Reason::ExtraAd => "Реклама · фильтры Avello",
            Reason::ClickScript => "Скрипт перехвата клика",
            Reason::Redirect => "Рекламное перенаправление",
            Reason::Tracker if self.kind == "Маячок" => "Трекер · сторонний маячок",
            Reason::Tracker => "Трекер · встроенные правила",
            Reason::EasyTracker => "Трекер · EasyPrivacy",
            Reason::ExtraTracker => "Трекер · фильтры Avello",
            Reason::Popup => "Открыто без нажатия",
            Reason::AdWindow => "Рекламное окно по клику",
        };
        let [h, m, s] = self.time;
        Row::Entry(
            format!("{h:02}:{m:02}:{s:02}"),
            self.host.clone(),
            format!("{}  ·  {why}", self.kind),
        )
    }
}

fn switch(value: bool) -> &'static str {
    if value {
        "Вкл."
    } else {
        "Выкл."
    }
}

impl Config {
    fn toggle_site(&mut self, site: &str, action: Action) -> bool {
        if site.is_empty() {
            return false;
        }
        let set = match action {
            Action::Site => &mut self.exceptions,
            Action::Compatibility if !self.exceptions.contains(site) => &mut self.compatibility,
            _ => return false,
        };
        if !set.remove(site) {
            set.insert(site.to_owned());
        }
        true
    }
}

impl Browser {
    pub fn shield_rows(&self) -> Vec<Row> {
        use Row::*;
        let p = self.site_tab().page.borrow();
        let cfg = &self.prefs.shield;
        let r = self.shield.rules.borrow();
        let mut rows =
            Vec::with_capacity(18 + p.domains.len() + if p.show_log { p.log.len() } else { 0 });
        if p.host.is_empty() {
            rows.push(Section(
                "Для настроек сайта откройте щит на его вкладке".into(),
            ));
        } else {
            let paused = r.paused.contains(&p.host);
            let enabled = r.enabled(&p.host);
            let compat = cfg.compatibility.contains(&p.host);
            rows.push(Site(p.host.clone(), p.count()));
            rows.push(Totals([p.ads, p.trackers, p.popups]));
            if paused {
                rows.push(Control(
                    Action::Pause,
                    "\u{e768}",
                    "Защита на паузе",
                    "До выхода из Avello",
                    "Включить",
                ));
            } else {
                rows.push(Control(
                    Action::Site,
                    "\u{e83d}",
                    "Защита сайта",
                    "Сохраняется в профиле",
                    switch(enabled),
                ));
            }
            if enabled {
                rows.push(Control(
                    Action::Help,
                    "\u{e90f}",
                    "Сайт работает неправильно",
                    if compat {
                        "Совместимость включена"
                    } else {
                        "Совместимость и временная пауза"
                    },
                    if p.show_help {
                        "Скрыть"
                    } else {
                        "Открыть"
                    },
                ));
                if p.show_help {
                    rows.push(Control(
                        Action::Compatibility,
                        "\u{e71b}",
                        "Совместимость",
                        "Разрешить трекеры и показ баннеров для этого сайта",
                        switch(compat),
                    ));
                    rows.push(Control(
                        Action::Pause,
                        "\u{e769}",
                        "Приостановить защиту",
                        "Только для этого сайта до выхода из Avello",
                        "Пауза",
                    ));
                }
            }
            rows.push(Control(
                Action::Reload,
                "\u{e72c}",
                "Обновить и открыть сайт",
                "",
                "F5",
            ));
            rows.push(Control(
                Action::Log,
                "\u{e81c}",
                "Журнал блокировок",
                if p.log.is_empty() {
                    "Записей пока нет"
                } else {
                    "До 64 последних событий на странице"
                },
                if p.show_log {
                    "Скрыть"
                } else {
                    "Открыть"
                },
            ));
            if p.show_log && !p.log.is_empty() {
                rows.push(Control(
                    Action::ClearLog,
                    "\u{e74d}",
                    "Очистить журнал",
                    "Счётчики и сводка доменов сохранятся",
                    "Очистить",
                ));
                rows.extend(p.log.iter().rev().map(Blocked::row));
            }
        }
        let mode = match cfg.mode {
            Mode::Basic => "Базовый",
            Mode::Balanced => "Сбалансированный",
            Mode::Strict => "Строгий",
        };
        rows.push(Section("Общие настройки".into()));
        rows.push(Control(
            Action::Mode,
            "\u{e713}",
            "Режим по умолчанию",
            "",
            mode,
        ));
        rows.push(Control(
            Action::Cookies,
            "\u{e72e}",
            "Сторонние cookies",
            "",
            if p.cookie_error {
                "Ошибка"
            } else if cfg.cookies {
                "Блокируются"
            } else {
                "Как в WebView2"
            },
        ));
        rows.push(Control(
            Action::Youtube,
            "\u{e714}",
            "Фильтр YouTube",
            "",
            switch(!cfg.youtube_off),
        ));
        rows.push(Section(format!(
            "Фильтры Avello  ·  версия {}  ·  {}",
            r.extra.revision, self.shield.updates.status
        )));
        rows.push(Control(
            Action::Update,
            "\u{e895}",
            "Правила с GitHub",
            "Автопроверка раз в сутки",
            "Проверить",
        ));
        rows.push(Section(
            if r.lists.ads.is_empty() && r.lists.tracking.is_empty() {
                self.shield.status.into()
            } else {
                format!(
                    "{}  ·  EasyList {}  ·  EasyPrivacy {}",
                    self.shield.status,
                    r.lists.ads.len(),
                    r.lists.tracking.len()
                )
            },
        ));
        if !p.domains.is_empty() {
            rows.push(Section("Заблокированные домены".into()));
            let mut hosts: Vec<_> = p.domains.iter().collect();
            hosts.sort_by_key(|(name, n)| (std::cmp::Reverse(**n), *name));
            rows.extend(hosts.into_iter().map(|(name, n)| Domain(name.clone(), *n)));
        }
        let perms = if self.profiles.guest {
            &self.session_perms
        } else {
            &self.prefs.site_perms
        };
        if !perms.is_empty() {
            rows.push(Section("Разрешения сайтов".into()));
            for (idx, item) in perms.iter().enumerate() {
                rows.push(SitePerm(
                    idx,
                    item.origin.clone(),
                    web::permission_kind_title(&item.kind),
                    item.allow,
                ));
            }
            rows.push(Control(
                Action::PermClear,
                "\u{e74d}",
                "Очистить разрешения",
                "Сбросить сохранённые ответы для камер, микрофона и др.",
                "Очистить",
            ));
        }
        rows
    }

    fn notify_permission_change(&mut self, message: &str) {
        if self.dirty && !self.profiles.guest {
            // save() has already reported the write error.
            return;
        }
        if matches!(self.permission_gate, web::permissions::Gate::Failed) {
            self.notify("Не удалось сбросить разрешения WebView2");
            if let Some(view) = self.tabs.iter().find_map(|t| t.web.as_ref()) {
                self.permission_gate.prepare(view, self.h);
            }
        } else {
            self.notify(message);
        }
    }

    pub fn shield_action(&mut self, action: Action) {
        if self.internal_page != 7 {
            return;
        }
        let site = self.site_tab();
        let host = site.page.borrow().host.clone();
        match action {
            Action::Help | Action::Log | Action::ClearLog => {
                let mut p = site.page.borrow_mut();
                match action {
                    Action::Help => p.show_help = !p.show_help,
                    Action::Log => p.show_log = !p.show_log,
                    Action::ClearLog => p.log.clear(),
                    _ => unreachable!(),
                }
                return;
            }
            Action::Update => {
                self.shield.updates.start(&self.shield.rules, false);
                return;
            }
            Action::PermToggle(idx) => {
                let perms = if self.profiles.guest {
                    &mut self.session_perms
                } else {
                    &mut self.prefs.site_perms
                };
                if let Some(entry) = perms.get_mut(idx) {
                    entry.allow = !entry.allow;
                    if !self.profiles.guest {
                        self.dirty = true;
                        self.save();
                    }
                    self.notify_permission_change("Обновите сайт клавишей F5");
                }
                return;
            }
            Action::PermClear => {
                if self.profiles.guest {
                    self.session_perms.clear();
                } else {
                    self.prefs.site_perms.clear();
                    self.dirty = true;
                    self.save();
                }
                self.notify_permission_change("Разрешения сайтов очищены");
                return;
            }
            Action::Pause => {
                if self.shield.rules.borrow_mut().toggle_pause(&host) {
                    self.refresh_site_styles(&host);
                    self.notify("Обновите сайт клавишей F5");
                }
                return;
            }
            _ => {}
        }
        if action == Action::Reload {
            if let Some(index) = self
                .tabs
                .iter()
                .position(|t| t.id == site.id && t.web.is_some())
            {
                self.activate(index);
                if let Some(view) = &self.current().web {
                    if view.reload().is_err() {
                        self.notify("Не удалось обновить сайт");
                    }
                }
            }
            return;
        }
        let cfg = &mut self.prefs.shield;
        match action {
            Action::Site | Action::Compatibility => {
                if !cfg.toggle_site(&host, action) {
                    return;
                }
            }
            Action::Mode => {
                cfg.mode = match cfg.mode {
                    Mode::Basic => Mode::Balanced,
                    Mode::Balanced => Mode::Strict,
                    Mode::Strict => Mode::Basic,
                }
            }
            Action::Cookies => {
                cfg.cookies = !cfg.cookies;
                for t in &self.tabs {
                    if let Some(v) = &t.web {
                        cookies(v, t.page.clone(), cfg.cookies)
                    }
                }
            }
            Action::Youtube => cfg.youtube_off = !cfg.youtube_off,
            _ => return,
        }
        {
            let mut rules = self.shield.rules.borrow_mut();
            rules.cfg = cfg.clone();
            rules.generation += 1;
        }
        if matches!(action, Action::Site | Action::Compatibility) {
            self.refresh_site_styles(&host);
        } else if action == Action::Youtube {
            for t in &self.tabs {
                if t.page.borrow().is_youtube {
                    self.shield.refresh_styles(t);
                }
            }
        }
        self.dirty = true;
        self.save();
        if !self.dirty && !host.is_empty() {
            self.notify("Обновите сайт клавишей F5")
        }
    }

    fn refresh_site_styles(&self, host: &str) {
        for t in &self.tabs {
            if t.page.borrow().host == host {
                self.shield.refresh_styles(t);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_site_compatibility_survives_profiles_and_respects_off() {
        let old = r#"{"mode":"Strict","exceptions":["other.test"],"cookies":true}"#;
        let mut c: Config = serde_json::from_str(old).unwrap();
        assert!(c.compatibility.is_empty());
        assert!(!c.toggle_site("", Action::Site));
        assert!(c.toggle_site("site.test", Action::Compatibility));
        assert!(!c.compatibility.contains("cdn.site.test"));
        assert!(c.toggle_site("site.test", Action::Site));
        assert!(!c.toggle_site("site.test", Action::Compatibility));
        let mut restored: Config =
            serde_json::from_str(&serde_json::to_string(&c).unwrap()).unwrap();
        assert!(restored.toggle_site("site.test", Action::Site));
        assert!(restored.compatibility.contains("site.test"));
        assert!(restored.exceptions.contains("other.test"));
        assert!(restored.cookies && restored.mode == Mode::Strict);
        assert!(restored.toggle_site("site.test", Action::Compatibility));
        assert!(restored.compatibility.is_empty());
    }
}
