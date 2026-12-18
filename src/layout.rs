use super::*;

pub struct Layout {
    pub page: R,
    pub content: R,
}

fn internal_page(page: pages::Page, w: i32, h: i32) -> Layout {
    Layout {
        page: R(6, 76, w - 12, h - 82),
        content: if page == pages::Page::Settings {
            R(250, 76, w - 256, h - 82)
        } else {
            R(16, 76, w - 32, h - 82)
        },
    }
}

impl Browser {
    pub fn geometry(&self) -> Layout {
        if let Some(internal) = pages::Page::parse(&self.current().url) {
            return internal_page(internal, self.w, self.hgt);
        }

        let mut page = R(6, 76, self.w - 12, self.hgt - 82);
        if self.has_password_offer() || self.has_update_banner() {
            page.1 += 44;
            page.3 = (page.3 - 44).max(1);
        }
        if self.has_find_bar() {
            page.1 += 38;
            page.3 = (page.3 - 38).max(1);
        }
        Layout {
            page,
            content: R::default(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn internal_pages_use_full_width_except_settings_navigation() {
        let settings = internal_page(pages::Page::Settings, 1200, 800);
        assert_eq!(settings.page, R(6, 76, 1188, 718));
        assert_eq!(settings.content, R(250, 76, 944, 718));

        let history = internal_page(pages::Page::History, 1200, 800);
        assert_eq!(history.page, R(6, 76, 1188, 718));
        assert_eq!(history.content, R(16, 76, 1168, 718));
    }
}
