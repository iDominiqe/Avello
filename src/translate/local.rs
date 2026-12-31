//! On-demand de → en → ru via Bergamot. Only the worker thread owns this
//! WebView2 apartment. No page, profile, form data or cookies are shared.
use super::*;
use std::{borrow::Cow, fs, path::Path, sync::mpsc, time::Duration};
use wry::http::Response;

const HTML: &str = include_str!("local.html");
const MODEL_HOST: &str = "storage.googleapis.com";
const RUNTIME_HOST: &str = "cdn.jsdelivr.net";

// Runtime pinned to the files in @browsermt/bergamot-translator 0.4.9
// (MPL-2.0). Model hashes from the 0.3.3 Bergamot model registry.
const FILES: &[(&str, &str, usize, &str)] = &[
    (
        "translator-worker.js",
        "translator-worker.js",
        17191,
        "90257af9ee0758983501bdce77ca7ec168cd7360d4689298c20a81b0251d6b62",
    ),
    (
        "bergamot-translator-worker.js",
        "bergamot-translator-worker.js",
        80474,
        "748b2418418a2ffc6e70721aeb10098d8e6fb589ea156b91f4ae8bc3490d8f7a",
    ),
    (
        "bergamot-translator-worker.wasm",
        "bergamot-translator-worker.wasm",
        5174294,
        "95a2b58dd6773bf1b3f345d71f9149928b9f75f4ec9c9064c0b3e42c298671b2",
    ),
    (
        "deen-model",
        "deen/model.deen.intgemm.alphas.bin",
        17140837,
        "1980225d00dc5645491777accff5b3c9d20b92eff67a25135f1cf8fe2ed8fb8f",
    ),
    (
        "deen-lex",
        "deen/lex.50.50.deen.s2t.bin",
        5047568,
        "2f7c0f7bbce97ae5b52454074a892ba7b7610fb98e3c5d341e4ca79f0850c4de",
    ),
    (
        "deen-vocab",
        "deen/vocab.deen.spm",
        784269,
        "417668f2ed297970febafb5b079a9d5ebc4ed0b3550ac8386d67a90473a09bd7",
    ),
    (
        "enru-model",
        "enru/model.enru.intgemm.alphas.bin",
        17140836,
        "4a45186a93b8a2dd9301c66a3b3dad580b1bcfa74aadda583ca383f9fe0dea93",
    ),
    (
        "enru-lex",
        "enru/lex.50.50.enru.s2t.bin",
        3049096,
        "7bd3e2c0a72286fe1f3da65c56c49a7cd77efa5f1d1a444e2a9e769480b96ff3",
    ),
    (
        "enru-vocab",
        "enru/vocab.enru.spm",
        937157,
        "feca2d44f01b946c85faba3b15b5eb53344bec84cd14a1a4d4a82ddd774c5edd",
    ),
];

fn root() -> Option<PathBuf> {
    Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Avello/Translation/bergamot-0.4.9"))
}

pub fn installed() -> bool {
    root().is_some_and(|dir| {
        FILES.iter().all(|(name, _, len, _)| {
            fs::symlink_metadata(dir.join(name))
                .is_ok_and(|meta| meta.is_file() && meta.len() == *len as u64)
        })
    })
}

fn assets(dir: &Path, install: bool) -> Option<HashMap<&'static str, Vec<u8>>> {
    fs::create_dir_all(dir).ok()?;
    let mut files = HashMap::new();
    for &(name, path, len, hash) in FILES {
        let saved = dir.join(name);
        let valid = |bytes: &Vec<u8>| {
            bytes.len() == len && updater::sha256_hex(bytes).eq_ignore_ascii_case(hash)
        };
        let cached = fs::symlink_metadata(&saved)
            .ok()
            .filter(|m| m.is_file() && m.len() == len as u64)
            .and_then(|_| fs::read(&saved).ok())
            .filter(valid);
        let bytes = if let Some(data) = cached {
            data
        } else {
            if !install {
                return None;
            }
            let (host, url) = if path.contains('/') {
                (MODEL_HOST, format!("/bergamot-models-sandbox/0.3.3/{path}"))
            } else {
                (
                    RUNTIME_HOST,
                    format!("/npm/@browsermt/bergamot-translator@0.4.9/worker/{path}"),
                )
            };
            let data = updater::winhttp_get(host, &url, None, false, len).ok()?;
            if !valid(&data) {
                return None;
            }
            let tmp = dir.join(format!("{}.tmp", passwords::random_nonce()));
            if fs::write(&tmp, &data)
                .and_then(|_| fs::rename(&tmp, &saved))
                .is_err()
            {
                let _ = fs::remove_file(tmp);
                return None;
            }
            data
        };
        files.insert(name, bytes);
    }
    Some(files)
}

struct Apartment(HWND);
impl Apartment {
    fn new() -> Option<Self> {
        unsafe {
            if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
                return None;
            }
            let h = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if h.is_null() {
                CoUninitialize();
                return None;
            }
            Some(Self(h))
        }
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.0);
            CoUninitialize();
        }
    }
}

pub(super) struct Engine {
    view: WebView,
    _context: WebContext,
    _apartment: Apartment,
    rx: mpsc::Receiver<String>,
}
impl Engine {
    pub fn start(install: bool) -> Option<Self> {
        let dir = root()?;
        let files = Mutex::new(assets(&dir, install)?);
        let apartment = Apartment::new()?;
        let mut context = WebContext::new(Some(dir.join("runtime")));
        let (tx, rx) = mpsc::channel();
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_visible(false)
            .with_focused(false)
            .with_incognito(true)
            .with_custom_protocol("avellomt".into(), move |_, request| {
                let path = request.uri().path();
                let mut response = Response::builder().header("Cache-Control", "no-store");
                let body: Cow<'static, [u8]> = if path == "/" {
                    response = response.header("Content-Type", "text/html; charset=utf-8");
                    Cow::Borrowed(HTML.as_bytes())
                } else if let Some(bytes) = files.lock().unwrap().remove(&path[1..]) {
                    response = response.header("Content-Type", "application/octet-stream");
                    Cow::Owned(bytes)
                } else {
                    response = response.status(404);
                    Cow::Borrowed(&[])
                };
                response.body(body).unwrap()
            })
            .with_ipc_handler(move |msg| {
                let _ = tx.send(msg.into_body());
            })
            .with_url("avellomt://localhost/")
            .build_as_child(&Host(apartment.0))
            .ok()?;
        let engine = Self {
            view,
            _context: context,
            _apartment: apartment,
            rx,
        };
        engine.receive(60)?.is_empty().then_some(engine)
    }

    fn receive(&self, timeout_secs: u64) -> Option<Vec<String>> {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(timeout_secs) {
            unsafe {
                let mut msg = MSG::default();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
            if let Ok(data) = self.rx.try_recv() {
                return serde_json::from_str(&data).ok();
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        None
    }

    pub fn translate(&self, texts: &[&str]) -> Option<Vec<String>> {
        let payload = serde_json::to_string(texts).ok()?;
        self.view
            .evaluate_script(&format!("window.translateBatch({payload})"))
            .ok()?;
        self.receive(30).filter(|items| items.len() == texts.len())
    }
}

pub(super) fn clean_short(s: &str) -> String {
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.len() == 2 {
        let a: Vec<char> = words[0].to_lowercase().chars().collect();
        let b: Vec<char> = words[1].to_lowercase().chars().collect();
        let common = a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count();
        let min_len = a.len().min(b.len());
        let max_len = a.len().max(b.len());
        if a == b || (min_len >= 3 && max_len - min_len <= 2 && common >= max_len - 2 && common * 4 >= max_len * 3) {
            return words[0].to_string();
        }
    }
    if words.len() >= 2 && words.len() <= 4 {
        let mut out: Vec<&str> = Vec::with_capacity(words.len());
        for w in words {
            if out.last().is_some_and(|prev| prev.to_lowercase() == w.to_lowercase()) {
                continue;
            }
            out.push(w);
        }
        return out.join(" ");
    }
    s.to_string()
}

#[cfg(test)]
mod clean_tests {
    #[test]
    fn deduplicates_adjacent_repeated_words_in_short_phrases() {
        assert_eq!(super::clean_short("Цена цены"), "Цена");
        assert_eq!(super::clean_short("Доставка доставка"), "Доставка");
        assert_eq!(
            super::clean_short("Купить компьютер в Берлине недорого"),
            "Купить компьютер в Берлине недорого"
        );
    }
}

#[test]
#[ignore = "Downloads the verified language pack in a separate test profile"]
fn german_offline_webview() {
    assert!(std::env::var_os("AVELLO_TEST_TRANSLATION").is_some());
    let engine = Engine::start(true).expect("initialize local engine");
    for _ in 0..2 {
        let results = engine
            .translate(&["Gebrauchte Computer kaufen", "Kostenloser Versand", "Preis"])
            .unwrap();
        println!("{results:?}");
        assert!(results
            .iter()
            .all(|t| t.chars().any(|c| ('А'..='я').contains(&c))));
    }
}
