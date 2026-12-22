//! Defer the WebView2 command until the UI loop can display the menu.
//! The runtime supplies labels and command IDs and executes its own commands.
use super::*;
use webview2_com::{take_pwstr, ContextMenuRequestedEventHandler};
use windows::core::{Interface, BOOL, PWSTR};

pub struct WebMenu {
    args: ICoreWebView2ContextMenuRequestedEventArgs,
    deferral: ICoreWebView2Deferral,
    anchor: Anchor,
    list: Vec<Row>,
    link_url: Option<String>,
}
impl Drop for WebMenu {
    fn drop(&mut self) {
        unsafe {
            let _ = self.deferral.Complete();
        }
    }
}

impl WebMenu {
    pub fn append_separator(&mut self) {
        if self.list.last().is_some_and(|r| !r.title.is_empty() || r.action != A::None) {
            self.list.push(Row::new("", A::None));
        }
    }

    pub fn append_action(&mut self, label: &str, action: A) {
        self.list.push(Row::new(label, action));
    }

    pub fn take_link(&mut self) -> Option<String> {
        self.link_url.take()
    }

    pub fn show(mut self, owner: HWND, view: &WebView) -> Option<A> {
        unsafe {
            if GetForegroundWindow() != owner {
                return None;
            }
            // The renderer has its own keyboard queue. Mouse capture alone
            // doesn't route arrows and Escape to our non-activating popup.
            SetFocus(owner);
            let choice = present(owner, &mut self.list, self.anchor);
            if GetForegroundWindow() == owner && GetFocus() == owner {
                let _ = view.focus();
            }
            match choice {
                Some(A::Item(command)) => {
                    let _ = self.args.SetSelectedCommandId(command as i32);
                    None
                }
                None => {
                    let _ = self.args.SetHandled(false);
                    None
                }
                Some(other) => Some(other),
            }
        }
    }
}

pub fn attach(view: &WebView, h: HWND, id: u64) {
    let Ok(web) = view.webview().cast::<ICoreWebView2_11>() else {
        return;
    };
    unsafe {
        let mut host = windows::Win32::Foundation::HWND::default();
        if view.controller().ParentWindow(&mut host).is_err() {
            return;
        }
        let mut token = 0;
        let _ = web.add_ContextMenuRequested(
            &ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                let Some(args) = args else { return Ok(()) };
                if system_required() {
                    return Ok(());
                }
                let Ok(collection) = args.MenuItems() else {
                    return Ok(());
                };
                let mut budget = 512;
                let Some(list) = read(&collection, 0, &mut budget) else {
                    return Ok(());
                };
                if list.is_empty() {
                    return Ok(());
                }
                let mut location = windows::Win32::Foundation::POINT::default();
                let mut anchor = Anchor::cursor();
                if args.Location(&mut location).is_ok() && !host.0.is_null() {
                    let mut pt = POINT {
                        x: location.x,
                        y: location.y,
                    };
                    if ClientToScreen(host.0, &mut pt) != 0 {
                        anchor.point = pt;
                    }
                }
                let link_url = args.ContextMenuTarget().ok().and_then(|target| {
                    let mut has_link = BOOL::default();
                    if target.HasLinkUri(&mut has_link).is_ok() && has_link.as_bool() {
                        let mut uri = PWSTR::null();
                        if target.LinkUri(&mut uri).is_ok() {
                            let s = take_pwstr(uri);
                            return allowed(&s).then_some(s);
                        }
                    }
                    None
                });
                if let Ok(deferral) = args.GetDeferral() {
                    let request = WebMenu {
                        args,
                        deferral,
                        anchor,
                        list,
                        link_url,
                    };
                    if request.args.SetHandled(true).is_ok() {
                        send(h, Event::WebMenu(id, request));
                    }
                }
                Ok(())
            })),
            &mut token,
        );
    }
}

fn clean_label(s: &str) -> String {
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '&' {
            if chars.peek() != Some(&'&') {
                continue;
            }
            chars.next();
        }
        if !ch.is_control() {
            out.push(ch);
        }
    }
    out
}

unsafe fn read(
    collection: &ICoreWebView2ContextMenuItemCollection,
    depth: u32,
    budget: &mut u32,
) -> Option<Vec<Row>> {
    let mut count = 0;
    collection.Count(&mut count).ok()?;
    if depth > 6 || count > *budget {
        return None;
    }
    *budget -= count;
    let mut items = Vec::with_capacity(count as usize);
    for i in 0..count {
        let item = collection.GetValueAtIndex(i).ok()?;
        let mut kind = Default::default();
        item.Kind(&mut kind).ok()?;
        if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SEPARATOR {
            items.push(Row::new("", A::None));
            continue;
        }
        let mut label = PWSTR::null();
        item.Label(&mut label).ok()?;
        let title = clean_label(&take_pwstr(label));
        if title.trim().is_empty() {
            return None;
        }
        let mut name = PWSTR::null();
        item.Name(&mut name).ok()?;
        let name = take_pwstr(name);
        let mut hint = PWSTR::null();
        let hint = if item.ShortcutKeyDescription(&mut hint).is_ok() && !hint.is_null() {
            take_pwstr(hint)
        } else {
            String::new()
        };
        let mut enabled = BOOL::default();
        item.IsEnabled(&mut enabled).ok()?;
        let mut checked = BOOL::default();
        if kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_CHECK_BOX
            || kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_RADIO
        {
            item.IsChecked(&mut checked).ok()?;
        }
        let mut command = 0;
        let branch = kind == COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_SUBMENU;
        let children = if branch {
            read(&item.Children().ok()?, depth + 1, budget)?
        } else {
            item.CommandId(&mut command).ok()?;
            vec![]
        };
        let action = if enabled.as_bool() && (!branch || !children.is_empty()) {
            A::Item(command as usize)
        } else {
            A::None
        };
        let checked = checked.as_bool();
        let glyph = if checked {
            '\u{f00c}'
        } else {
            web_glyph(&name)
        };
        items.push(Row {
            title,
            hint,
            glyph,
            action,
            checked,
            children,
            back: false,
        });
    }
    Some(items)
}

fn web_glyph(name: &str) -> char {
    match name {
        "back" => '\u{f060}',
        "forward" => '\u{f061}',
        "reload" => '\u{f2f9}',
        "saveAs" | "saveImageAs" | "saveLinkAs" | "saveVideoAs" => '\u{f019}',
        "print" => '\u{f02f}',
        "viewPageSource" | "viewFrameSource" => '\u{f121}',
        "inspectElement" => '\u{f246}',
        "selectAll" => '\u{f0c8}',
        "cut" => '\u{f0c4}',
        "copy" | "copyImage" => '\u{f0c5}',
        "paste" | "pasteAndMatchStyle" => '\u{f0ea}',
        "undo" => '\u{f0e2}',
        "redo" => '\u{f01e}',
        "copyLinkLocation" | "copyImageLocation" | "copyVideoLocation" => '\u{f0c1}',
        _ if name.starts_with("open") => '\u{f35d}',
        _ if name.contains("earch") => '\u{f002}',
        _ => '\u{f111}',
    }
}

#[test]
fn web_labels_preserve_literal_ampersands() {
    assert_eq!(clean_label("&Save && print"), "Save & print");
    assert_eq!(clean_label("Коп&ировать"), "Копировать");
}
