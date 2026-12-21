//! Built-in Google Translate webpage translator.
//! Injects a reversible DOM text walker on demand and translates batches over WinHTTP.
use super::*;
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use webview2_com::WebMessageReceivedEventHandler;
use windows_sys::Win32::Foundation::HWND;
use wry::WebView;

const SCRIPT: &str = include_str!("translate.js");
const SEP: &str = "\n§§§\n";
const MAX_BATCH_ITEMS: usize = 16;
const MAX_BATCH_ENCODED: usize = 1150;
const MAX_WORKERS: usize = 4;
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

#[derive(Default, Clone)]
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
}

impl TabState {
    pub fn reset(&mut self) {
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
    format!(
        "{SCRIPT}\nwindow.__avelloTr && window.__avelloTr.start({n}, {job}, {t});"
    )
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
                if pkt.av_tr_n != nonce {
                    return Ok(());
                }
                send(
                    h,
                    Event::TranslateScan {
                        tab_id: id,
                        job: pkt.job,
                        kind: pkt.kind,
                        target: pkt.target,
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

pub fn build_query_path(target: &str, text: &str) -> Vec<u16> {
    let tl = percent_encode(target);
    let q = percent_encode(text);
    let path = format!("/translate_a/single?client=gtx&sl=auto&tl={tl}&dt=t&q={q}");
    path.encode_utf16().chain(Some(0)).collect()
}

pub fn parse_response(bytes: &[u8]) -> Option<(String, Option<String>)> {
    let val: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    let root = val.as_array()?;
    let segments = root.first()?.as_array()?;
    let mut out = String::new();
    for seg in segments {
        if let Some(part) = seg.as_array().and_then(|a| a.first()).and_then(|v| v.as_str()) {
            out.push_str(part);
        }
    }
    let src = root
        .get(2)
        .and_then(|v| v.as_str())
        .map(str::to_string);
    if out.is_empty() {
        return None;
    }
    Some((out, src))
}

fn split_sep(text: &str) -> Vec<String> {
    text.split("§§§")
        .map(|s| s.trim().to_string())
        .collect()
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

fn translate_single_http(target: &str, text: &str) -> Option<(String, Option<String>)> {
    let chunks = split_long_text(text, MAX_BATCH_ENCODED);
    let mut combined = String::new();
    let mut detected = None;
    for chunk in chunks {
        let path = build_query_path(target, &chunk);
        let bytes = google::get("translate.googleapis.com", &path, MAX_RESPONSE_BYTES)?;
        let (part, src) = parse_response(&bytes)?;
        if detected.is_none() {
            detected = src;
        }
        combined.push_str(&part);
    }
    Some((combined, detected))
}

fn translate_batch_recursive(target: &str, texts: &[&str]) -> Option<(Vec<String>, Option<String>)> {
    if texts.is_empty() {
        return Some((Vec::new(), None));
    }
    if texts.len() == 1 {
        let (res, src) = translate_single_http(target, texts[0])?;
        return Some((vec![res], src));
    }
    let joined = texts.join(SEP);
    if percent_encode(&joined).len() <= MAX_BATCH_ENCODED {
        let path = build_query_path(target, &joined);
        if let Some(bytes) = google::get("translate.googleapis.com", &path, MAX_RESPONSE_BYTES) {
            if let Some((out, src)) = parse_response(&bytes) {
                let split = split_sep(&out);
                if split.len() == texts.len() {
                    return Some((split, src));
                }
            }
        }
    }
    // Automatic bisect fallback guarantees exact 1-to-1 correspondence with original nodes.
    let mid = texts.len() / 2;
    let (left, src_l) = translate_batch_recursive(target, &texts[..mid])?;
    let (right, src_r) = translate_batch_recursive(target, &texts[mid..])?;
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

pub fn enqueue(
    h: HWND,
    tab_id: u64,
    job: u64,
    target: String,
    items: Vec<(u64, String)>,
) -> usize {
    let batches = pack_groups(items);
    let total_batches = batches.len();
    if total_batches == 0 {
        return 0;
    }
    let hwnd_raw = h as isize;
    std::thread::spawn(move || {
        let next = AtomicUsize::new(0);
        let workers = total_batches.min(MAX_WORKERS);
        std::thread::scope(|s| {
            for _ in 0..workers {
                s.spawn(|| loop {
                    let idx = next.fetch_add(1, Ordering::Relaxed);
                    if idx >= batches.len() {
                        break;
                    }
                    let batch = &batches[idx];
                    let refs: Vec<&str> = batch.iter().map(|g| g.text.as_str()).collect();
                    let result = translate_batch_recursive(&target, &refs);
                    let (pairs, source, ok) = match result {
                        Some((translated, src)) => {
                            let mut out = Vec::new();
                            for (group, tr) in batch.iter().zip(translated) {
                                for &id in &group.ids {
                                    out.push((id, tr.clone()));
                                }
                            }
                            (out, src, true)
                        }
                        None => (Vec::new(), None, false),
                    };
                    send(
                        hwnd_raw as HWND,
                        Event::TranslateBatch {
                            tab_id,
                            job,
                            source,
                            pairs,
                            ok,
                        },
                    );
                });
            }
        });
    });
    total_batches
}

#[cfg(test)]
mod tests {
    use super::*;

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
