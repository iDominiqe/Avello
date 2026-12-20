//! Local search for the history and bookmarks pages.
use super::*;

#[derive(Default)]
pub struct LinkSearch {
    queries: [String; 2],
    rows: [Option<Arc<[usize]>>; 2],
}

fn slot(page: u8) -> Option<usize> {
    match page {
        1 => Some(0),
        2 => Some(1),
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
                self.rows[i] = None;
            }
        }
    }

    pub fn invalidate(&mut self, page: u8) {
        if let Some(i) = slot(page) {
            self.rows[i] = None;
        }
    }

    // Indices refer to the original list, so opening a filtered row uses the
    // same action as opening the unfiltered entry.
    pub fn rows(&mut self, page: u8, links: &Links) -> Arc<[usize]> {
        let Some(i) = slot(page) else {
            return Arc::default();
        };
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
}
