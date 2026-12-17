use super::*;
fn choose(h: HWND, items: &[(&str, A)]) -> A {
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
                    ("Все вкладки", A::Panel(3)),
                    ("Закладки", A::Panel(1)),
                    ("История\tCtrl+H", A::Panel(2)),
                    ("Загрузки\tCtrl+J", A::Panel(4)),
                    ("", A::None),
                    ("Увеличить\tCtrl++", A::Zoom(1)),
                    ("Уменьшить\tCtrl+-", A::Zoom(-1)),
                    ("Сбросить масштаб\tCtrl+0", A::Zoom(0)),
                    ("", A::None),
                    ("Настройки\tCtrl+,", A::Panel(5)),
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
            ("Быстрые ссылки", check(self.prefs.shortcuts)),
            ("Иконки сайтов", check(self.prefs.icons)),
            ("Экономия памяти", check(self.prefs.saver)),
            ("Запись истории", check(self.prefs.history)),
            ("Очистить историю", format!("{}", self.history.len())),
            (
                "Акцент",
                ["Мята", "Сирень", "Небо", "Персик"][self.prefs.accent].into(),
            ),
            ("Анимации", check(self.prefs.motion)),
            ("Стекло", check(self.prefs.glass)),
            (
                "Пейзаж",
                ["Сумерки", "Лагуна", "Янтарь"][self.prefs.wallpaper].into(),
            ),
        ]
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
                p.saver = !p.saver;
                for (i, t) in self.tabs.iter().enumerate() {
                    if i != self.active {
                        if let Some(v) = &t.web {
                            let _ = v.set_memory_usage_level(if p.saver {
                                wry::MemoryUsageLevel::Low
                            } else {
                                wry::MemoryUsageLevel::Normal
                            });
                        }
                    }
                }
            }
            7 => {
                p.history = !p.history;
            }
            8 => unsafe {
                if MessageBoxW(self.h,wide("Удалить список посещений Avello Native? Закладки и данные сайтов сохранятся.").as_ptr(),wide("История").as_ptr(),MB_YESNO|MB_DEFBUTTON2|MB_ICONQUESTION)==IDYES{self.history.clear();}
            },
            9 => {
                p.accent = (p.accent + 1) % 4;
                self.theme()
            }
            10 => p.motion = !p.motion,
            11 => p.glass = !p.glass,
            12 => {
                p.wallpaper = (p.wallpaper + 1) % 3;
                self.scene = landscape::wallpaper(p.wallpaper)
            }
            _ => return,
        }
        self.dirty = true;
        self.save();
    }
    pub fn download_action(&mut self, j: usize, cancel: bool) {
        let Some(d) = self.downloads.get_mut(j) else {
            return;
        };
        unsafe {
            let res = if cancel {
                d.op.Cancel()
            } else if d.running {
                d.op.Pause()
            } else if d.resumable {
                d.op.Resume()
            } else {
                return;
            };
            d.refresh();
            if res.is_err() {
                self.notify("Действие недоступно");
            }
        }
    }
}
