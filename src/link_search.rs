//! Local search for the history, bookmarks and all-tabs pages.
use super::*;

#[derive(Default)]
pub struct LinkSearch {
    queries: [String; 3],
    rows: [Option<Arc<[usize]>>; 2],
}

fn slot(page: u8) -> Option<usize> {
    match page {
        1 => Some(0),
        2 => Some(1),
        3 => Some(2),
        _ => None,
    }
}

impl LinkSearch {
    pub fn query(&self, page: u8) -> &str {
        slot(page).map_or("", |i| self.queries[i].as_str())
    }

    pub fn set_query(&mut self, page: u8, query: String) {
        if let Some(i) = slot(page) {
            if self.queries[i] != query {
                self.queries[i] = query;
                if let Some(row) = self.rows.get_mut(i) {
                    *row = None;
                }
            }
        }
    }

    pub fn invalidate(&mut self, page: u8) {
        if let Some(i) = slot(page).filter(|i| *i < self.rows.len()) {
            self.rows[i] = None;
        }
    }

    // Indices refer to the original list, so opening a filtered row uses the
    // same action as opening the unfiltered entry.
    pub fn rows(&mut self, page: u8, links: &Links) -> Arc<[usize]> {
        let Some(i) = slot(page) else {
            return Arc::default();
        };
        if i >= self.rows.len() {
            return Arc::default();
        }
        Arc::clone(self.rows[i].get_or_insert_with(|| {
            let query = self.queries[i].trim().to_lowercase();
            links
                .iter()
                .enumerate()
                .filter_map(|(index, (title, url))| {
                    (query.is_empty()
                        || title.to_lowercase().contains(&query)
                        || url.to_lowercase().contains(&query))
                    .then_some(index)
                })
                .collect::<Vec<_>>()
                .into()
        }))
    }

    // Tab titles and URLs change independently of this cache. Filtering the
    // live list keeps results correct after navigation and costs less than
    // invalidating from every tab mutation site.
    pub fn tab_rows(query: &str, tabs: &[Tab]) -> Arc<[usize]> {
        let query = query.trim().to_lowercase();
        tabs.iter()
            .enumerate()
            .filter_map(|(index, tab)| {
                (query.is_empty()
                    || tab.title.to_lowercase().contains(&query)
                    || tab.url.to_lowercase().contains(&query))
                .then_some(index)
            })
            .collect::<Vec<_>>()
            .into()
    }
}

impl Browser {
    pub fn link_rows(&mut self) -> Arc<[usize]> {
        let page = self.internal_page;
        let links = if page == 1 {
            &self.marks
        } else {
            &self.history
        };
        self.link_search.rows(page, links)
    }
    pub fn tab_rows(&self) -> Arc<[usize]> {
        LinkSearch::tab_rows(self.link_search.query(3), &self.tabs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn searches_titles_and_urls_and_preserves_original_indices() {
        let links = vec![
            ("Первый".into(), "https://example.org".into()),
            ("Книга".into(), "https://books.example".into()),
        ];
        let mut search = LinkSearch::default();
        search.set_query(1, " КНИГА ".into());
        assert_eq!(&*search.rows(1, &links), &[1]);
        search.set_query(1, "EXAMPLE".into());
        assert_eq!(&*search.rows(1, &links), &[0, 1]);
        search.set_query(2, "нет".into());
        assert!(search.rows(2, &links).is_empty());
        assert_eq!(&*search.rows(1, &links), &[0, 1]);
    }

    #[test]
    fn cached_rows_are_rebuilt_after_list_changes() {
        let mut links = vec![("One".into(), "https://one.test".into())];
        let mut search = LinkSearch::default();
        let first = search.rows(2, &links);
        assert!(Arc::ptr_eq(&first, &search.rows(2, &links)));
        links.insert(0, ("Two".into(), "https://two.test".into()));
        search.invalidate(2);
        assert_eq!(&*search.rows(2, &links), &[0, 1]);
        assert_eq!(&*first, &[0]);
    }

    #[test]
    fn searches_all_tabs_by_title_and_address() {
        let mut tabs = vec![Tab::blank(1), Tab::blank(2), Tab::blank(3)];
        tabs[0].title = "Документация Rust".into();
        tabs[0].url = "https://doc.rust-lang.org/".into();
        tabs[1].title = "Новости".into();
        tabs[1].url = "https://example.org/news".into();
        tabs[2].title = "Работа".into();
        tabs[2].url = "https://rust-lang.org/".into();
        assert_eq!(&*LinkSearch::tab_rows("rust", &tabs), &[0, 2]);
        assert_eq!(&*LinkSearch::tab_rows(" НОВОСТИ ", &tabs), &[1]);
        assert_eq!(&*LinkSearch::tab_rows("example.org", &tabs), &[1]);
        assert!(LinkSearch::tab_rows("нет такой", &tabs).is_empty());
        assert_eq!(&*LinkSearch::tab_rows("  ", &tabs), &[0, 1, 2]);
    }

    #[test]
    fn tab_search_has_its_own_query() {
        let mut search = LinkSearch::default();
        search.set_query(1, "закладка".into());
        search.set_query(3, "вкладка".into());
        assert_eq!(search.query(1), "закладка");
        assert_eq!(search.query(3), "вкладка");
        // The tab query must not populate the cached links of another page.
        let links = vec![("Другое".into(), "https://other.test".into())];
        assert!(search.rows(1, &links).is_empty());
        assert!(search.rows(3, &links).is_empty());
        search.set_query(1, "другое".into());
        assert_eq!(&*search.rows(1, &links), &[0]);
    }
}
