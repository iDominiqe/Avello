//! Actions for the history, bookmarks and all-tabs pages.
use super::*;

pub fn remove_link(links: &mut Links, index: usize) -> Option<(String, String)> {
    (index < links.len()).then(|| links.remove(index))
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
                    self.marks.insert(index, removed);
                    self.link_search.invalidate(1);
                    self.notify("Ошибка записи закладок");
                } else {
                    self.notify("Закладка удалена");
                }
            }
            2 => {
                // The periodical backup still has the removed entry, so
                // replace it with the current snapshot as well.
                self.recovery.force_backup();
                self.dirty = true;
                self.save();
                if !self.dirty {
                    self.notify("Запись удалена из истории");
                }
            }
            _ => {}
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
}
