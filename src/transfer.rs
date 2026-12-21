use super::*;
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_OVERWRITEPROMPT,
    OFN_PATHMUSTEXIST, OPENFILENAMEW,
};

const MAX_IMPORT_BYTES: usize = 10 * 1024 * 1024;
const MAX_JSON_DEPTH: usize = 64;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BrowserBookmarks {
    pub browser: &'static str,
    pub path: PathBuf,
}

const CHROMIUM_BOOKMARK_PATHS: [(&str, &[&str]); 5] = [
    ("Chrome", &["Google", "Chrome", "User Data"]),
    ("Edge", &["Microsoft", "Edge", "User Data"]),
    ("Brave", &["BraveSoftware", "Brave-Browser", "User Data"]),
    ("Vivaldi", &["Vivaldi", "User Data"]),
    ("Yandex", &["Yandex", "YandexBrowser", "User Data"]),
];

pub fn discover_browser_bookmarks() -> Vec<BrowserBookmarks> {
    let Some(local) = std::env::var_os("LOCALAPPDATA") else {
        return Vec::new();
    };
    let base = PathBuf::from(local);
    let mut found = Vec::new();
    for (browser, parts) in CHROMIUM_BOOKMARK_PATHS {
        let mut path = base.clone();
        for p in parts {
            path.push(p);
        }
        path.push("Default");
        path.push("Bookmarks");
        if path.is_file() {
            found.push(BrowserBookmarks { browser, path });
        }
    }
    found
}

pub fn read_limited(path: &Path) -> Result<String, &'static str> {
    let meta = fs::metadata(path).map_err(|_| "Не удалось открыть файл")?;
    if meta.len() > MAX_IMPORT_BYTES as u64 {
        return Err("Файл слишком большой (> 10 МБ)");
    }
    let bytes = fs::read(path).map_err(|_| "Не удалось прочитать файл")?;
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err("Файл слишком большой (> 10 МБ)");
    }
    let text = String::from_utf8_lossy(&bytes);
    Ok(text.strip_prefix('\u{feff}').unwrap_or(&text).to_string())
}

fn push_bookmark(out: &mut Vec<(String, String)>, raw_title: &str, raw_url: &str) {
    let url = raw_url.trim();
    if !crate::allowed(url) {
        return;
    }
    let clean_title = raw_title.split_whitespace().collect::<Vec<_>>().join(" ");
    let title = if clean_title.is_empty() {
        url.to_string()
    } else {
        clean_title
    };
    out.push((title, url.to_string()));
}

fn collect_chromium_node(node: &Value, depth: usize, out: &mut Vec<(String, String)>) {
    if depth > MAX_JSON_DEPTH {
        return;
    }
    let Some(obj) = node.as_object() else {
        return;
    };
    if obj.get("type").and_then(Value::as_str) == Some("url") {
        if let Some(url) = obj.get("url").and_then(Value::as_str) {
            let name = obj.get("name").and_then(Value::as_str).unwrap_or("");
            push_bookmark(out, name, url);
        }
        return;
    }
    if let Some(children) = obj.get("children").and_then(Value::as_array) {
        for child in children {
            collect_chromium_node(child, depth + 1, out);
        }
    }
}

pub fn parse_chromium_bookmarks(json_str: &str) -> Result<Vec<(String, String)>, &'static str> {
    let root: Value = serde_json::from_str(json_str).map_err(|_| "Неверный формат Bookmarks JSON")?;
    let Some(roots) = root.get("roots").and_then(Value::as_object) else {
        return Err("В файле нет раздела roots");
    };
    let mut out = Vec::new();
    for val in roots.values() {
        collect_chromium_node(val, 0, &mut out);
    }
    Ok(out)
}

fn html_unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    s.replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
}

fn html_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

fn extract_href(attrs: &str) -> Option<String> {
    let lower = attrs.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut idx = 0;
    while let Some(pos) = lower[idx..].find("href") {
        let abs = idx + pos;
        let prev_ok = abs == 0
            || bytes[abs - 1].is_ascii_whitespace()
            || bytes[abs - 1] == b'"'
            || bytes[abs - 1] == b'\'';
        let mut cursor = abs + 4;
        while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
            cursor += 1;
        }
        if prev_ok && cursor < bytes.len() && bytes[cursor] == b'=' {
            cursor += 1;
            while cursor < bytes.len() && bytes[cursor].is_ascii_whitespace() {
                cursor += 1;
            }
            if cursor >= bytes.len() {
                return None;
            }
            let quote = bytes[cursor];
            if quote == b'"' || quote == b'\'' {
                let start = cursor + 1;
                if let Some(end) = attrs[start..].find(quote as char) {
                    return Some(html_unescape(&attrs[start..start + end]));
                }
                return None;
            }
            let start = cursor;
            let end = attrs[start..]
                .find(|c: char| c.is_ascii_whitespace() || c == '>')
                .map(|e| start + e)
                .unwrap_or(attrs.len());
            return Some(html_unescape(&attrs[start..end]));
        }
        idx = abs + 4;
    }
    None
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut inside = false;
    for ch in s.chars() {
        match ch {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(ch),
            _ => {}
        }
    }
    out
}

pub fn parse_html_bookmarks(html: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let lower = html.to_ascii_lowercase();
    let mut cursor = 0;
    while let Some(rel) = lower[cursor..].find("<a") {
        let tag_start = cursor + rel;
        let next = lower.as_bytes().get(tag_start + 2).copied();
        if !matches!(next, Some(b' ' | b'\t' | b'\r' | b'\n' | b'>')) {
            cursor = tag_start + 2;
            continue;
        }
        let Some(gt_rel) = lower[tag_start..].find('>') else {
            break;
        };
        let tag_end = tag_start + gt_rel;
        let attrs = &html[tag_start + 2..tag_end];
        let body_start = tag_end + 1;
        let body_end = lower[body_start..]
            .find("</a>")
            .map(|e| body_start + e)
            .unwrap_or_else(|| {
                lower[body_start..]
                    .find("<a")
                    .map(|e| body_start + e)
                    .unwrap_or(html.len())
            });
        if let Some(url) = extract_href(attrs) {
            let raw_title = html_unescape(&strip_tags(&html[body_start..body_end]));
            push_bookmark(&mut out, &raw_title, &url);
        }
        cursor = body_end;
    }
    out
}

pub fn format_html_bookmarks(marks: &[(String, String)]) -> String {
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\r\n\
         <!-- Avello Native Bookmarks Export -->\r\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\r\n\
         <TITLE>Bookmarks</TITLE>\r\n\
         <H1>Bookmarks</H1>\r\n\
         <DL><p>\r\n",
    );
    for (title, url) in marks {
        if !crate::allowed(url) {
            continue;
        }
        let label = if title.trim().is_empty() {
            url.as_str()
        } else {
            title.as_str()
        };
        out.push_str("    <DT><A HREF=\"");
        out.push_str(&html_escape(url));
        out.push_str("\">");
        out.push_str(&html_escape(label));
        out.push_str("</A>\r\n");
    }
    out.push_str("</DL><p>\r\n");
    out
}

pub fn merge_bookmarks(existing: &mut crate::Links, incoming: Vec<(String, String)>) -> usize {
    let mut seen: HashSet<String> = existing.iter().map(|(_, u)| u.clone()).collect();
    let mut added = 0;
    for (title, url) in incoming {
        if seen.insert(url.clone()) {
            existing.push((title, url));
            added += 1;
        }
    }
    added
}

pub fn parse_csv_rows(input: &str) -> Vec<Vec<String>> {
    let src = input.strip_prefix('\u{feff}').unwrap_or(input);
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut at_field_start = true;
    let mut chars = src.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    chars.next();
                    field.push('"');
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
            continue;
        }
        match ch {
            '"' if at_field_start => {
                in_quotes = true;
                at_field_start = false;
            }
            ',' => {
                row.push(std::mem::take(&mut field));
                at_field_start = true;
            }
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut field));
                if !(row.len() == 1 && row[0].is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
                at_field_start = true;
            }
            '\n' => {
                row.push(std::mem::take(&mut field));
                if !(row.len() == 1 && row[0].is_empty()) {
                    rows.push(std::mem::take(&mut row));
                } else {
                    row.clear();
                }
                at_field_start = true;
            }
            _ => {
                field.push(ch);
                at_field_start = false;
            }
        }
    }
    if !at_field_start || !field.is_empty() || !row.is_empty() {
        row.push(field);
        if !(row.len() == 1 && row[0].is_empty()) {
            rows.push(row);
        }
    }
    rows
}

fn normalize_csv_origin(raw_url: &str) -> Option<(String, String)> {
    let trimmed = raw_url.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(pair) = crate::passwords::normalize_origin(trimmed) {
        return Some(pair);
    }
    if !trimmed.contains("://") && trimmed.contains('.') {
        return crate::passwords::normalize_origin(&format!("https://{trimmed}"));
    }
    None
}

fn detect_csv_columns(header: &[String]) -> Option<(usize, Option<usize>, usize)> {
    let mut url_col = None;
    let mut user_col = None;
    let mut pass_col = None;
    for (idx, cell) in header.iter().enumerate() {
        match cell.trim().to_ascii_lowercase().as_str() {
            "url" | "login_uri" | "origin" | "website" | "hostname" | "uri" => {
                url_col.get_or_insert(idx);
            }
            "username" | "login_username" | "user" | "login" | "email" => {
                user_col.get_or_insert(idx);
            }
            "password" | "login_password" | "pass" => {
                pass_col.get_or_insert(idx);
            }
            _ => {}
        }
    }
    match (url_col, pass_col) {
        (Some(u), Some(p)) => Some((u, user_col, p)),
        _ => None,
    }
}

pub fn parse_passwords_csv(input: &str) -> Result<Vec<(String, String, String, String)>, &'static str> {
    let rows = parse_csv_rows(input);
    if rows.is_empty() {
        return Err("CSV-файл пуст");
    }
    let (url_idx, user_idx, pass_idx, start_row) =
        if let Some((u, user, p)) = detect_csv_columns(&rows[0]) {
            (u, user, p, 1)
        } else {
            let first = &rows[0];
            if first.len() >= 4 && normalize_csv_origin(&first[1]).is_some() {
                (1, Some(2), 3, 0)
            } else if first.len() >= 3 && normalize_csv_origin(&first[0]).is_some() {
                (0, Some(1), 2, 0)
            } else {
                return Err("Не найдены колонки url, username, password");
            }
        };

    let mut out = Vec::new();
    for r in &rows[start_row..] {
        let Some(raw_url) = r.get(url_idx) else {
            continue;
        };
        let Some(pass) = r.get(pass_idx) else {
            continue;
        };
        if pass.is_empty() {
            continue;
        }
        let Some((origin, host)) = normalize_csv_origin(raw_url) else {
            continue;
        };
        let username = user_idx
            .and_then(|idx| r.get(idx))
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        out.push((origin, host, username, pass.clone()));
    }
    Ok(out)
}

fn csv_escape(s: &str) -> String {
    let needs_quotes = s.contains([',', '"', '\r', '\n'])
        || s.starts_with(char::is_whitespace)
        || s.ends_with(char::is_whitespace);
    if !needs_quotes {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for ch in s.chars() {
        if ch == '"' {
            out.push_str("\"\"");
        } else {
            out.push(ch);
        }
    }
    out.push('"');
    out
}

pub fn format_passwords_csv(entries: &[crate::passwords::Credential]) -> String {
    let mut out = String::from("name,url,username,password\r\n");
    for entry in entries {
        out.push_str(&csv_escape(&entry.host));
        out.push(',');
        out.push_str(&csv_escape(&entry.origin));
        out.push(',');
        out.push_str(&csv_escape(&entry.username));
        out.push(',');
        out.push_str(&csv_escape(&entry.password));
        out.push_str("\r\n");
    }
    out
}

pub fn pick_open_file(parent: HWND, filter_nul: &str, title: &str) -> Option<PathBuf> {
    unsafe {
        let filter: Vec<u16> = filter_nul.encode_utf16().collect();
        let title_w = wide(title);
        let mut file = vec![0u16; 1024];
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = parent;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrTitle = title_w.as_ptr();
        ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetOpenFileNameW(&mut ofn) == 0 {
            return None;
        }
        let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
        Some(PathBuf::from(String::from_utf16_lossy(&file[..len])))
    }
}

pub fn pick_save_file(
    parent: HWND,
    filter_nul: &str,
    default_name: &str,
    default_ext: &str,
    title: &str,
) -> Option<PathBuf> {
    unsafe {
        let filter: Vec<u16> = filter_nul.encode_utf16().collect();
        let title_w = wide(title);
        let ext_w = wide(default_ext);
        let mut file = vec![0u16; 1024];
        let init: Vec<u16> = default_name.encode_utf16().collect();
        let copy_len = init.len().min(file.len().saturating_sub(1));
        file[..copy_len].copy_from_slice(&init[..copy_len]);
        let mut ofn: OPENFILENAMEW = std::mem::zeroed();
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = parent;
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrTitle = title_w.as_ptr();
        ofn.lpstrDefExt = ext_w.as_ptr();
        ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        if GetSaveFileNameW(&mut ofn) == 0 {
            return None;
        }
        let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
        Some(PathBuf::from(String::from_utf16_lossy(&file[..len])))
    }
}

impl Browser {
    fn finish_bookmark_import(&mut self, list: Vec<(String, String)>, msg: String) {
        let before = self.marks.len();
        let added = merge_bookmarks(&mut self.marks, list);
        if added > 0 {
            self.link_search.invalidate(1);
            if self.recovery.save_marks(&self.marks).is_err() {
                self.marks.truncate(before);
                self.notify("Ошибка записи bookmarks.json");
                return;
            }
            self.layout(false);
        }
        self.notify(&msg.replace("{}", &added.to_string()));
    }

    pub fn bookmarks_menu(&mut self) {
        let browsers = discover_browser_bookmarks();
        let labels: Vec<String> = browsers
            .iter()
            .map(|b| format!("Импорт из {}", b.browser))
            .collect();
        let mut items: Vec<(&str, A)> = Vec::new();
        for (i, label) in labels.iter().enumerate() {
            items.push((label.as_str(), A::BookmarkOp(i as u8)));
        }
        if !browsers.is_empty() {
            items.push(("", A::None));
        }
        items.push(("Импорт из файла HTML…", A::BookmarkOp(100)));
        items.push(("Экспорт в файл HTML…", A::BookmarkOp(101)));

        let chosen = crate::actions::choose(self.h, &items);
        let A::BookmarkOp(op) = chosen else {
            return;
        };
        match op {
            idx if (idx as usize) < browsers.len() => {
                let target = &browsers[idx as usize];
                let text = match read_limited(&target.path) {
                    Ok(t) => t,
                    Err(msg) => {
                        self.notify(msg);
                        return;
                    }
                };
                match parse_chromium_bookmarks(&text) {
                    Ok(list) => {
                        self.finish_bookmark_import(list, format!("{} · добавлено {{}}", target.browser));
                    }
                    Err(msg) => self.notify(msg),
                }
            }
            100 => {
                let Some(file) = pick_open_file(
                    self.h,
                    "Закладки HTML (*.html;*.htm)\0*.html;*.htm\0Все файлы (*.*)\0*.*\0\0",
                    "Импорт закладок из HTML",
                ) else {
                    return;
                };
                let text = match read_limited(&file) {
                    Ok(t) => t,
                    Err(msg) => {
                        self.notify(msg);
                        return;
                    }
                };
                let list = parse_html_bookmarks(&text);
                if list.is_empty() {
                    self.notify("Закладки не найдены");
                    return;
                }
                self.finish_bookmark_import(list, "Импортировано закладок: {}".to_string());
            }
            101 => {
                if self.marks.is_empty() {
                    self.notify("Нет закладок для экспорта");
                    return;
                }
                let Some(dest) = pick_save_file(
                    self.h,
                    "Закладки HTML (*.html)\0*.html\0Все файлы (*.*)\0*.*\0\0",
                    "avello-bookmarks.html",
                    "html",
                    "Экспорт закладок в HTML",
                ) else {
                    return;
                };
                let html = format_html_bookmarks(&self.marks);
                match fs::write(&dest, html.as_bytes()) {
                    Ok(()) => self.notify(&format!("Экспортировано закладок: {}", self.marks.len())),
                    Err(_) => self.notify("Не удалось сохранить файл"),
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::passwords::Credential;

    #[test]
    fn parse_chromium_bookmarks_nested_and_filters_unsafe() {
        let json = r#"{
            "roots": {
                "bookmark_bar": {
                    "type": "folder",
                    "children": [
                        {"type": "url", "name": "Rust", "url": "https://www.rust-lang.org/"},
                        {
                            "type": "folder",
                            "name": "Dev",
                            "children": [
                                {"type": "url", "name": "GitHub", "url": "https://github.com/"},
                                {"type": "url", "name": "BadJS", "url": "javascript:alert(1)"}
                            ]
                        }
                    ]
                },
                "other": {
                    "type": "folder",
                    "children": [
                        {"type": "url", "name": "", "url": "http://localhost:8080/"}
                    ]
                }
            }
        }"#;
        let parsed = parse_chromium_bookmarks(json).unwrap();
        assert_eq!(
            parsed,
            vec![
                ("Rust".into(), "https://www.rust-lang.org/".into()),
                ("GitHub".into(), "https://github.com/".into()),
                (
                    "http://localhost:8080/".into(),
                    "http://localhost:8080/".into()
                ),
            ]
        );
    }

    #[test]
    fn parse_and_export_html_bookmarks_roundtrip() {
        let original = vec![
            (
                "Q&A <Rust>".to_string(),
                "https://doc.rust-lang.org/book/".to_string(),
            ),
            (
                "YouTube \"Live\"".to_string(),
                "https://www.youtube.com/".to_string(),
            ),
        ];
        let html = format_html_bookmarks(&original);
        assert!(html.contains("<!DOCTYPE NETSCAPE-Bookmark-file-1>"));
        let reparsed = parse_html_bookmarks(&html);
        assert_eq!(reparsed, original);

        let extra = "<DT><A HREF='javascript:void(0)'>Bad</A><DT><a HREF=\"https://example.org/\">Ex &amp; Co</a>";
        let only_safe = parse_html_bookmarks(extra);
        assert_eq!(
            only_safe,
            vec![("Ex & Co".into(), "https://example.org/".into())]
        );
    }

    #[test]
    fn parse_csv_chrome_and_firefox_headers_with_quotes() {
        let chrome_csv = "\u{feff}name,url,username,password\r\n\
            GitHub,https://github.com/login,\"user,one\",\"p\"\"ass,word\"\r\n\
            Blank,https://empty.example/,u,\r\n";
        let parsed_chrome = parse_passwords_csv(chrome_csv).unwrap();
        assert_eq!(
            parsed_chrome,
            vec![(
                "https://github.com".into(),
                "github.com".into(),
                "user,one".into(),
                "p\"ass,word".into()
            )]
        );

        let firefox_csv = "url,username,password\n\
            http://localhost:3000/login,admin,\"s3cr\"\"et\"\n";
        let parsed_ff = parse_passwords_csv(firefox_csv).unwrap();
        assert_eq!(
            parsed_ff,
            vec![(
                "http://localhost:3000".into(),
                "localhost".into(),
                "admin".into(),
                "s3cr\"et".into()
            )]
        );
    }

    #[test]
    fn export_csv_escapes_commas_and_quotes() {
        let entries = vec![Credential {
            id: 1,
            origin: "https://example.com".into(),
            host: "example.com".into(),
            username: "a,b".into(),
            password: "x\"y".into(),
            updated: 0,
        }];
        let csv = format_passwords_csv(&entries);
        assert_eq!(
            csv,
            "name,url,username,password\r\nexample.com,https://example.com,\"a,b\",\"x\"\"y\"\r\n"
        );
        let roundtrip = parse_passwords_csv(&csv).unwrap();
        assert_eq!(
            roundtrip,
            vec![(
                "https://example.com".into(),
                "example.com".into(),
                "a,b".into(),
                "x\"y".into()
            )]
        );
    }
}
