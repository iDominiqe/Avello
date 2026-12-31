use super::*;
pub(crate) use crate::menu::choose;
impl Browser {
    pub fn menu(&mut self, tab: Option<usize>) {
        let undo = if self.closed.is_empty() {
            A::None
        } else {
            A::Undo
        };
        let a = if let Some(i) = tab {
            let Some(t) = self.tabs.get(i) else { return };
            choose(
                self.h,
                &[
                    (
                        if t.pinned {
                            "Открепить"
                        } else {
                            "Закрепить"
                        },
                        A::Pin(i),
                    ),
                    ("Дублировать", A::Duplicate(i)),
                    (if self.split.is_some(){"Завершить разделение"}else{"Открыть рядом"},A::Split(Some(i))),
                    ("Копировать чистую ссылку",if allowed(&t.url){A::CopyClean(i)}else{A::None}),
                    (
                        if t.muted {
                            "Включить звук"
                        } else {
                            "Отключить звук\tCtrl+M"
                        },
                        if t.web.is_some() {
                            A::Mute(i)
                        } else {
                            A::None
                        },
                    ),
                    (
                        if self.prefs.protected(&t.url) {
                            "Разрешить сон сайта"
                        } else {
                            "Не усыплять сайт"
                        },
                        if allowed(&t.url) {
                            A::Protect(i)
                        } else {
                            A::None
                        },
                    ),
                    (
                        "Усыпить",
                        if self.effective_mode().saves_memory()
                            && i != self.active && !self.split.is_some_and(|p|p.has(t.id))
                            && t.web.is_some()
                            && !t.asleep && !t.media.protected() && !t.audible
                            && !t.pinned
                        {
                            A::Release(i, false)
                        } else {
                            A::None
                        },
                    ),
                    (
                        "Выгрузить",
                        if i != self.active && !self.split.is_some_and(|p|p.has(t.id)) && t.web.is_some() && !t.pinned && !t.media.protected() && !t.audible {
                            A::Release(i, true)
                        } else {
                            A::None
                        },
                    ),
                    ("", A::None),
                    ("Вернуть закрытую\tCtrl+Shift+T", undo),
                    ("Закрыть вкладку\tCtrl+W", A::Close(i)),
                ],
            )
        } else {
            let toolbar = chrome::Toolbar::new(self.w);
            let anchor = (self.px(self.w-14), self.px(toolbar.bar.1+toolbar.bar.3+5));
            menu::main_menu(
                self.h, anchor, &self.tool_entries(),
                &[
                    ("Новая вкладка\tCtrl+T", A::New),
                    ("Новое окно инкогнито\tCtrl+Shift+N", A::Incognito),
                    ("Вернуть закрытую\tCtrl+Shift+T", undo),
                    ("", A::None),
                    ("Закладки\tCtrl+Shift+B", A::Page(1)),
                    ("История\tCtrl+H", A::Page(2)),
                    ("Диспетчер загрузок\tCtrl+J", A::Page(pages::DOWNLOADS)),
                    if extensions::store_item(&self.current().url).is_some() {
                        ("Установить расширение…", A::Extension(0))
                    } else {
                        ("Расширения\tCtrl+Shift+E", A::Page(9))
                    },
                    ("", A::None),
                    ("Найти на странице\tCtrl+F", A::Find(3)),
                    ("Инструменты", A::MoreTools),
                    ("Настройки\tCtrl+,", A::Page(5)),
                    ("", A::None),
                    ("Выход\tAlt+F4", A::Quit),
                ],
            )
        };
        self.act(a)
    }
    fn tool_entries(&self) -> [(&'static str, A); 15] {
        let on_web = self.current().web.is_some() && navigable(&self.current().url);
        [
            ("Список вкладок\tCtrl+Shift+Y",A::Page(3)),
            (if self.split.is_some(){"Завершить разделение"}else{"Две вкладки рядом"},A::Split(None)),
            ("Поменять местами",if self.split.is_some(){A::AdjustPair(0)}else{A::None}),
            ("Копировать чистую ссылку",if allowed(&self.current().url){A::CopyClean(self.active)}else{A::None}),
            ("Перевести страницу…",if on_web{A::TranslateMenu}else{A::None}),
            ("Печать…\tCtrl+P",if on_web{A::Print}else{A::None}),
            ("Сохранить страницу…\tCtrl+S",if on_web{A::SavePage}else{A::None}),
            ("",A::None),
            ("Увеличить\tCtrl++",A::Zoom(1)),("Уменьшить\tCtrl+-",A::Zoom(-1)),("Сбросить масштаб\tCtrl+0",A::Zoom(0)),
            ("",A::None),
            ("Исходный код\tCtrl+U",A::ViewSource),("Разработчику\tF12",A::DevTools),
            ("Диспетчер задач\tShift+Esc",A::Page(6)),
        ]
    }
    pub fn tools_menu(&mut self){
        self.act(choose(self.h,&self.tool_entries()))
    }
    pub fn translate_menu_for(&mut self, tab_id: u64) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {
            return;
        };
        if self.tabs[idx].web.is_none() || !navigable(&self.tabs[idx].url) {
            self.notify("Откройте сайт в активной вкладке");
            return;
        }
        let active = self.tabs[idx].translate.active;
        let current_target = self.tabs[idx].translate.target.clone();
        let def = translate::default_target(self.prefs.lang);
        let labels: Vec<String> = translate::TARGETS
            .iter()
            .map(|(code, _)| {
                let mark = if current_target.as_deref() == Some(*code) {
                    "✓  "
                } else {
                    "     "
                };
                format!("{mark}{}", translate::target_display(code))
            })
            .collect();
        let quick = format!("Перевести ({})", translate::target_display(def));
        let mut items: Vec<(&str, A)> = Vec::with_capacity(translate::TARGETS.len() + 3);
        if active {
            items.push(("Показать оригинал", A::Item(1000)));
        } else {
            items.push((&quick, A::Item(1001)));
        }
        items.push(("", A::None));
        for (i, label) in labels.iter().enumerate() {
            items.push((label.as_str(), A::Item(i)));
        }
        let A::Item(choice) = choose(self.h, &items) else {
            return;
        };
        if choice == 1000 {
            self.restore_translate(tab_id);
        } else if choice == 1001 {
            self.start_translate(tab_id, def.to_string());
        } else if let Some((code, _)) = translate::TARGETS.get(choice) {
            self.start_translate(tab_id, (*code).to_string());
        }
    }
    pub fn start_translate(&mut self, tab_id: u64, target: String) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab_id) else {
            return;
        };
        t.translate.reset();
        t.translate.active = true;
        t.translate.target = Some(target.clone());
        let job = t.translate.job;
        let script = translate::start_script(&t.translate.nonce, job, &target);
        let ok = t
            .web
            .as_ref()
            .is_some_and(|view| view.evaluate_script(&script).is_ok());
        if !ok {
            t.translate.reset();
            self.notify("Не удалось перевести страницу");
            return;
        }
        let label = translate::target_display(&target);
        self.redraw();
        self.notify(&format!("Перевод · {label}"));
    }
    pub fn restore_translate(&mut self, tab_id: u64) {
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab_id) else {
            return;
        };
        if !t.translate.active {
            return;
        }
        if let Some(view) = t.web.as_ref() {
            let _ = view.evaluate_script(translate::restore_script());
        }
        t.translate.reset();
        self.redraw();
        self.notify("Показан оригинал");
    }
    pub fn on_translate_scan(
        &mut self,
        tab_id: u64,
        job: u64,
        kind: String,
        target: String,
        source: String,
        items: Vec<(u64, String)>,
    ) {
        let foreground = self.current().id == tab_id;
        let Some(t) = self.tabs.iter_mut().find(|t| t.id == tab_id) else {
            return;
        };
        if !t.translate.active || t.translate.job != job || t.translate.target.as_ref() != Some(&target) {
            return;
        }
        if kind == "empty" {
            if t.translate.pending == 0 && !t.translate.notified {
                t.translate.notified = true;
                t.translate.reset();
                self.redraw();
                self.notify("Текст для перевода не найден");
            }
            return;
        }
        if kind == "scan" && !items.is_empty() {
            let mut show_dl_notice = false;
            if t.translate.local.is_none() {
                let german = target == "ru" && translate::source_hint(&source, &target) == "de";
                let mut local = german && translate::local_installed();
                if german && !local {
                    if !foreground {
                        self.restore_translate(tab_id);
                        return;
                    }
                    let choice = unsafe {
                        MessageBoxW(self.h, i18n::wide_tr("Скачать переводчик с немецкого на русский (48 МБ)?\n\nДа — переводить на компьютере через английский.\nНет — отправить текст в Google для перевода.").as_ptr(),
                            i18n::wide_tr("Перевести страницу…").as_ptr(), MB_YESNOCANCEL | MB_ICONQUESTION)
                    };
                    if choice != IDYES && choice != IDNO {
                        self.restore_translate(tab_id);
                        return;
                    }
                    local = choice == IDYES;
                    t.translate.install = local;
                    show_dl_notice = local;
                }
                t.translate.local = Some(local);
            }
            t.translate.enqueue(self.h, &source, items);
            if t.translate.pending == 0 && t.translate.failed > 0 {
                self.finish_translation(tab_id);
            } else if show_dl_notice {
                self.notify("Загрузка офлайн-переводчика (48 МБ)…");
            }
        }
    }
    pub fn on_translate_batch(&mut self, idx: usize, reply: translate::Reply) {
        let t = &mut self.tabs[idx];
        if !t.translate.active { return; }
        t.translate.pending = t.translate.pending.saturating_sub(1);
        if t.translate.source.is_none() {
            t.translate.source = reply.source;
        }
        if !reply.pairs.is_empty() && t.web.as_ref().is_some_and(|view| {
            view.evaluate_script(&translate::apply_script(t.translate.job, &reply.pairs)).is_ok()
        }) {
            t.translate.applied += reply.pairs.len();
        } else {
            t.translate.failed += 1;
        }
        if t.translate.pending == 0 {
            let id = t.id;
            self.finish_translation(id);
        }
    }
    fn finish_translation(&mut self, tab_id: u64) {
        let Some(idx) = self.tabs.iter().position(|t| t.id == tab_id) else {return};
        let t = &mut self.tabs[idx];
        if t.translate.pending == 0 && !t.translate.notified {
            t.translate.notified = true;
            let code = t.translate.target.clone().unwrap_or_else(|| "en".into());
            if t.translate.applied == 0 && t.translate.failed > 0 {
                let limited = t.translate.local != Some(true) && google::translation_limited();
                if let Some(view) = &t.web {
                    let _ = view.evaluate_script(translate::restore_script());
                }
                t.translate.reset();
                self.redraw();
                if idx == self.active {
                    self.notify(if limited {
                        "Google ограничил частые запросы (429). Попробуйте позже"
                    } else {
                        "Не удалось перевести страницу"
                    });
                }
            } else if idx == self.active && t.translate.failed > 0 {
                self.notify("Переведена только часть страницы");
            } else if idx == self.active {
                self.notify(&format!("Переведено · {}", translate::target_display(&code)));
            }
        }
    }
    pub fn insert_saved(&mut self, s: Saved, pos: usize) {
        self.next += 1;
        let n = self.tabs.iter().take_while(|t| t.pinned).count();
        let j = if s.pinned {
            pos.min(n)
        } else {
            pos.max(n).min(self.tabs.len())
        };
        self.tabs.insert(j, s.tab(self.next));
        if self.active >= j {
            self.active += 1
        }
        self.activate(j);
    }
    pub fn options(&self) -> Vec<(usize, &'static str, String)> {
        let check = |b| String::from(if b { "Вкл." } else { "Выкл." });
        vec![
            (0,
                "Тема интерфейса",
                if self.prefs.appearance.auto {"Авто".into()}else{self.prefs.theme_name().into()},
            ),
            (1, "Восстанавливать вкладки", check(self.prefs.restore)),
            (2, "Поисковая система", ENGINES[self.prefs.engine].0.into()),
            (3, "Масштаб вкладок", format!("{}%", self.prefs.zoom * 10)),
            (4, "Показ ярлыков", check(self.prefs.shortcuts)),
            (5, "Иконки сайтов", check(self.prefs.icons)),
            (6, "Профиль работы", self.prefs.mode.label().into()),
            (49, "Предзагрузка страниц", self.prefs.preload.label().into()),
            (50, "Приоритет страниц и видео", check(self.prefs.page_priority)),
            (7, "Запись истории", check(self.prefs.history)),
            (8, "Очистить историю", format!("{}", self.history.len())),
            (9,
                "Акцент",
                design::ACCENT_NAMES[self.prefs.accent % design::ACCENTS].into(),
            ),
            (43, "Плотность", appearance::DENSITY[self.prefs.appearance.density].into()),
            (44, "Шрифт", self.prefs.ui_family().into()),
            (45, "Скругление", format!("{} пкс", self.prefs.ui_radius())),
            (46, "Контур фокуса", check(self.prefs.appearance.strong_focus)),
            (47, "Разделители", check(self.prefs.appearance.dividers)),
            (48, "Компактная навигация", check(self.prefs.appearance.compact_nav)),
            (10, "Анимации", check(self.prefs.motion)),
            (11, "Стекло", check(self.prefs.glass)),
            (13,
                "Сон вкладок",
                match self.prefs.mode {
                    policy::Mode::Fast => "Выкл.".into(),
                    policy::Mode::Gaming => "20 с".into(),
                    policy::Mode::Eco => "до 60 с".into(),
                    policy::Mode::Balanced => format!("{} мин", self.prefs.delay()),
                },
            ),
            (14, "Сброс режима", "Стандарт".into()),
            (15, "Исключения", self.prefs.exceptions.len().to_string()),
            (16, "Подсказки Google", check(self.prefs.google_tips)),
            (22, "Предпросмотр вкладок", check(self.prefs.preview)),
            (42, "Мини-плеер при смене вкладки", check(self.prefs.auto_pip)),
            (24, "Пароли и формы", "Открыть".into()),
            (25, "Расширения", "Открыть".into()),
            (26, "Профили", "Открыть".into()),
            (27, "Автообновление", check(self.prefs.auto_update)),
            (28, "Обновление браузера", "Открыть".into()),
            (29,
                "Частота кадров",
                if self.prefs.target_hz == 0 {
                    format!("Авто ({} Гц)", self.motion.active_hz())
                } else {
                    format!("{} Гц", self.prefs.target_hz)
                },
            ),
            (30,
                "Потоки загрузки",
                match self.prefs.valid_threads() {
                    1 => "1 (WebView2)".into(),
                    4 => "4 потока".into(),
                    n => format!("{n} потоков"),
                },
            ),
            (31, "Ярлыки",format!("{}  ·  Правка",self.prefs.tiles.len())),
            (32, "Логические процессоры",self.budget.cpu_label(self.prefs.cpu_count)),
            (33, "Лимит памяти",limits::ram_label(self.prefs.ram_gb)),
            (34, "Виджет CPU и RAM", check(self.prefs.resource_widget)),
            (35, "Автоматический игровой режим", check(self.prefs.gaming)),
            (38, "Avello Shield", "Открыть".into()),
            (41, "Оформление сайтов", self.prefs.sites.label().into()),
            (40, "Галерея тем","Открыть".into()),
            (51, "Редактор тем","Конструктор…".into()),
            (52, "Язык интерфейса", self.prefs.lang.native_name().into()),
            (39, "Диспетчер задач", "Открыть".into()),
        ]
    }
    pub fn option(&mut self, j: usize) {
        let p = &mut self.prefs;
        match j {
            41=>{
                use profile::SiteAppearance::*;
                let modes=[Browser,Light,Dark,System];
                let labels=modes.map(|v|format!("{}{}",if v==p.sites{"✓  "}else{"     "},v.label()));
                let items:Vec<_>=labels.iter().enumerate().map(|(i,s)|(s.as_str(),A::Item(i))).collect();
                let A::Item(i)=choose(self.h,&items) else{return;};
                let Some(&mode)=modes.get(i) else{return;};
                let old=p.sites;
                p.sites=mode;
                if self.sync_site_appearance().is_err(){
                    self.prefs.sites=old;
                    self.notify("Не удалось применить тему сайтов");
                    return;
                }
            }
            40 => {self.theme_gallery();return;}
            51 => {self.open_theme_editor();return;}
            52 => {
                let items: Vec<String> = i18n::LANGS
                    .iter()
                    .map(|l| format!("{}{}", if *l == p.lang { "✓  " } else { "     " }, l.native_name()))
                    .collect();
                let choices: Vec<_> = items
                    .iter()
                    .enumerate()
                    .map(|(i, s)| (s.as_str(), A::Item(i)))
                    .collect();
                let A::Item(i) = choose(self.h, &choices) else { return };
                let Some(&lang) = i18n::LANGS.get(i) else { return };
                if lang != p.lang {
                    p.lang = lang;
                    i18n::set(lang);
                    self.settings_cache = None;
                    unsafe {
                        SendMessageW(self.find.edit, EM_SETCUEBANNER, 1, i18n::wide_tr("Найти на странице...").as_ptr() as isize);
                        InvalidateRect(self.edit, null(), 0);
                    }
                    self.update_window_title();
                    self.redraw();
                    self.dirty = true;
                    self.save();
                }
                return;
            }
            0 => self.act(A::Theme),
            1 => {
                p.restore = !p.restore;
                self.recovery.force_backup();
            }
            2 => p.engine = (p.engine + 1) % ENGINES.len(),
            3 => {
                p.zoom = match p.zoom {
                    10 => 11,
                    11 => 12,
                    12 => 15,
                    15 => 8,
                    8 => 9,
                    _ => 10,
                }
            }
            4 => p.shortcuts = !p.shortcuts,
            5 => {
                p.icons = !p.icons;
                for t in &mut self.tabs {
                    if p.icons {
                        web::request_icon(t, self.h)
                    } else {
                        t.icon = None
                    }
                }
            }
            49 => {
                let Some(mode) = turbo::choose_preload(self.h, p.preload) else { return };
                p.preload = mode;
            }
            50 => p.page_priority = !p.page_priority,
            6 => {
                self.profile_mode_menu();
                return;
            }
            7 => {
                p.history = !p.history;
                self.closed.clear();
                self.recovery.force_backup();
            }
            8 => unsafe {
                if MessageBoxW(self.h,wide("Очистить историю и список закрытых вкладок? Закладки и данные сайтов сохранятся.").as_ptr(),wide("История").as_ptr(),MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION)==IDYES{
                    self.history.clear();
                    self.closed.clear();
                    self.recovery.clear_history();
                    if self.link_undo.as_ref().is_some_and(|undo| undo.page == 2) {
                        self.link_undo = None;
                        self.message.clear();
                        self.until = None;
                    }
                    self.link_search.invalidate(2);
                }
            },
            9 | 43..=45 => { self.look_menu(j); return; }
            46 => p.appearance.strong_focus = !p.appearance.strong_focus,
            47 => p.appearance.dividers = !p.appearance.dividers,
            48 => p.appearance.compact_nav = !p.appearance.compact_nav,
            10 => { p.motion = !p.motion; design::set_theme(p); }
            11 => p.glass = !p.glass,
            31=>{self.tiles_menu();return}
            32|33=>{self.limit_menu(j==32);return}
            13 => {
                if p.mode != policy::Mode::Balanced {
                    p.mode = policy::Mode::Balanced;
                    p.saver = true;
                    p.sleep_minutes = 5;
                    self.apply_policy();
                } else {
                    p.sleep_minutes = match p.delay() {
                        1 => 5,
                        5 => 15,
                        15 => 30,
                        _ => 1,
                    };
                }
            }
            14 => {
                self.reset_performance_defaults();
                return;
            }
            15 => {
                if p.exceptions.is_empty() {
                    self.notify("Правый клик по вкладке → Не усыплять сайт");
                    return;
                }
                let list = p.exceptions.clone();
                let options: Vec<_> = list
                    .iter()
                    .enumerate()
                    .map(|(i, h)| (h.as_str(), A::Item(i)))
                    .collect();
                if let A::Item(i) = choose(self.h, &options) {
                    p.exceptions.remove(i);
                }
            }
            16 => unsafe {
                if p.google_tips {
                    p.google_tips = false
                } else {
                    p.google_tips=MessageBoxW(self.h,wide("Отправлять вводимый поисковый текст в Google до нажатия Enter? Это может включать личную информацию.").as_ptr(),wide("Подсказки Google").as_ptr(),MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION)==IDYES;
                }
            },
            38 => self.open_page(7),
            39 => self.open_page(6),
            24 => {
                self.act(A::Page(8));
                return;
            }
            25 => {
                self.act(A::Page(9));
                return;
            }
            26 => {
                self.act(A::Page(10));
                return;
            }
            27 => p.auto_update = !p.auto_update,
            28 => {
                self.act(A::Page(11));
                return;
            }
            29 => {
                p.target_hz = match p.target_hz {
                    0 => 60,
                    60 => 120,
                    120 => 144,
                    144 => 240,
                    _ => 0,
                };
                self.motion.sync_refresh(self.h, p.target_hz);
            }
            34 => {
                p.resource_widget = !p.resource_widget;
                if p.resource_widget { self.monitor.update(&self.tabs); }
            }
            35 => {
                p.gaming = !p.gaming;
                self.sync_game_mode();
            }
            30 => {
                let next = match p.valid_threads() {
                    1 => 4,
                    4 => 6,
                    6 => 8,
                    _ => 1,
                };
                p.download_threads = next;
                self.download_threads
                    .store(next, std::sync::atomic::Ordering::Relaxed);
            }
            42 => p.auto_pip = !p.auto_pip,
            22 => {
                p.preview = !p.preview;
                if !p.preview {self.preview.images.clear();self.preview.capture=None;}
            }
            _ => return,
        }
        self.dirty = true;
        self.save();
    }
    pub fn profile_mode_menu(&mut self) {
        let modes = [
            (policy::Mode::Eco, "Экономия  ·  сон до 60 с, минимум ОЗУ"),
            (policy::Mode::Balanced, "Баланс  ·  сон и автоадаптация"),
            (policy::Mode::Fast, "Турбо  ·  без автосна, максимум отклика"),
            (policy::Mode::Gaming, "Игровой  ·  сон 20 с, пауза миниатюр"),
        ];
        let labels: Vec<String> = modes
            .iter()
            .map(|(m, desc)| {
                format!(
                    "{}{}",
                    if self.prefs.mode == *m { "✓  " } else { "     " },
                    desc
                )
            })
            .collect();
        let mut items: Vec<(&str, A)> = labels
            .iter()
            .enumerate()
            .map(|(i, s)| (s.as_str(), A::Item(i)))
            .collect();
        items.push(("", A::None));
        items.push(("Сбросить режим и лимиты", A::Item(100)));

        let A::Item(choice) = choose(self.h, &items) else {
            return;
        };
        if choice == 100 {
            self.reset_performance_defaults();
            return;
        }
        let Some(&(mode, _)) = modes.get(choice) else {
            return;
        };
        self.prefs.mode = mode;
        self.prefs.saver = mode.saves_memory();
        self.apply_policy();
        self.dirty = true;
        self.save();
        self.notify(&format!("Профиль: {}", mode.label()));
    }
    pub fn reset_performance_defaults(&mut self) {
        self.prefs.reset_performance();
        self.transfers.limiter.set(self.prefs.download_kib);
        self.download_threads.store(
            self.prefs.download_threads,
            std::sync::atomic::Ordering::Relaxed,
        );
        self.motion.sync_refresh(self.h, self.prefs.target_hz);
        self.sync_game_mode();
        self.apply_policy();
        self.dirty = true;
        self.save();
        if self.budget.has_active_limits() {
            self.notify("Сброс выполнен · лимиты CPU/RAM после перезапуска");
        } else {
            self.notify("Профиль производительности: Баланс");
        }
    }
}
