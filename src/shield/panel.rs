use super::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Site,
    Compatibility,
    Reload,
    Mode,
    Cookies,
    Youtube,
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
    Section(String),
    Domain(String, u64),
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
        let mut rows = Vec::with_capacity(11 + p.domains.len());
        if p.host.is_empty() {
            rows.push(Section(
                "Для настроек сайта откройте щит на его вкладке".into(),
            ));
        } else {
            let enabled = !cfg.exceptions.contains(&p.host);
            let compat = cfg.compatibility.contains(&p.host);
            rows.push(Site(p.host.clone(), p.count()));
            rows.push(Totals([p.ads, p.trackers, p.popups]));
            rows.push(Control(
                Action::Site,
                "\u{e83d}",
                "Защита сайта",
                "",
                switch(enabled),
            ));
            if enabled {
                rows.push(Control(
                    Action::Compatibility,
                    "\u{e90f}",
                    "Совместимость",
                    "Разрешает трекеры и отключает скрытие баннеров",
                    switch(compat),
                ));
            }
            rows.push(Control(
                Action::Reload,
                "\u{e72c}",
                "Обновить и открыть сайт",
                "",
                "F5",
            ));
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
        let r = self.shield.rules.borrow();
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
        rows
    }

    pub fn shield_action(&mut self, action: Action) {
        if self.internal_page != 7 {
            return;
        }
        let site = self.site_tab();
        let host = site.page.borrow().host.clone();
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
            Action::Reload => return,
        }
        {
            let mut rules = self.shield.rules.borrow_mut();
            rules.cfg = cfg.clone();
            rules.generation += 1;
        }
        for t in &self.tabs {
            let affected = match action {
                Action::Site | Action::Compatibility => t.page.borrow().host == host,
                Action::Youtube => t.page.borrow().is_youtube,
                _ => false,
            };
            if affected {
                self.shield.refresh_styles(t);
            }
        }
        self.dirty = true;
        self.save();
        if !self.dirty && !host.is_empty() {
            self.notify("Обновите сайт клавишей F5")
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
