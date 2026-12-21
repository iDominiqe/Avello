use super::*;
use std::sync::{Arc, Mutex};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Source {
    Tab(u64),
    Bookmark,
    History,
    Google,
}
#[derive(Clone)]
pub struct Entry {
    pub title: String,
    pub value: String,
    pub source: Source,
}
#[derive(Default)]
pub struct Popup {
    pub window: HWND,
    pub downloads: bool,
    pub media: bool,
    pub media_id: Option<u64>,
    pub media_hover: Option<media::Control>,
    pub volume_drag: bool,
    pub list: Vec<Entry>,
    pub selected: Option<usize>,
    pub hover: Option<usize>,
    pub width: i32,
    pub query: String,
    pub generation: u64,
    pub inbox: Arc<Mutex<Option<(u64, Vec<String>)>>>,
    pub running: bool,
    pub queued: bool,
}
fn local(query: &str, tabs: &[Tab], active: usize, marks: &Links, history: &Links) -> Vec<Entry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return vec![];
    }
    let mut rows = vec![];
    let mut seen = std::collections::HashSet::new();
    let mut add = |title: &str, url: &str, source| {
        let lower = url.to_lowercase();
        let address = lower
            .split_once("://")
            .map_or(lower.as_str(), |(_, s)| s)
            .trim_start_matches("www.");
        let score = if address.starts_with(&q) || lower.starts_with(&q) {
            0
        } else if title.to_lowercase().starts_with(&q) {
            1
        } else if lower.contains(&q) || title.to_lowercase().contains(&q) {
            2
        } else {
            return;
        };
        if allowed(url) && seen.insert(url.to_string()) {
            rows.push((
                score,
                Entry {
                    title: title.into(),
                    value: url.into(),
                    source,
                },
            ));
        }
    };
    for (i, t) in tabs.iter().enumerate() {
        if i != active {
            add(&t.title, &t.url, Source::Tab(t.id));
        }
    }
    for (title, url) in marks {
        add(title, url, Source::Bookmark);
    }
    for (title, url) in history {
        add(title, url, Source::History);
    }
    rows.sort_by_key(|r| r.0);
    rows.into_iter().take(7).map(|r| r.1).collect()
}
fn online_query(q: &str) -> bool {
    (3..=80).contains(&q.chars().count())
        && q.chars().all(|c| c.is_alphabetic() || c == ' ' || c == '-')
}
impl Browser {
    pub fn hide_popup(&mut self) {
        let p = &mut self.popup;
        p.generation = p.generation.wrapping_add(1);
        p.query.clear();
        p.list.clear();
        p.selected = None;
        p.hover = None;
        p.queued = false;
        unsafe {
            let captured=p.downloads || p.media;
            p.downloads=false;
            p.media=false;
            p.media_id=None;
            p.media_hover=None;
            p.volume_drag=false;
            if captured && GetCapture()==p.window {ReleaseCapture();}
            KillTimer(self.h, 3);
            ShowWindow(p.window, SW_HIDE);
        }
    }
    pub fn suggest(&mut self) {
        self.clear_preview();
        self.hide_popup();
        unsafe {
            if GetFocus() != self.edit || GetWindowTextLengthW(self.edit) > 2048 {
                return;
            }
            let mut buf = [0u16; 2049];
            let n = GetWindowTextW(self.edit, buf.as_mut_ptr(), 2049);
            let query = String::from_utf16_lossy(&buf[..n as usize]);
            self.popup.list = local(&query, &self.tabs, self.active, &self.marks, &self.history);
            if self.prefs.google_tips && online_query(&query) {
                SetTimer(self.h, 3, 350, None);
            }
            self.popup.query = query;
        }
        self.position_popup();
    }
    pub fn show_download_popup(&mut self) {
        self.hide_popup();
        self.popup.downloads=true;
        self.position_popup();
        unsafe { SetCapture(self.popup.window); }
    }
    pub fn compact_height(&self)->i32 {
        84+56*self.downloads.len().clamp(1,4) as i32
    }
    pub fn position_popup(&mut self) {
        let download_height=self.compact_height();
        let (left,top,width)=if self.popup.media {
            (self.w-456,75,414)
        }else if self.popup.downloads {
            (self.w-420,75,400)
        }else if self.home_input {
            let R(x,y,w,h)=self.search_box();(x,y+h+6,w)
        } else {
            let R(x,y,w,h) = chrome::Toolbar::new(self.w).bar;
            (x, y+h+3, w)
        };
        let room = ((self.hgt - top - 15) / 46).clamp(0,7) as usize;
        let p = &mut self.popup;
        p.width = width;
        p.list.truncate(room);
        if p.selected.is_some_and(|i| i >= p.list.len()) {
            p.selected = None
        }
        unsafe {
            if !p.downloads && !p.media && (p.list.is_empty() || width < 245 || GetFocus() != self.edit) {
                ShowWindow(p.window, SW_HIDE);
                return;
            }
            let hwnd = p.window;
            let height = if p.media {322} else if p.downloads {download_height} else {12 + 46 * p.list.len() as i32};
            let w = self.px(width);
            let h = self.px(height);
            let corner=if self.popup.downloads {design::menu_radius()*2}else{26};
            let clip = CreateRoundRectRgn(0, 0, w + 1, h + 1, self.px(corner), self.px(corner));
            if SetWindowRgn(hwnd, clip, 0) == 0 {
                DeleteObject(clip);
            }
            let mut origin = POINT {
                x: self.px(left),
                y: self.px(top),
            };
            ClientToScreen(self.h, &mut origin);
            SetWindowPos(
                hwnd,
                HWND_TOP,
                origin.x,
                origin.y,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            InvalidateRect(hwnd, null(), 0);
        }
    }
    pub fn internet(&mut self) {
        let p = &mut self.popup;
        if !self.prefs.google_tips || !online_query(&p.query) || unsafe { GetFocus() } != self.edit
        {
            return;
        }
        if p.running {
            p.queued = true;
            return;
        }
        let generation = p.generation;
        let q = p.query.clone();
        let inbox = p.inbox.clone();
        let hwnd = self.h as usize;
        p.running = true;
        p.queued = false;
        std::thread::spawn(move || {
            let items = crate::google::fetch(&q).unwrap_or_default();
            *inbox.lock().unwrap() = Some((generation, items));
            unsafe {
                PostMessageW(hwnd as HWND, WM_APP + 5, 0, 0);
            }
        });
    }
    pub fn receive_tips(&mut self) {
        let p = &mut self.popup;
        let Some((generation, items)) = p.inbox.lock().unwrap().take() else {
            return;
        };
        p.running = false;
        if p.queued {
            self.internet();
            return;
        }
        if generation != p.generation || !self.prefs.google_tips {
            return;
        }
        for value in items {
            if p.list.len() >= 7 {
                break;
            }
            if p.list.iter().all(|e| e.value != value) {
                p.list.push(Entry {
                    title: value.clone(),
                    value,
                    source: Source::Google,
                });
            }
        }
        self.position_popup();
    }
    pub fn tip_key(&mut self, key: u32, index: Option<usize>) {
        let p = &mut self.popup;
        if key == 27 {
            self.hide_popup();
            return;
        }
        if p.list.is_empty() {
            return;
        }
        let n = p.list.len();
        if matches!(key, 38 | 40) {
            p.hover = None;
            p.selected = Some(if key == 38 {
                p.selected.unwrap_or(0).checked_sub(1).unwrap_or(n - 1)
            } else {
                p.selected.map_or(0, |i| (i + 1) % n)
            });
            unsafe {
                InvalidateRect(p.window, null(), 0);
            }
            return;
        }
        if key == 46 && index.is_none() && p.selected.is_none() {
            return;
        }
        let Some(row) = p.list.get(index.or(p.selected).unwrap_or(0)).cloned() else {
            return;
        };
        if key == 46 {
            if row.source == Source::History {
                self.history.retain(|(_, u)| u != &row.value);
                self.link_search.invalidate(2);
                self.dirty = true;
                self.save();
                self.suggest();
            }
            return;
        }
        self.hide_popup();
        if key == 9 {
            unsafe {
                SetWindowTextW(self.edit, wide(&row.value).as_ptr());
                let end = GetWindowTextLengthW(self.edit);
                SendMessageW(self.edit, EM_SETSEL, end as usize, end as isize);
                SendMessageW(self.edit, EM_SCROLLCARET, 0, 0);
            }
        } else if let Source::Tab(id) = row.source {
            if let Some(i) = self.tabs.iter().position(|t| t.id == id) {
                self.activate(i);
                self.dirty = true;
            }
        } else if row.source == Source::Google {
            let query = url::form_urlencoded::Serializer::new(String::new())
                .append_pair("q", &row.value)
                .finish();
            self.navigate(format!("https://www.google.com/search?{query}"))
        } else {
            self.navigate(row.value)
        }
    }
}
pub unsafe fn create(h: HWND, instance: HINSTANCE) -> HWND {
    let name = wide("AvelloSuggestions");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(proc),
        hInstance: instance,
        hCursor: LoadCursorW(null_mut(), IDC_HAND),
        lpszClassName: name.as_ptr(),
        ..Default::default()
    });
    CreateWindowExW(
        WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        name.as_ptr(),
        null(),
        WS_POPUP,
        0,
        0,
        1,
        1,
        h,
        null_mut(),
        instance,
        null(),
    )
}
unsafe extern "system" fn proc(h: HWND, m: u32, w: usize, l: isize) -> isize {
    match m {
        WM_ERASEBKGND => return 1,
        WM_MOUSEACTIVATE => return MA_NOACTIVATE as isize,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(h, &mut ps);
            APP.with(|a| {
                if let Ok(state) = a.try_borrow() {
                    if let Some(b) = state.as_ref() {
                        if h == b.preview.window {
                            b.draw_preview(dc)
                        } else if b.popup.media {
                            b.draw_media_panel(dc)
                        } else if b.popup.downloads {
                            b.draw_download_popup(dc)
                        } else {
                            b.draw_tips(dc)
                        }
                    }
                }
            });
            EndPaint(h, &ps);
            return 0;
        }
        WM_CAPTURECHANGED => {
            APP.with(|a| {
                if let Ok(mut state)=a.try_borrow_mut() {
                    if let Some(b)=state.as_mut().filter(|b|b.popup.window==h && (b.popup.downloads || b.popup.media)) {
                        b.hide_popup();
                        b.redraw();
                    }
                }
            });
        }
        WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            APP.with(|a| {
                if let Ok(mut state) = a.try_borrow_mut() {
                    if let Some(b) = state.as_mut() {
                        if h == b.preview.window {
                            return;
                        }
                        if b.popup.media {
                            let x=(l as i16 as f32 / b.scale).floor() as i32;
                            let y=((l>>16) as i16 as f32 / b.scale).floor() as i32;
                            let mut action=b.media_hit(x,y);
                            if m==WM_MOUSEMOVE {
                                if w & 1 == 0 { b.popup.volume_drag=false; }
                                if b.popup.volume_drag {
                                    let op=Browser::media_volume_at(x);
                                    action=Some(op);
                                    if action!=b.popup.media_hover {send(b.h,Event::Act(A::Media(op)));}
                                }
                                if action!=b.popup.media_hover {b.popup.media_hover=action;InvalidateRect(h,null(),0);}
                            }else if m==WM_LBUTTONDOWN || action==Some(media::Control::Panel) {
                                b.popup.volume_drag=matches!(action,Some(media::Control::Volume(_)));
                                b.popup.media_hover=action;
                                if let Some(op)=action {send(b.h,Event::Act(A::Media(op)));}
                            }
                            return;
                        }
                        if b.popup.downloads {
                            let x=(l as i16 as f32 / b.scale).floor() as i32;
                            let y=((l>>16) as i16 as f32 / b.scale).floor() as i32;
                            let height=b.compact_height();
                            let inside=(0..b.popup.width).contains(&x) && (0..height).contains(&y);
                            let row=(inside && (42..height-42).contains(&y)).then(||((y-42)/56) as usize)
                                .filter(|&i| i<b.downloads.len());
                            if m==WM_MOUSEMOVE {
                                if row!=b.popup.hover {b.popup.hover=row;InvalidateRect(h,null(),0);}
                            } else {
                                let action=if let (WM_RBUTTONDOWN,Some(i))=(m,row) {
                                    A::DownloadMenu(b.downloads[i].id)
                                } else if !inside || m==WM_RBUTTONDOWN || y<42 {
                                    A::DownloadPopup
                                } else if let Some(i)=row {
                                    let d=&b.downloads[i];
                                    if x<b.popup.width-52 {A::Page(pages::DOWNLOADS)}
                                    else if d.running || d.resumable {A::Download(d.id,0)}
                                    else if d.completed {A::Download(d.id,3)}
                                    else {A::Page(pages::DOWNLOADS)}
                                } else {A::Page(pages::DOWNLOADS)};
                                send(b.h,Event::Act(action));
                            }
                            return;
                        }
                        if m==WM_RBUTTONDOWN {return;}
                        let y = ((l >> 16) as i16 as f32 / b.scale) as i32 - 6;
                        let i = (y >= 0)
                            .then_some((y / 46) as usize)
                            .filter(|&i| i < b.popup.list.len());
                        if m == WM_MOUSEMOVE {
                            if i != b.popup.hover {
                                b.popup.hover = i;
                                InvalidateRect(h, null(), 0);
                            }
                        } else if let Some(i) = i {
                            let x = (l as i16 as f32 / b.scale) as i32;
                            let del =
                                x > b.popup.width - 42 && b.popup.list[i].source == Source::History;
                            send(b.h, Event::Act(A::Tip(if del { 46 } else { 13 }, Some(i))));
                        }
                    }
                }
            });
            return 0;
        }
        _ => {}
    }
    DefWindowProcW(h, m, w, l)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn order() {
        let mut tab = Tab::blank(8);
        tab.url = "https://www.example.com/".into();
        let history = vec![
            ("example".into(), "https://search.test/".into()),
            ("second".into(), tab.url.clone()),
        ];
        let rows = local("EXAM", &[tab], 99, &vec![], &history);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].source, Source::Tab(8));
        assert!(local("  ", &[], 0, &vec![], &history).is_empty());
    }
    #[test]
    fn bookmarks_and_unicode() {
        let marks = vec![("Почта".into(), "https://example.org/".into())];
        let mut visits = marks.clone();
        visits.extend((0..10).map(|n| ("почта".to_string(), format!("https://example.org/{n}"))));
        let rows = local("поЧ", &[], 0, &marks, &visits);
        assert_eq!(rows.len(), 7);
        assert_eq!(rows[0].source, Source::Bookmark);
        assert_eq!(rows[1].source, Source::History);
        assert_eq!(rows[1].value, "https://example.org/0");
    }
    #[test]
    fn private() {
        for s in [
            "a",
            "x@example.com",
            "https://site",
            "127.0.0.1",
            "code 123",
            "a/b",
        ] {
            assert!(!online_query(s))
        }
        assert!(online_query("погода сегодня"));
    }
}
