use super::*;

pub const CLEAR_SCRIPT: &str = r#"(() => {
    try {
        if (window.CSS && CSS.highlights) {
            CSS.highlights.delete('avello-find');
            CSS.highlights.delete('avello-find-active');
        }
        window.__avelloFind = null;
    } catch {}
})()"#;

pub fn build_search_script(query: &str, step: i32) -> String {
    let q_json = serde_json::to_string(query).unwrap_or_else(|_| "\"\"".into());
    format!(
        r#"(() => {{
    const q = {q_json};
    const step = {step};
    if (document.head && !document.getElementById('avello-find-style')) {{
        const st = document.createElement('style');
        st.id = 'avello-find-style';
        st.textContent = '::highlight(avello-find){{background-color:rgba(255,212,59,0.42);color:inherit}}::highlight(avello-find-active){{background-color:rgba(255,136,0,0.88);color:#10141f}}';
        document.head.appendChild(st);
    }}
    const clearHL = () => {{
        if (window.CSS && CSS.highlights) {{
            CSS.highlights.delete('avello-find');
            CSS.highlights.delete('avello-find-active');
        }}
    }};
    if (!q || !document.body) {{
        clearHL();
        window.__avelloFind = null;
        return '0/0';
    }}
    const needle = q.toLowerCase();
    let state = window.__avelloFind;
    const reuse = state && state.q === needle && step !== 0 && state.ranges.length > 0 && state.ranges[0].startContainer?.isConnected;
    let ranges;
    let idx = 0;
    if (reuse) {{
        ranges = state.ranges;
        idx = ((state.idx + step) % ranges.length + ranges.length) % ranges.length;
    }} else {{
        ranges = [];
        const skip = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'TEXTAREA']);
        const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
        let node;
        while ((node = walker.nextNode()) && ranges.length < 2000) {{
            const el = node.parentElement;
            if (!el || skip.has(el.tagName)) continue;
            const text = node.nodeValue;
            if (!text || text.length < needle.length) continue;
            const lower = text.toLowerCase();
            let hit = lower.indexOf(needle);
            // Avoid forcing layout for the thousands of unrelated text nodes.
            if (hit < 0 || !el.getClientRects().length) continue;
            while (hit >= 0 && ranges.length < 2000) {{
                const r = document.createRange();
                r.setStart(node, hit);
                r.setEnd(node, hit + q.length);
                ranges.push(r);
                hit = lower.indexOf(needle, hit + needle.length);
            }}
        }}
        if (step < 0 && ranges.length > 0) idx = ranges.length - 1;
    }}
    window.__avelloFind = {{ q: needle, ranges, idx }};
    clearHL();
    if (!ranges.length) return '0/0';
    const active = ranges[idx];
    if (window.CSS && CSS.highlights) {{
        CSS.highlights.set('avello-find', new Highlight(...ranges));
        CSS.highlights.set('avello-find-active', new Highlight(active));
    }}
    try {{
        active.startContainer.parentElement?.scrollIntoView({{ block: 'center', inline: 'nearest' }});
    }} catch {{}}
    return `${{idx + 1}}/${{ranges.length}}`;
}})()"#
    )
}

pub fn parse_counts(raw: &str) -> Option<(usize, usize)> {
    let inner = serde_json::from_str::<String>(raw)
        .ok()
        .unwrap_or_else(|| raw.trim().trim_matches('"').to_owned());
    let (cur, tot) = inner.split_once('/')?;
    let cur = cur.trim().parse::<usize>().ok()?;
    let tot = tot.trim().parse::<usize>().ok()?;
    Some((cur, tot))
}

#[derive(Default)]
pub struct State {
    pub edit: HWND,
    pub open: bool,
    pub query: String,
    pub current: usize,
    pub total: usize,
    pub generation: u64,
}

impl State {
    pub fn new(edit: HWND) -> Self {
        Self {
            edit,
            ..Default::default()
        }
    }
}

impl Browser {
    pub fn has_find_bar(&self) -> bool {
        self.find.open && self.current().web.is_some()
    }

    pub fn clear_find_highlights(&self, tab: &Tab) {
        if !self.find.open {
            return;
        }
        if let Some(v) = &tab.web {
            let _ = v.evaluate_script(CLEAR_SCRIPT);
        }
    }

    pub fn find_action(&mut self, op: u8) {
        match op {
            0 => {
                if !self.find.open {
                    return;
                }
                self.find.open = false;
                self.find.current = 0;
                self.find.total = 0;
                self.find.generation = self.find.generation.wrapping_add(1);
                if let Some(v) = &self.current().web {
                    let _ = v.evaluate_script(CLEAR_SCRIPT);
                    let _ = v.focus();
                } else {
                    unsafe {
                        SetFocus(self.h);
                    }
                }
                self.layout(false);
            }
            1 | 2 => {
                if !self.has_find_bar() {
                    return;
                }
                let step = if op == 1 { -1 } else { 1 };
                self.run_find(step);
            }
            3 => {
                if self.current().web.is_none() {
                    self.notify("Откройте сайт для поиска");
                    return;
                }
                let was_open = self.find.open;
                self.find.open = true;
                if !was_open {
                    self.layout(false);
                }
                unsafe {
                    SetFocus(self.find.edit);
                    SendMessageW(self.find.edit, EM_SETSEL, 0, -1);
                }
                if !self.find.query.is_empty() && !was_open {
                    self.run_find(0);
                }
            }
            _ => {}
        }
    }

    pub fn find_query_changed(&mut self) {
        unsafe {
            let h = self.find.edit;
            let len = GetWindowTextLengthW(h);
            let mut buf = vec![0u16; len.max(0) as usize + 1];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
            self.find.query = String::from_utf16_lossy(&buf[..n.max(0) as usize]);
        }
        if self.has_find_bar() {
            self.run_find(0);
        }
    }

    pub fn run_find(&mut self, step: i32) {
        if self.current().web.is_none() {
            self.find.current = 0;
            self.find.total = 0;
            return;
        }
        if self.find.query.is_empty() {
            self.find.current = 0;
            self.find.total = 0;
            self.find.generation = self.find.generation.wrapping_add(1);
            if let Some(v) = &self.tabs[self.active].web {
                let _ = v.evaluate_script(CLEAR_SCRIPT);
            }
            return;
        }
        self.find.generation = self.find.generation.wrapping_add(1);
        let gen = self.find.generation;
        let tab_id = self.tabs[self.active].id;
        let hwnd = self.h as usize;
        let script = build_search_script(&self.find.query, step);
        if let Some(v) = &self.tabs[self.active].web {
            let _ = v.evaluate_script_with_callback(&script, move |raw| {
                let (cur, tot) = parse_counts(&raw).unwrap_or((0, 0));
                send(hwnd as HWND, Event::FindResult(tab_id, gen, cur, tot));
            });
        }
    }

    pub fn on_find_result(&mut self, tab_id: u64, gen: u64, cur: usize, tot: usize) {
        if tab_id == self.current().id && gen == self.find.generation {
            self.find.current = cur;
            self.find.total = tot;
        }
    }
}

#[cfg(test)]
pub fn verify_runtime(view: &WebView, wait: impl Fn(&std::sync::atomic::AtomicBool)) {
    use std::sync::{
        atomic::{AtomicBool, Ordering::SeqCst},
        Arc, Mutex,
    };

    let ready = Arc::new(AtomicBool::new(false));
    let out = Arc::new(Mutex::new(String::new()));
    let eval = |script: &str| -> String {
        ready.store(false, SeqCst);
        let flag = ready.clone();
        let res = out.clone();
        view.evaluate_script_with_callback(script, move |s| {
            *res.lock().unwrap() = s;
            flag.store(true, SeqCst);
        })
        .unwrap();
        wait(&ready);
        out.lock().unwrap().clone()
    };

    eval(
        "document.body.innerHTML='<p>Avello fast browser</p><p>AVELLO native shell</p><p>Try avello today</p><span style=\"display:none\">Avello hidden</span>';",
    );
    assert_eq!(parse_counts(&eval(&build_search_script("Avello", 0))), Some((1, 3)));
    assert_eq!(parse_counts(&eval(&build_search_script("Avello", 1))), Some((2, 3)));
    assert_eq!(parse_counts(&eval(&build_search_script("Avello", 1))), Some((3, 3)));
    assert_eq!(parse_counts(&eval(&build_search_script("Avello", 1))), Some((1, 3)));
    assert_eq!(parse_counts(&eval(&build_search_script("Avello", -1))), Some((3, 3)));
    eval(CLEAR_SCRIPT);
    assert_eq!(eval("window.__avelloFind === null"), "true");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_counts_valid_and_invalid() {
        assert_eq!(parse_counts(r#""3/14""#), Some((3, 14)));
        assert_eq!(parse_counts("0/0"), Some((0, 0)));
        assert_eq!(parse_counts("null"), None);
        assert_eq!(parse_counts(""), None);
    }

    #[test]
    fn search_script_escapes_special_and_cyrillic() {
        let script = build_search_script("привет \"мир\" \\ тест", 1);
        assert!(script.contains(r#"const q = "привет \"мир\" \\ тест";"#));
        assert!(script.contains("const step = 1;"));
    }
}
