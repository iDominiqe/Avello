//! Actions for the history, bookmarks and all-tabs pages.
use super::*;

pub fn remove_link(links: &mut Links, index: usize) -> Option<(String, String)> {
    (index < links.len()).then(|| links.remove(index))
}

pub fn restore_link(links: &mut Links, index: usize, entry: (String, String)) -> usize {
    let index = index.min(links.len());
    links.insert(index, entry);
    index
}

impl Browser {
    pub fn link_context_menu(&mut self, page: u8, index: usize) {
        let exists = match page {
            1 => index < self.marks.len(),
            2 => index < self.history.len(),
            _ => false,
        };
        if !exists {
            return;
        }
        let mut items: Vec<(&str, A)> = vec![("Открыть в новой вкладке", A::Item(index))];
        if page == 1 {
            items.push(("Изменить…", A::LinkEdit(index)));
        }
        items.push(("Копировать ссылку", A::CopyLink(page, index)));
        items.push(("", A::None));
        items.push((
            if page == 1 {
                "Удалить закладку"
            } else {
                "Удалить из истории"
            },
            A::LinkRemove(page, index),
        ));
        let choice = actions::choose(self.h, &items);
        if choice != A::None {
            self.act(choice);
        }
    }

    pub fn edit_bookmark(&mut self, index: usize) {
        let Some((title, url)) = self.marks.get(index).cloned() else {
            return;
        };
        let initial = start::Tile { title, url };
        let Some(tile) = extensions::prompt_tile(self.h, &self.prefs, Some(&initial), None) else {
            return;
        };
        let Some(old) = self.marks.get(index).cloned() else {
            return;
        };
        if old == (tile.title.clone(), tile.url.clone()) {
            return;
        }
        self.marks[index] = (tile.title, tile.url);
        self.link_search.invalidate(1);
        if self.recovery.save_marks(&self.marks).is_err() {
            // Keep the visible list and bookmarks.json in agreement.
            self.marks[index] = old;
            self.link_search.invalidate(1);
            self.notify("Ошибка записи закладок");
        } else {
            self.notify("Закладка изменена");
        }
        self.redraw();
    }

    pub fn remove_link_entry(&mut self, page: u8, index: usize) {
        let Some(removed) = (match page {
            1 => remove_link(&mut self.marks, index),
            2 => remove_link(&mut self.history, index),
            _ => None,
        }) else {
            return;
        };
        self.link_search.invalidate(page);
        match page {
            1 => {
                if self.recovery.save_marks(&self.marks).is_err() {
                    restore_link(&mut self.marks, index, removed);
                    self.link_search.invalidate(1);
                    self.notify("Ошибка записи закладок");
                } else {
                    self.notify_link_undo(
                        "Закладка удалена",
                        page,
                        index,
                        removed,
                    );
                }
            }
            2 => {
                // The periodical backup still has the removed entry, so
                // replace it with the current snapshot as well.
                self.recovery.force_backup();
                self.dirty = true;
                self.save();
                if !self.dirty {
                    self.notify_link_undo(
                        "Запись удалена",
                        page,
                        index,
                        removed,
                    );
                }
            }
            _ => {}
        }
        self.redraw();
    }

    pub fn undo_link_removal(&mut self) {
        let Some(removed) = self.link_undo.take() else {
            return;
        };
        if Instant::now() >= removed.expires {
            self.notify("Срок отмены истёк");
            return;
        }
        match removed.page {
            1 => {
                let index = restore_link(&mut self.marks, removed.index, removed.entry);
                self.link_search.invalidate(1);
                if self.recovery.save_marks(&self.marks).is_err() {
                    remove_link(&mut self.marks, index);
                    self.link_search.invalidate(1);
                    self.notify("Не удалось восстановить закладку");
                } else {
                    self.notify("Закладка восстановлена");
                }
            }
            2 => {
                // The user may have visited the same URL during the undo window.
                if !self.history.iter().any(|(_, url)| *url == removed.entry.1) {
                    restore_link(&mut self.history, removed.index.min(499), removed.entry);
                    self.history.truncate(500);
                }
                self.link_search.invalidate(2);
                self.recovery.force_backup();
                self.dirty = true;
                self.save();
                if !self.dirty {
                    self.notify("Запись восстановлена");
                }
            }
            _ => return,
        }
        self.redraw();
    }

    pub fn copy_link_entry(&mut self, page: u8, index: usize) {
        let url = match page {
            1 => self.marks.get(index).map(|entry| entry.1.clone()),
            2 => self.history.get(index).map(|entry| entry.1.clone()),
            _ => None,
        };
        let Some(url) = url else {
            return;
        };
        if passwords::copy_to_clipboard(self.h, &url).is_some() {
            self.notify("Ссылка скопирована");
        } else {
            self.notify("Не удалось скопировать ссылку");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn removing_a_link_preserves_neighbours_and_rejects_stale_indices() {
        let mut links = vec![
            ("Первый".into(), "https://one.test/".into()),
            ("Второй".into(), "https://two.test/".into()),
            ("Третий".into(), "https://three.test/".into()),
        ];
        assert_eq!(
            remove_link(&mut links, 1),
            Some(("Второй".into(), "https://two.test/".into()))
        );
        assert_eq!(links.len(), 2);
        assert_eq!(links[0].0, "Первый");
        assert_eq!(links[1].0, "Третий");
        assert_eq!(remove_link(&mut links, 2), None);
        assert_eq!(links.len(), 2);
        assert_eq!(remove_link(&mut links, 0).unwrap().0, "Первый");
        assert_eq!(links.len(), 1);
    }

    #[test]
    fn undo_restores_a_removed_link_at_its_original_position() {
        let mut links = vec![
            ("Первый".into(), "https://one.test/".into()),
            ("Третий".into(), "https://three.test/".into()),
        ];
        restore_link(&mut links, 1, ("Второй".into(), "https://two.test/".into()));
        assert_eq!(
            links.iter().map(|(title, _)| title.as_str()).collect::<Vec<_>>(),
            ["Первый", "Второй", "Третий"]
        );
        restore_link(&mut links, usize::MAX, ("Последний".into(), "https://last.test/".into()));
        assert_eq!(links.last().unwrap().0, "Последний");
    }
}
