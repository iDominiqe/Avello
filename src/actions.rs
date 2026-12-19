use super::*;
pub(crate) fn choose(h: HWND, items: &[(&str, A)]) -> A {
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return A::None;
        }
        let style = design::MenuStyle::install(menu, items);
        for (i, (label, a)) in items.iter().enumerate() {
            let flags = if label.is_empty() {
                MF_SEPARATOR
            } else if *a == A::None {
                MF_GRAYED
            } else {
                MF_STRING
            };
            AppendMenuW(menu, flags, i + 1, wide(label).as_ptr());
            style.owner_draw(menu, i);
        }
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        let n = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            h,
            null(),
        );
        DestroyMenu(menu);
        if n <= 0 {
            A::None
        } else {
            items[n as usize - 1].1
        }
    }
}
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
                    ("На боковую панель",if allowed(&t.url){A::Studio(studio::Cmd::Tab(i))}else{A::None}),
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
                            && !t.asleep
                            && !t.pinned
                        {
                            A::Release(i, false)
                        } else {
                            A::None
                        },
                    ),
                    (
                        "Выгрузить",
                        if i != self.active && !self.split.is_some_and(|p|p.has(t.id)) && t.web.is_some() && !t.pinned {
                            A::Release(i, true)
                        } else {
                            A::None
                        },
                    ),
                    ("", A::None),
                    ("Вернуть закрытую\tCtrl+Shift+T", undo),
                    ("Закрыть вкладку", A::Close(i)),
                ],
            )
        } else {
            choose(
                self.h,
                &[
                    ("Новая вкладка\tCtrl+T", A::New),
                    ("Студия Avello\tCtrl+Shift+A", A::Studio(studio::Cmd::Show)),
                    ("Боковая панель\tCtrl+Shift+X", A::Studio(studio::Cmd::Rail)),
                    ("Наборы вкладок…", A::Studio(studio::Cmd::Sets)),
                    ("Оформление Game\tCtrl+Shift+G", A::Studio(studio::Cmd::Game)),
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
                    ("Инструменты…", A::MoreTools),
                    ("Настройки\tCtrl+,", A::Page(5)),
                    ("Выход", A::Quit),
                ],
            )
        };
        self.act(a)
    }
    pub fn tools_menu(&mut self){
        let a=choose(self.h,&[
            ("Список вкладок\tCtrl+Shift+Y",A::Page(3)),
            (if self.split.is_some(){"Завершить разделение"}else{"Две вкладки рядом"},A::Split(None)),
            ("Поменять местами",if self.split.is_some(){A::AdjustPair(0)}else{A::None}),
            ("Копировать чистую ссылку",if allowed(&self.current().url){A::CopyClean(self.active)}else{A::None}),
            ("",A::None),
            ("Увеличить\tCtrl++",A::Zoom(1)),("Уменьшить\tCtrl+-",A::Zoom(-1)),("Сбросить масштаб\tCtrl+0",A::Zoom(0)),
            ("",A::None),
            ("Исходный код\tCtrl+U",A::ViewSource),("Разработчику\tF12",A::DevTools),
            ("Диспетчер задач\tShift+Esc",A::Page(6)),
        ]);
        self.act(a)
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
                design::THEMES[design::theme_index(&self.prefs)].0.into(),
            ),
            (1, "Восстанавливать вкладки", check(self.prefs.restore)),
            (2, "Поисковая система", ENGINES[self.prefs.engine].0.into()),
            (3, "Масштаб вкладок", format!("{}%", self.prefs.zoom * 10)),
            (4, "Показ ярлыков", check(self.prefs.shortcuts)),
            (5, "Иконки сайтов", check(self.prefs.icons)),
            (6, "Профиль работы", self.prefs.mode.label().into()),
            (7, "Запись истории", check(self.prefs.history)),
            (8, "Очистить историю", format!("{}", self.history.len())),
            (9,
                "Акцент",
                design::ACCENT_NAMES[self.prefs.accent % design::ACCENTS].into(),
            ),
            (10, "Анимации", check(self.prefs.motion)),
            (11, "Стекло", check(self.prefs.glass)),
            (12,
                "Фон вкладки",
                start::name(self.prefs.wallpaper).into(),
            ),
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
            (36, "Затемнение", format!("{}%", self.prefs.dim_percent)),
            (37, "Размытие", format!("{} пкс", self.prefs.blur_radius)),
            (38, "Avello Shield", "Открыть".into()),
            (41, "Оформление сайтов",["Светлое","Системное","Тёмное"][self.prefs.site_scheme as usize%3].into()),
            (40, "Галерея тем","Открыть".into()),
            (42, "Студия Avello", "Открыть".into()),
            (43, "Боковая панель", if self.prefs.studio.rail{"Вкл."}else{"Выкл."}.into()),
            (44, "Оформление Game", if self.prefs.studio.game{"Вкл."}else{"Выкл."}.into()),
            (39, "Диспетчер задач", "Открыть".into()),
        ]
    }
    pub fn option(&mut self, j: usize) {
        if (42..=44).contains(&j){return self.studio_action([studio::Cmd::Show,studio::Cmd::Rail,studio::Cmd::Game][j-42])}
        let p = &mut self.prefs;
        match j {
            41=>{
                let next=(p.site_scheme+1)%3;
                if let Some(v)=self.tabs.iter().find_map(|t|t.web.as_ref()){
                    if website_scheme(v,next).is_err(){self.notify("Смена схемы недоступна");return;}
                }
                p.site_scheme=next;
            }
            40 => {self.theme_gallery();return;}
            0 => self.act(A::Theme),
            1 => p.restore = !p.restore,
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
            6 => {
                self.profile_mode_menu();
                return;
            }
            7 => {
                p.history = !p.history;
            }
            8 => unsafe {
                if MessageBoxW(self.h,wide("Удалить список посещений Avello Native? Закладки и данные сайтов сохранятся.").as_ptr(),wide("История").as_ptr(),MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION)==IDYES{self.history.clear();}
            },
            9 => {
                let old = self.active_colors();
                self.prefs.accent = (self.prefs.accent + 1) % design::ACCENTS;
                self.motion.start_theme(self.h, self.prefs.motion, old);
                self.theme();
                self.dirty = true;
                self.save();
                return;
            }
            10 => p.motion = !p.motion,
            11 => p.glass = !p.glass,
            12 => { self.background_menu();return }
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
            36 | 37 => { self.effect_menu(j == 36); return }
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
            22 => {
                p.preview = !p.preview;
                if !p.preview {self.preview.images.clear();self.preview.capture=None;}
            }
            _ => return,
        }
        self.dirty = true;
        self.save();
    }
    pub fn download_action(&mut self, j: usize, op: u8) {
        let Some(d) = self.downloads.get_mut(j) else {
            return;
        };
        let mut msg: Option<String> = None;
        match op {
            2 => {
                if !d.completed || !web::open_download_file(self.h, &d.path) {
                    msg = Some("Файл не найден".into());
                }
            }
            3 => {
                if d.path.as_os_str().is_empty() || !web::reveal_in_folder(self.h, &d.path) {
                    msg = Some("Папка недоступна".into());
                }
            }
            _ => {
                let cancel = op == 1;
                match &d.kind {
                    web::DownloadKind::Multi(job) => {
                        if cancel {
                            job.cancel();
                        } else if d.running {
                            job.pause();
                        } else if d.resumable {
                            if let Err(e) = job.resume() {
                                msg = Some(e);
                            }
                        }
                        d.refresh();
                    }
                    web::DownloadKind::WebView(wop) => unsafe {
                        let res = if cancel {
                            wop.Cancel()
                        } else if d.running {
                            wop.Pause()
                        } else if d.resumable {
                            wop.Resume()
                        } else {
                            return;
                        };
                        d.refresh();
                        if res.is_err() {
                            msg = Some("Действие недоступно".into());
                        }
                    },
                }
            }
        }
        if let Some(m) = msg {
            self.notify(&m);
        }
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
