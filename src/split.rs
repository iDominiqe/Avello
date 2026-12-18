use super::*;

// Keep the two positions independent of the selected tab and of tab reordering.
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    pub ids: [u64; 2],
    pub ratio: i32,
    pub stacked: bool,
    pub dragging: bool,
}
impl Pair {
    pub fn has(self, id: u64) -> bool {
        self.ids.contains(&id)
    }
    pub fn vertical(self, area: R) -> bool {
        self.stacked || area.2 < 660
    }
    pub fn parts(self, area: R) -> [R; 3] {
        let R(x, y, w, h) = area;
        let stacked = self.vertical(area);
        let size = if stacked { h } else { w };
        let gap = 10.min((size - 2).max(0));
        let room = (size - gap).max(2);
        let min = (if stacked { 142 } else { 280 }).min(room / 2);
        let a = (room * self.ratio / 1000).clamp(min, room - min);
        let b = room - a;
        if stacked {
            [R(x, y, w, a), R(x, y + a + gap, w, b), R(x, y + a, w, gap)]
        } else {
            [R(x, y, a, h), R(x + a + gap, y, b, h), R(x + a, y, gap, h)]
        }
    }
    pub fn resize(&mut self, area: R, x: i32, y: i32) {
        let (dist, length) = if self.vertical(area) {
            (y - area.1, area.3)
        } else {
            (x - area.0, area.2)
        };
        self.ratio = ((dist - 5) * 1000 / (length - 10).max(1)).clamp(150, 850);
    }
}
impl Browser {
    pub fn physical(&self, R(x, y, w, h): R) -> R {
        let (l, t) = (self.px(x), self.px(y));
        R(
            l,
            t,
            (self.px(x + w) - l).max(1),
            (self.px(y + h) - t).max(1),
        )
    }
    pub fn split_action(&mut self, other: Option<usize>) {
        if let Some(pair) = self.split.take() {
            for t in &mut self.tabs {
                if pair.has(t.id) {
                    t.idle = Instant::now();
                }
            }
            self.activate(self.active);
            self.redraw();
            return;
        }
        if self.current().web.is_none() || !allowed(&self.current().url) {
            self.notify("Откройте сайт в активной вкладке");
            return;
        }
        let candidate = other.filter(|&i| i != self.active).or_else(|| {
            (1..self.tabs.len())
                .map(|n| (self.active + n) % self.tabs.len())
                .find(|&i| allowed(&self.tabs[i].url))
        });
        let Some(i) = candidate.filter(|&i| self.tabs.get(i).is_some_and(|t| allowed(&t.url)))
        else {
            self.notify("Откройте два сайта в разных вкладках");
            return;
        };
        if self.tabs[i].web.is_none() {
            self.create_view(i, self.tabs[i].url.clone());
        }
        if self.tabs[i].web.is_none() {
            return;
        }
        self.split = Some(Pair {
            ids: [self.current().id, self.tabs[i].id],
            ratio: 500,
            stacked: false,
            dragging: false,
        });
        self.tabs[i].visited = true;
        self.tabs[i].wake();
        self.activate(self.active);
        self.redraw();
    }
    // GotFocus arrives after WebView2 has handled the click. Leave focus in the
    // document, in particular when the user clicked an editable field.
    pub fn pane_focus(&mut self, id: u64) {
        if self.current().id == id || !self.split.is_some_and(|p| p.has(id)) {
            return;
        }
        let Some(i) = self.tabs.iter().position(|t| t.id == id) else {
            return;
        };
        self.clear_find_highlights(self.current());
        self.tabs[self.active].idle = Instant::now();
        self.active = i;
        self.address();
        self.motion
            .sync_loading(self.h, self.prefs.motion, self.current().busy);
        self.layout(false);
        if self.has_find_bar() && !self.find.query.is_empty() {
            self.run_find(0)
        }
        self.dirty = true;
        self.redraw()
    }
    pub fn adjust_pair(&mut self, op: usize) {
        let Some(p) = self.split.as_mut() else { return };
        match op {
            0 => p.ids.swap(0, 1),
            1 => p.stacked = !p.stacked,
            2 => p.ratio = 500,
            _ => return,
        }
        self.layout(true);
        self.redraw();
    }
    pub fn pair_menu(&mut self) {
        let Some(p) = self.split else { return };
        let a = actions::choose(
            self.h,
            &[
                ("Поменять местами", A::AdjustPair(0)),
                (
                    if p.stacked {
                        "Рядом"
                    } else {
                        "Друг под другом"
                    },
                    if self.geometry().page.2 >= 660 {
                        A::AdjustPair(1)
                    } else {
                        A::None
                    },
                ),
                ("Выровнять размеры", A::AdjustPair(2)),
                ("Завершить разделение", A::Split(None)),
            ],
        );
        if a != A::None {
            self.act(a)
        }
    }
    pub fn copy_clean(&mut self, i: usize) {
        let Some((link, removed)) = self.tabs.get(i).and_then(|t| clean_link(&t.url)) else {
            self.notify("Нет ссылки для копирования");
            return;
        };
        if passwords::copy_to_clipboard(self.h, &link).is_none() {
            self.notify("Буфер обмена недоступен");
            return;
        }
        self.passwords.clipboard_seq = None;
        self.notify(if removed {
            "Ссылка скопирована без меток"
        } else {
            "Ссылка скопирована без изменений"
        })
    }
}

// Keep untouched query components byte-for-byte, including escaping and duplicates.
fn clean_link(raw: &str) -> Option<(String, bool)> {
    let u = url::Url::parse(raw).ok()?;
    if !allowed(raw)
        || !u.username().is_empty()
        || u.password().is_some()
        || raw.chars().any(char::is_control)
    {
        return None;
    }
    let original = || Some((raw.to_owned(), false));
    let (base, fragment) = raw
        .split_once('#')
        .map_or((raw, ""), |(head, _)| (head, &raw[head.len()..]));
    let Some((path, query)) = base.split_once('?') else {
        return original();
    };
    let mut kept = Vec::new();
    let mut changed = false;
    for part in query.split('&') {
        let key = part.split('=').next()?.to_ascii_lowercase();
        if matches!(
            key.as_str(),
            "sig"
                | "signature"
                | "x-amz-signature"
                | "x-goog-signature"
                | "oauth_signature"
                | "token"
                | "access_token"
                | "code"
                | "policy"
                | "hmac"
                | "expires"
        ) {
            return original();
        }
        if key.starts_with("utm_")
            || matches!(
                key.as_str(),
                "fbclid"
                    | "gclid"
                    | "dclid"
                    | "msclkid"
                    | "yclid"
                    | "gbraid"
                    | "wbraid"
                    | "mc_cid"
                    | "mc_eid"
                    | "igshid"
            )
        {
            changed = true
        } else {
            kept.push(part)
        }
    }
    if !changed {
        return original();
    }
    let params = if kept.is_empty() {
        String::new()
    } else {
        format!("?{}", kept.join("&"))
    };
    Some((format!("{path}{params}{fragment}"), true))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fits() {
        for w in [360, 659, 660, 1281, 2560] {
            for stacked in [false, true] {
                let area = R(47, 76, w, 415);
                let mut p = Pair {
                    ids: [5, 11],
                    ratio: 500,
                    stacked,
                    dragging: false,
                };
                for v in [-900, 150, 630, 10000] {
                    p.resize(area, v, v);
                    let [a, b, g] = p.parts(area);
                    assert!(a.2 >= 280 && b.2 >= 280 && a.3 >= 142 && b.3 >= 142);
                    assert_eq!(a.2 * a.3 + b.2 * b.3 + g.2 * g.3, w * 415);
                    assert_eq!((b.0 + b.2, b.1 + b.3), (47 + w, 491));
                    assert!(a.0 + a.2 <= b.0 || a.1 + a.3 <= b.1);
                }
            }
        }
    }
    #[test]
    fn copy_links() {
        assert_eq!(
            clean_link("https://example.org/?a=1&UTM_Source=x&b=%2f+z&a=2&gclid=abc#id").unwrap(),
            ("https://example.org/?a=1&b=%2f+z&a=2#id".into(), true)
        );
        assert_eq!(
            clean_link("https://example.org/?fbclid=x#ref?utm_term=x")
                .unwrap()
                .0,
            "https://example.org/#ref?utm_term=x"
        );
        for raw in [
            "https://x.org/?utm_medium=a&X-Amz-Signature=123",
            "https://x.org/?ref=1&v=id&t=3",
            "https://x.org/?code=x&utm_a=y",
        ] {
            assert_eq!(clean_link(raw).unwrap(), (raw.to_owned(), false))
        }
        for raw in [
            "file:///data",
            "https://user:secret@x.org/",
            "javascript:alert(1)",
        ] {
            assert!(clean_link(raw).is_none())
        }
    }
}
