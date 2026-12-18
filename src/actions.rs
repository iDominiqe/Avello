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
                    ("Дублировать", A::Duplicate(i)),
                    (
                        if self.split.is_some() {
                            "Завершить разделение"
                        } else {
                            "Открыть рядом"
                        },
                        A::Split(Some(i)),
                    ),
                    (
                        "Копировать чистую ссылку",
                        if allowed(&t.url) {
                            A::CopyClean(i)
                        } else {
                            A::None
                        },
                    ),
                    (
                        if t.muted {
                            "Включить звук"
                        } else {
                            "Отключить звук\tCtrl+M"
                        },
                        if t.web.is_some() { A::Mute(i) } else { A::None },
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
                            && i != self.active
                            && !self.split.is_some_and(|p| p.has(t.id))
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
                        if i != self.active
                            && !self.split.is_some_and(|p| p.has(t.id))
                            && t.web.is_some()
                            && !t.pinned
                        {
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
                    ("Вернуть закрытую\tCtrl+Shift+T", undo),
                    ("", A::None),
                    ("Обновить\tF5", A::Reload),
                    (
                        if self.split.is_some() {
                            "Завершить разделение\tCtrl+Shift+S"
                        } else {
                            "Две вкладки рядом\tCtrl+Shift+S"
                        },
                        A::Split(None),
                    ),
                    (
                        "Поменять местами",
                        if self.split.is_some() {
                            A::AdjustPair(0)
                        } else {
                            A::None
                        },
                    ),
                    (
                        "Копировать чистую ссылку",
                        if allowed(&self.current().url) {
                            A::CopyClean(self.active)
                        } else {
                            A::None
                        },
                    ),
                    ("Найти на странице\tCtrl+F", A::Find(3)),
                    ("Avello Shield", A::OpenPage(pages::Page::Shield)),
                    (
                        "Пароли и формы\tCtrl+Shift+P",
                        A::OpenPage(pages::Page::Passwords),
                    ),
                    (
                        "Расширения\tCtrl+Shift+E",
                        A::OpenPage(pages::Page::Extensions),
                    ),
                    ("Профили\tCtrl+Shift+U", A::OpenPage(pages::Page::Profiles)),
                    ("Все вкладки", A::OpenPage(pages::Page::Tabs)),
                    (
                        "Диспетчер задач\tShift+Esc",
                        A::OpenPage(pages::Page::Performance),
                    ),
                    ("Закладки", A::OpenPage(pages::Page::Bookmarks)),
                    ("История\tCtrl+H", A::OpenPage(pages::Page::History)),
                    ("Загрузки\tCtrl+J", A::OpenPage(pages::Page::Downloads)),
                    ("", A::None),
                    ("Увеличить\tCtrl++", A::Zoom(1)),
                    ("Уменьшить\tCtrl+-", A::Zoom(-1)),
                    ("Сбросить масштаб\tCtrl+0", A::Zoom(0)),
                    ("", A::None),
                    ("Обновление браузера", A::OpenPage(pages::Page::Updates)),
                    ("Настройки\tCtrl+,", A::OpenPage(pages::Page::Settings)),
                    ("Выход", A::Quit),
                ],
            )
        };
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
    pub fn options(&self) -> Vec<(&'static str, String)> {
        let check = |b| String::from(if b { "Вкл." } else { "Выкл." });
        vec![
            (
                "Оформление",
                if self.prefs.light {
                    "Светлое"
                } else {
                    "Тёмное"
                }
                .into(),
            ),
            ("Вернуть вкладки", check(self.prefs.restore)),
            ("Поиск", ENGINES[self.prefs.engine].0.into()),
            ("Масштаб вкладок", format!("{}%", self.prefs.zoom * 10)),
            ("Показ ярлыков", check(self.prefs.shortcuts)),
            ("Иконки сайтов", check(self.prefs.icons)),
            ("Профиль работы", self.prefs.mode.label().into()),
            ("Запись истории", check(self.prefs.history)),
            ("Очистить историю", format!("{}", self.history.len())),
            (
                "Акцент",
                design::ACCENT_NAMES[self.prefs.accent % design::ACCENTS].into(),
            ),
            ("Анимации", check(self.prefs.motion)),
            ("Стекло", check(self.prefs.glass)),
            ("Фон вкладки", start::name(self.prefs.wallpaper).into()),
            (
                "Сон вкладок",
                match self.prefs.mode {
                    policy::Mode::Fast => "Выкл.".into(),
                    policy::Mode::Gaming => "20 с".into(),
                    policy::Mode::Eco => "до 60 с".into(),
                    policy::Mode::Balanced => format!("{} мин", self.prefs.delay()),
                },
            ),
            ("Сброс режима", "Стандарт".into()),
            ("Исключения", self.prefs.exceptions.len().to_string()),
            ("Подсказки Google", check(self.prefs.google_tips)),
            ("", String::new()),
            ("", String::new()),
            ("", String::new()),
            ("", String::new()),
            ("", String::new()),
            ("", String::new()),
            ("", String::new()),
            ("Пароли и формы", "Открыть".into()),
            ("Расширения", "Открыть".into()),
            ("Профили", "Открыть".into()),
            ("Автообновление", check(self.prefs.auto_update)),
            ("Обновление браузера", "Открыть".into()),
            (
                "Частота кадров",
                if self.prefs.target_hz == 0 {
                    format!("Авто ({} Гц)", self.motion.active_hz())
                } else {
                    format!("{} Гц", self.prefs.target_hz)
                },
            ),
            (
                "Потоки загрузки",
                match self.prefs.valid_threads() {
                    1 => "1 (WebView2)".into(),
                    4 => "4 потока".into(),
                    n => format!("{n} потоков"),
                },
            ),
            ("Ярлыки", format!("{}  ·  Правка", self.prefs.tiles.len())),
            ("Процессоры", self.budget.cpu_label(self.prefs.cpu_count)),
            ("Лимит памяти", limits::ram_label(self.prefs.ram_gb)),
            ("Виджет CPU и RAM", check(self.prefs.resource_widget)),
            ("Авто-игровой", check(self.prefs.gaming)),
            ("Затемнение", format!("{}%", self.prefs.dim_percent)),
            ("Размытие", format!("{} пкс", self.prefs.blur_radius)),
        ]
    }
    pub fn visible_options(&self) -> Vec<(usize, &'static str, String)> {
        self.options()
            .into_iter()
            .enumerate()
            .filter(|(index, (name, value))| {
                pages::option_category(*index) == Some(self.settings_category)
                    && (self.settings_filter.is_empty()
                        || name.to_lowercase().contains(&self.settings_filter)
                        || value.to_lowercase().contains(&self.settings_filter))
            })
            .map(|(index, (name, value))| (index, name, value))
            .collect()
    }
    pub fn option(&mut self, j: usize) {
        let p = &mut self.prefs;
        match j {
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
            12 => {
                self.background_menu();
                return;
            }
            31 => {
                self.tiles_menu();
                return;
            }
            32 | 33 => {
                self.limit_menu(j == 32);
                return;
            }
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
            24 => {
                self.act(A::OpenPage(pages::Page::Passwords));
                return;
            }
            25 => {
                self.act(A::OpenPage(pages::Page::Extensions));
                return;
            }
            26 => {
                self.act(A::OpenPage(pages::Page::Profiles));
                return;
            }
            27 => p.auto_update = !p.auto_update,
            28 => {
                self.act(A::OpenPage(pages::Page::Updates));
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
                if p.resource_widget {
                    self.monitor.update(&self.tabs);
                }
            }
            35 => {
                p.gaming = !p.gaming;
                self.sync_game_mode();
            }
            36 | 37 => {
                self.effect_menu(j == 36);
                return;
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
            (
                policy::Mode::Fast,
                "Турбо  ·  без автосна, максимум отклика",
            ),
            (policy::Mode::Gaming, "Игровой  ·  сон 20 с, пауза миниатюр"),
        ];
        let labels: Vec<String> = modes
            .iter()
            .map(|(m, desc)| {
                format!(
                    "{}{}",
                    if self.prefs.mode == *m {
                        "✓  "
                    } else {
                        "     "
                    },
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
