use super::*;
use windows_sys::Win32::Networking::WinHttp::*;
type Raw = *mut std::ffi::c_void;
struct Handle(Raw);
impl Handle {
    fn new(raw: Raw) -> Option<Self> {
        (!raw.is_null()).then(|| Self(raw))
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn parse(bytes: &[u8]) -> Option<Vec<String>> {
    let json: serde_json::Value = serde_json::from_slice(bytes).ok()?;
    Some(
        json.get(1)?
            .as_array()?
            .iter()
            .filter_map(|x| x.as_str())
            .filter(|s| !s.is_empty() && s.len() < 512 && !s.chars().any(char::is_control))
            .take(5)
            .map(str::to_owned)
            .collect(),
    )
}
pub fn fetch(q: &str) -> Option<Vec<String>> {
    let query = url::form_urlencoded::Serializer::new(String::new())
        .append_pair("q", q)
        .finish();
    let path = wide(&format!(
        "/complete/search?client=firefox&ie=utf-8&oe=utf-8&{query}"
    ));
    parse(&get("suggestqueries.google.com", &path, 65536)?)
}
static TRANSLATE_LIMIT: std::sync::Mutex<Option<Instant>> = std::sync::Mutex::new(None);

pub fn translation_limited() -> bool {
    TRANSLATE_LIMIT.lock().unwrap().is_some_and(|time| time.elapsed().as_secs() < 60)
}

pub fn get(host: &str, path: &[u16], limit: usize) -> Option<Vec<u8>> {
    let translating = host == "translate.googleapis.com";
    if translating && translation_limited() {
        return None;
    }
    unsafe {
        let session = Handle::new(WinHttpOpen(
            wide(concat!("Avello/", env!("CARGO_PKG_VERSION"))).as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        let timeout = if translating { 10_000 } else { 2500 };
        if WinHttpSetTimeouts(session.0, 2000, 2000, 2000, timeout) == 0 {
            return None;
        }
        let server = Handle::new(WinHttpConnect(session.0, wide(host).as_ptr(), 443, 0))?;
        let req = Handle::new(WinHttpOpenRequest(
            server.0,
            null(),
            path.as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let flags = WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES;
        if WinHttpSetOption(
            req.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&flags as *const u32).cast(),
            4,
        ) == 0
            || WinHttpSendRequest(req.0, null(), 0, null(), 0, 0, 0) == 0
            || WinHttpReceiveResponse(req.0, null_mut()) == 0
        {
            return None;
        }
        let mut status = 0u32;
        let mut size = 4;
        if WinHttpQueryHeaders(
            req.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            (&mut status as *mut u32).cast(),
            &mut size,
            null_mut(),
        ) == 0
            || status != 200
        {
            if translating && status == 429 {
                *TRANSLATE_LIMIT.lock().unwrap() = Some(Instant::now());
            }
            return None;
        }
        let mut body = vec![];
        let mut part = [0u8; 4096];
        while body.len() < limit {
            let mut n = 0;
            if WinHttpReadData(req.0, part.as_mut_ptr().cast(), 4096, &mut n) == 0 {
                return None;
            }
            if n == 0 {
                return Some(body);
            }
            body.extend_from_slice(&part[..n as usize]);
        }
        None
    }
}
#[test]
fn filter() {
    assert_eq!(parse(br#"["a",["abc",3,"","a\nb"]]"#).unwrap(), vec!["abc"]);
    assert!(parse(b"error").is_none());
}
#[test]
#[ignore = "Sends a fixed sample query to Google"]
fn sample() {
    assert!(!fetch("rust language").unwrap().is_empty());
}
