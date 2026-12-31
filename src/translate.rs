//! Built-in Google Translate webpage translator.
//! Injects a reversible DOM text walker on demand and translates batches over WinHTTP.
use super::*;
use serde::Deserialize;
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex, Weak};
use webview2_com::WebMessageReceivedEventHandler;
use windows_sys::Win32::Foundation::HWND;
use wry::WebView;
mod local;
pub use local::installed as local_installed;

const SCRIPT: &str = include_str!("translate.js");
const SEP: &str = "\n§§§\n";
const MAX_BATCH_ITEMS: usize = 16;
const MAX_BATCH_ENCODED: usize = 1150;
const MAX_WORKERS: usize = 3;
const MAX_QUEUED: usize = 256;
pub const READY: u32 = WM_APP + 12;
const MAX_RESPONSE_BYTES: usize = 256 * 1024;

pub const TARGETS: &[(&str, &str)] = &[
    ("ru", "Русский"),
    ("en", "English"),
    ("de", "Deutsch"),
    ("es", "Español"),
    ("fr", "Français"),
    ("uk", "Українська"),
    ("pl", "Polski"),
    ("pt", "Português"),
    ("it", "Italiano"),
    ("tr", "Türkçe"),
    ("ja", "日本語"),
    ("zh-CN", "中文"),
];

#[derive(Default)]
pub struct TabState {
    pub active: bool,
    pub target: Option<String>,
    pub source: Option<String>,
    pub job: u64,
    pub nonce: String,
    pub pending: usize,
    pub applied: usize,
    pub failed: usize,
    pub notified: bool,
    pub local: Option<bool>,
    pub install: bool,
    inbox: Option<Arc<Mutex<Vec<Reply>>>>,
}

impl TabState {
    pub fn reset(&mut self) {
        // Dropping the only long-lived strong reference cancels queued work
        // and prevents a late reply from affecting a subsequent document.
        self.inbox = None;
        self.local = None;
        self.install = false;
        self.active = false;
        self.target = None;
        self.source = None;
        self.pending = 0;
        self.applied = 0;
        self.failed = 0;
        self.notified = false;
        self.job = self.job.wrapping_add(1);
    }
}

pub fn default_target(ui: i18n::Lang) -> &'static str {
    match ui {
        i18n::Lang::Ru => "ru",
        i18n::Lang::En => "en",
        i18n::Lang::De => "de",
        i18n::Lang::Es => "es",
        i18n::Lang::Fr => "fr",
    }
}

pub fn target_name(code: &str) -> &'static str {
    TARGETS
        .iter()
        .find(|(c, _)| *c == code)
        .map_or("English", |(_, name)| *name)
}

pub fn target_display(code: &str) -> String {
    let base = target_name(code);
    match code {
        "ru" => i18n::tr("Русский").into_owned(),
        "uk" => i18n::tr("Українська").into_owned(),
        "pl" => i18n::tr("Polski").into_owned(),
        "zh-CN" => i18n::tr("Китайский").into_owned(),
        _ => base.to_string(),
    }
}

pub fn start_script(nonce: &str, job: u64, target: &str) -> String {
    let n = serde_json::to_string(nonce).unwrap_or_else(|_| "\"\"".into());
    let t = serde_json::to_string(target).unwrap_or_else(|_| "\"ru\"".into());
    format!("{SCRIPT}\nwindow.__avelloTr && window.__avelloTr.start({n}, {job}, {t});")
}

pub fn apply_script(job: u64, pairs: &[(u64, String)]) -> String {
    let payload = serde_json::to_string(pairs).unwrap_or_else(|_| "[]".into());
    format!("window.__avelloTr && window.__avelloTr.apply({job}, {payload});")
}

pub fn restore_script() -> &'static str {
    "window.__avelloTr && window.__avelloTr.restore();"
}

#[derive(Deserialize)]
struct IpcPacket {
    av_tr_n: String,
    kind: String,
    job: u64,
    target: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    items: Vec<(u64, String)>,
}

pub fn attach_ipc(view: &WebView, h: HWND, id: u64, nonce: String) {
    if let Ok(settings) = unsafe { view.webview().Settings() } {
        let _ = unsafe { settings.SetIsWebMessageEnabled(true) };
    }
    let mut token = 0;
    let _ = unsafe {
        view.webview().add_WebMessageReceived(
            &WebMessageReceivedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else {
                    return Ok(());
                };
                let mut raw = windows::core::PWSTR::null();
                if args.TryGetWebMessageAsString(&mut raw).is_err() || raw.is_null() {
                    return Ok(());
                }
                let json = webview2_com::take_pwstr(raw);
                let Ok(pkt) = serde_json::from_str::<IpcPacket>(&json) else {
                    return Ok(());
                };
                if pkt.av_tr_n != nonce
                    || pkt.items.len() > 80
                    || pkt.items.iter().any(|(_, s)| s.len() > 32 * 1024)
                {
                    return Ok(());
                }
                send(
                    h,
                    Event::TranslateScan {
                        tab_id: id,
                        job: pkt.job,
                        kind: pkt.kind,
                        target: pkt.target,
                        source: pkt.source,
                        items: pkt.items,
                    },
                );
                Ok(())
            })),
            &mut token,
        )
    };
}

pub fn percent_encode(s: &str) -> String {
    url::form_urlencoded::byte_serialize(s.as_bytes()).collect()
}

pub fn source_hint(lang: &str, target: &str) -> &'static str {
    let base = lang.split(['-', '_']).next().unwrap_or("");
    TARGETS
        .iter()
        .map(|(code, _)| *code)
        .find(|code| code.eq_ignore_ascii_case(base) && !code.eq_ignore_ascii_case(target))
        .unwrap_or("auto")
}

fn build_query_path(source: &str, target: &str, text: &str) -> Vec<u16> {
    let sl = percent_encode(source);
    let tl = percent_encode(target);
    let q = percent_encode(text);
    let path = format!("/translate_a/single?client=gtx&sl={sl}&tl={tl}&dt=t&q={q}");
    path.encode_utf16().chain(Some(0)).collect()
}

pub fn parse_response(bytes: &[u8]) -> Option<(String, Option<String>)> {
    let val: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let root = val.as_array()?;
    let segments = root.first()?.as_array()?;
    let mut out = String::new();
    for seg in segments {
        if let Some(part) = seg
            .as_array()
            .and_then(|a| a.first())
            .and_then(|v| v.as_str())
        {
            out.push_str(part);
        }
    }
    let src = root.get(2).and_then(|v| v.as_str()).map(str::to_string);
    if out.is_empty() {
        return None;
    }
    Some((out, src))
}

fn split_sep(text: &str) -> Vec<String> {
    text.split("§§§").map(|s| s.trim().to_string()).collect()
}

fn split_long_text(text: &str, max_encoded: usize) -> Vec<String> {
    if percent_encode(text).len() <= max_encoded {
        return vec![text.to_string()];
    }
    let mut parts = Vec::new();
    let mut current = String::new();
    for word in text.split_inclusive(|c: char| c.is_whitespace()) {
        let candidate_len = percent_encode(&current).len() + percent_encode(word).len();
        if !current.is_empty() && candidate_len > max_encoded {
            parts.push(std::mem::take(&mut current));
        }
        if percent_encode(word).len() > max_encoded {
            for ch in word.chars() {
                let ch_len = percent_encode(&ch.to_string()).len();
                if !current.is_empty() && percent_encode(&current).len() + ch_len > max_encoded {
                    parts.push(std::mem::take(&mut current));
                }
                current.push(ch);
            }
        } else {
            current.push_str(word);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    parts
}

fn translate_single_http(
    source: &str,
    target: &str,
    text: &str,
) -> Option<(String, Option<String>)> {
    let chunks = split_long_text(text, MAX_BATCH_ENCODED);
    let mut combined = String::new();
    let mut detected = None;
    for chunk in chunks {
        let path = build_query_path(source, target, &chunk);
        let bytes = google::get("translate.googleapis.com", &path, MAX_RESPONSE_BYTES)?;
        let (part, src) = parse_response(&bytes)?;
        if detected.is_none() {
            detected = src;
        }
        combined.push_str(&part);
    }
    Some((combined, detected))
}

fn translate_batch_recursive(
    source: &str,
    target: &str,
    texts: &[&str],
) -> Option<(Vec<String>, Option<String>)> {
    if texts.is_empty() {
        return Some((Vec::new(), None));
    }
    if texts.len() == 1 {
        let (res, src) = translate_single_http(source, target, texts[0])?;
        return Some((vec![res], src));
    }
    let joined = texts.join(SEP);
    if percent_encode(&joined).len() <= MAX_BATCH_ENCODED {
        let path = build_query_path(source, target, &joined);
        // Only bisect when the provider changed the separator. Never multiply
        // requests on a timeout, rate limit or malformed server response.
        let bytes = google::get("translate.googleapis.com", &path, MAX_RESPONSE_BYTES)?;
        let (out, src) = parse_response(&bytes)?;
        let split = split_sep(&out);
        if split.len() == texts.len() && split.iter().all(|s| !s.is_empty()) {
            return Some((split, src));
        }
    }
    // Automatic bisect fallback guarantees exact 1-to-1 correspondence with original nodes.
    let mid = texts.len() / 2;
    let (left, src_l) = translate_batch_recursive(source, target, &texts[..mid])?;
    let (right, src_r) = translate_batch_recursive(source, target, &texts[mid..])?;
    let mut out = left;
    out.extend(right);
    Some((out, src_l.or(src_r)))
}

struct Group {
    text: String,
    ids: Vec<u64>,
}

fn pack_groups(items: Vec<(u64, String)>) -> Vec<Vec<Group>> {
    let mut order: Vec<String> = Vec::new();
    let mut map: HashMap<String, Vec<u64>> = HashMap::new();
    for (id, text) in items {
        if let Some(ids) = map.get_mut(&text) {
            ids.push(id);
        } else {
            order.push(text.clone());
            map.insert(text, vec![id]);
        }
    }

    let mut batches = Vec::new();
    let mut current: Vec<Group> = Vec::new();
    let mut cur_bytes = 0usize;
    let sep_bytes = percent_encode(SEP).len();

    for text in order {
        let ids = map.remove(&text).unwrap_or_default();
        let enc_len = percent_encode(&text).len();
        let added = enc_len + if current.is_empty() { 0 } else { sep_bytes };
        if !current.is_empty()
            && (current.len() >= MAX_BATCH_ITEMS || cur_bytes + added > MAX_BATCH_ENCODED)
        {
            batches.push(std::mem::take(&mut current));
            cur_bytes = 0;
        }
        cur_bytes += enc_len + if current.is_empty() { 0 } else { sep_bytes };
        current.push(Group { text, ids });
        if enc_len > MAX_BATCH_ENCODED {
            batches.push(std::mem::take(&mut current));
            cur_bytes = 0;
        }
    }
    if !current.is_empty() {
        batches.push(current);
    }
    batches
}

pub struct Reply {
    pub source: Option<String>,
    pub pairs: Vec<(u64, String)>,
}

struct Work {
    hwnd: usize,
    install: bool,
    inbox: Weak<Mutex<Vec<Reply>>>,
    source: &'static str,
    target: String,
    batch: Vec<Group>,
}

impl Work {
    fn run(self, local: Option<&local::Engine>, offline: bool) {
        if self.inbox.strong_count() == 0 {
            return;
        }
        let texts: Vec<&str> = self.batch.iter().map(|group| group.text.as_str()).collect();
        let mut reply = Reply {
            source: None,
            pairs: Vec::new(),
        };
        let translation = if offline {
            local
                .and_then(|e| e.translate(&texts))
                .map(|v| (v.into_iter().map(|s| local::clean_short(&s)).collect(), Some("de".to_owned())))
        } else {
            translate_batch_recursive(self.source, &self.target, &texts)
        };
        if let Some((translations, source)) = translation {
            reply.source = source;
            for (group, tr) in self.batch.iter().zip(translations) {
                reply
                    .pairs
                    .extend(group.ids.iter().map(|&id| (id, tr.clone())));
            }
        }
        self.deliver(reply);
    }

    fn deliver(&self, reply: Reply) {
        let Some(inbox) = self.inbox.upgrade() else {
            return;
        };
        // The browser event queue is thread-local. Only the window thread
        // can enqueue a UI event. The message itself carries no pointers.
        let mut ready = inbox.lock().unwrap();
        ready.push(reply);
        if ready.len() == 1 {
            unsafe {
                PostMessageW(self.hwnd as HWND, READY, 0, 0);
            }
        }
    }
}

struct Pool {
    work: VecDeque<Work>,
    running: usize,
}
static POOL: Mutex<Pool> = Mutex::new(Pool {
    work: VecDeque::new(),
    running: 0,
});

static LOCAL: Mutex<Pool> = Mutex::new(Pool {
    work: VecDeque::new(),
    running: 0,
});

fn worker(offline: bool) {
    let queue = if offline { &LOCAL } else { &POOL };
    let mut engine = None;
    let mut failed_inbox: Option<usize> = None;
    loop {
        let work = {
            let mut pool = queue.lock().unwrap();
            let Some(work) = pool.work.pop_front() else {
                pool.running -= 1;
                return;
            };
            work
        };
        if work.inbox.strong_count() == 0 {
            continue;
        }
        let key = work.inbox.as_ptr() as usize;
        if offline && engine.is_none() && failed_inbox != Some(key) {
            engine = local::Engine::start(work.install);
            if engine.is_none() {
                failed_inbox = Some(key);
            }
        }
        work.run(engine.as_ref(), offline);
    }
}

impl TabState {
    pub fn take_ready(&self) -> Vec<Reply> {
        self.inbox
            .as_ref()
            .map(|queue| std::mem::take(&mut *queue.lock().unwrap()))
            .unwrap_or_default()
    }

    pub fn enqueue(&mut self, h: HWND, lang: &str, items: Vec<(u64, String)>) {
        let Some(target) = self.target.as_deref() else {
            return;
        };
        let source = source_hint(lang, target);
        let inbox = self.inbox.get_or_insert_with(Default::default);
        let batches = pack_groups(items);
        let offline = self.local == Some(true);
        let queue = if offline { &LOCAL } else { &POOL };
        let max_workers = if offline { 1 } else { MAX_WORKERS };
        let mut pool = queue.lock().unwrap();
        pool.work.retain(|w| w.inbox.strong_count() > 0);
        for batch in batches {
            if pool.work.len() >= MAX_QUEUED {
                self.failed += 1;
                continue;
            }
            self.pending += 1;
            pool.work.push_back(Work {
                hwnd: h as usize,
                install: self.install,
                inbox: Arc::downgrade(inbox),
                source,
                target: target.to_owned(),
                batch,
            });
        }
        let count = pool.work.len().min(max_workers - pool.running);
        pool.running += count;
        drop(pool);
        for _ in 0..count {
            std::thread::spawn(move || worker(offline));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn german_hint_and_query_are_scoped_to_declared_languages() {
        assert_eq!(source_hint("de-DE", "ru"), "de");
        assert_eq!(source_hint("DE", "ru"), "de");
        assert_eq!(source_hint("ru", "ru"), "auto");
        assert_eq!(source_hint("unrecognized", "ru"), "auto");
        let path = build_query_path("de", "ru", "Preis & Größe");
        let path = String::from_utf16_lossy(&path);
        assert!(path.contains("&sl=de&tl=ru&"));
        assert!(path.contains("%26") && path.contains("%C3%B6"));
    }

    #[test]
    fn worker_replies_reach_only_the_current_translation() {
        let mut state = TabState {
            inbox: Some(Default::default()),
            ..Default::default()
        };
        let work = || Work {
            hwnd: 0,
            install: false,
            inbox: Arc::downgrade(state.inbox.as_ref().unwrap()),
            source: "de",
            target: "ru".into(),
            batch: vec![],
        };
        let current = work();
        let late = work();
        let result = || Reply {
            source: Some("de".into()),
            pairs: vec![(17, "Доставка".into())],
        };
        std::thread::spawn(move || current.deliver(result()))
            .join()
            .unwrap();
        let batch = state.take_ready();
        assert_eq!(batch.len(), 1);
        assert_eq!(batch[0].pairs[0].1, "Доставка");
        assert!(state.take_ready().is_empty());
        state.reset();
        state.inbox = Some(Default::default());
        late.deliver(result());
        assert!(state.take_ready().is_empty());
    }

    #[test]
    #[ignore = "Sends a fixed German sample to the online translation service"]
    fn german_listing_to_russian() {
        let mut state = TabState {
            target: Some("ru".into()),
            ..Default::default()
        };
        state.enqueue(
            null_mut(),
            "de-DE",
            vec![
                (1, "Gebrauchte Computer kaufen".into()),
                (2, "Kostenloser Versand".into()),
                (3, "Kostenloser Versand".into()),
            ],
        );
        assert_eq!(state.pending, 1);
        let mut results = Vec::new();
        runtime_test::pump(|| {
            results.extend(state.take_ready());
            !results.is_empty()
        });
        let reply = results.pop().unwrap();
        assert_eq!(reply.pairs.len(), 3);
        assert!(reply
            .pairs
            .iter()
            .all(|(_, t)| t.chars().any(|c| ('А'..='я').contains(&c))));
        assert_eq!(reply.pairs[1].1, reply.pairs[2].1);
    }

    #[test]
    fn parses_google_translate_payload() {
        let sample = br#"[[["\u041f\u0440\u0438\u0432\u0435\u0442, ","Hello, ",null,null,1],["\u043c\u0438\u0440!","world!",null,null,1]],null,"en"]"#;
        let (text, src) = parse_response(sample).unwrap();
        assert_eq!(text, "Привет, мир!");
        assert_eq!(src.as_deref(), Some("en"));
    }

    #[test]
    fn rejects_invalid_or_empty_payload() {
        assert!(parse_response(b"[]").is_none());
        assert!(parse_response(b"{bad json").is_none());
        assert!(parse_response(br#"[[]]"#).is_none());
    }

    #[test]
    fn deduplicates_and_respects_batch_limits() {
        let items = vec![
            (1, "Sign in".into()),
            (2, "Home".into()),
            (3, "Sign in".into()),
            (4, "Explore".into()),
        ];
        let batches = pack_groups(items);
        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].len(), 3);
        assert_eq!(batches[0][0].ids, vec![1, 3]);
    }

    #[test]
    fn splits_large_text_under_encoded_budget() {
        let long = "Hello world ".repeat(160);
        let chunks = split_long_text(&long, 400);
        assert!(chunks.len() > 2);
        assert_eq!(chunks.concat(), long);
        for chunk in chunks {
            assert!(percent_encode(&chunk).len() <= 400);
        }
    }

    #[test]
    fn splits_delimiter_cleanly() {
        let joined = ["Один", "Два", "Три"].join(SEP);
        let back = split_sep(&joined);
        assert_eq!(back, vec!["Один", "Два", "Три"]);
    }

    #[test]
    fn default_targets_match_ui_languages() {
        assert_eq!(default_target(i18n::Lang::Ru), "ru");
        assert_eq!(default_target(i18n::Lang::En), "en");
        assert_eq!(default_target(i18n::Lang::De), "de");
        assert_eq!(default_target(i18n::Lang::Es), "es");
        assert_eq!(default_target(i18n::Lang::Fr), "fr");
    }
}
