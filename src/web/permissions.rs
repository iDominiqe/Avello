//! Avello owns the decisions for managed HTTP(S) permissions. Remove legacy
//! Chromium overrides before the first site navigates on this shared profile.
use super::*;
use std::{cell::Cell, rc::Rc};
use webview2_com::{
    GetNonDefaultPermissionSettingsCompletedHandler, SetPermissionStateCompletedHandler,
};

pub(super) fn key(kind: COREWEBVIEW2_PERMISSION_KIND) -> Option<&'static str> {
    match kind {
        COREWEBVIEW2_PERMISSION_KIND_CAMERA => Some("camera"),
        COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => Some("microphone"),
        COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => Some("geolocation"),
        COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => Some("notifications"),
        COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => Some("clipboard"),
        COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => Some("downloads"),
        _ => None,
    }
}

#[derive(Default)]
pub enum Gate {
    #[default]
    New,
    Pending(Vec<(u64, String)>),
    Ready,
    Failed,
}

impl Gate {
    pub fn queue(&mut self, id: u64, url: &str) -> bool {
        let Self::Pending(loads) = self else {
            return false;
        };
        if let Some((_, current)) = loads.iter_mut().find(|(tab, _)| *tab == id) {
            *current = url.to_owned();
        } else {
            loads.push((id, url.to_owned()));
        }
        true
    }

    pub fn prepare(&mut self, view: &WebView, owner: HWND) {
        if !matches!(self, Self::New | Self::Failed) {
            return;
        }
        *self = Self::Pending(Vec::new());
        reset_legacy(view, move |ok| send(owner, Event::PermissionsReady(ok)));
    }
}

// Each outstanding callback holds a reference. Notify the UI after the last
// reset completes, even if enumeration or a COM call failed synchronously.
struct Batch {
    ok: Cell<bool>,
    done: Option<Box<dyn FnOnce(bool)>>,
}
impl Drop for Batch {
    fn drop(&mut self) {
        if let Some(done) = self.done.take() {
            done(self.ok.get());
        }
    }
}

fn reset_legacy(view: &WebView, done: impl FnOnce(bool) + 'static) {
    let batch = Rc::new(Batch {
        ok: Cell::new(true),
        done: Some(Box::new(done)),
    });
    let start = || -> windows::core::Result<()> {
        unsafe {
            let profile = view
                .webview()
                .cast::<ICoreWebView2_13>()?
                .Profile()?
                .cast::<ICoreWebView2Profile4>()?;
            let target = profile.clone();
            let pending = batch.clone();
            profile.GetNonDefaultPermissionSettings(
                &GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(
                    move |status, list| {
                        let Some(settings) = list.filter(|_| status.is_ok()) else {
                            pending.ok.set(false);
                            return Ok(());
                        };
                        let mut count = 0;
                        if settings.Count(&mut count).is_err() {
                            pending.ok.set(false);
                        }
                        for i in 0..count {
                            if settings
                                .GetValueAtIndex(i)
                                .and_then(|s| reset_one(&target, &s, &pending))
                                .is_err()
                            {
                                pending.ok.set(false);
                            }
                        }
                        Ok(())
                    },
                )),
            )
        }
    };
    if start().is_err() {
        batch.ok.set(false);
    }
}

unsafe fn reset_one(
    profile: &ICoreWebView2Profile4,
    setting: &ICoreWebView2PermissionSetting,
    batch: &Rc<Batch>,
) -> windows::core::Result<()> {
    let mut kind = COREWEBVIEW2_PERMISSION_KIND_CAMERA;
    setting.PermissionKind(&mut kind)?;
    if key(kind).is_none() {
        return Ok(());
    }
    let mut raw = PWSTR::null();
    setting.PermissionOrigin(&mut raw)?;
    let origin = take_pwstr(raw);
    if !allowed(&origin) {
        return Ok(());
    }
    let pending = batch.clone();
    profile.SetPermissionState(
        kind,
        &HSTRING::from(origin),
        COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
        &SetPermissionStateCompletedHandler::create(Box::new(move |status| {
            if status.is_err() {
                pending.ok.set(false);
            }
            Ok(())
        })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "Requires Windows WebView2 Runtime"]
    fn old_allow_and_deny_are_both_removed_before_navigation() {
        use crate::runtime_test::pump;
        unsafe {
            assert!(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0);
            let h = CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                640,
                480,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!h.is_null());
            let dir =
                std::env::temp_dir().join(format!("Avello-Perms-{}", passwords::random_nonce()));
            let mut context = WebContext::new(Some(dir.clone()));
            let view = WebViewBuilder::new_with_web_context(&mut context)
                .with_visible(false)
                .build_as_child(&Host(h))
                .unwrap();
            let profile = view
                .webview()
                .cast::<ICoreWebView2_13>()
                .unwrap()
                .Profile()
                .unwrap()
                .cast::<ICoreWebView2Profile4>()
                .unwrap();
            for (kind, state) in [
                (
                    COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
                    COREWEBVIEW2_PERMISSION_STATE_ALLOW,
                ),
                (
                    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS,
                    COREWEBVIEW2_PERMISSION_STATE_DENY,
                ),
            ] {
                let done = Rc::new(Cell::new(None));
                let result = done.clone();
                profile
                    .SetPermissionState(
                        kind,
                        &HSTRING::from("https://avello.invalid"),
                        state,
                        &SetPermissionStateCompletedHandler::create(Box::new(move |status| {
                            result.set(Some(status.is_ok()));
                            Ok(())
                        })),
                    )
                    .unwrap();
                pump(|| done.get().is_some());
                assert_eq!(done.get(), Some(true));
            }
            let count = || {
                let done = Rc::new(Cell::new(None));
                let result = done.clone();
                profile
                    .GetNonDefaultPermissionSettings(
                        &GetNonDefaultPermissionSettingsCompletedHandler::create(Box::new(
                            move |_, list| {
                                let mut n = 0;
                                if let Some(settings) = list {
                                    settings.Count(&mut n)?;
                                    result.set(Some(n));
                                }
                                Ok(())
                            },
                        )),
                    )
                    .unwrap();
                pump(|| done.get().is_some());
                done.get().unwrap()
            };
            assert_eq!(count(), 2);
            for _ in 0..2 {
                let done = Rc::new(Cell::new(None));
                let result = done.clone();
                reset_legacy(&view, move |ok| result.set(Some(ok)));
                pump(|| done.get().is_some());
                assert_eq!(done.get(), Some(true));
                assert_eq!(count(), 0);
            }
            drop(profile);
            drop(view);
            drop(context);
            DestroyWindow(h);
            CoUninitialize();
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    #[test]
    fn queued_loads_keep_only_the_latest_address_per_tab() {
        let mut gate = Gate::Pending(vec![]);
        assert!(gate.queue(42, "https://first.example"));
        assert!(gate.queue(11, "https://second.example"));
        assert!(gate.queue(42, "https://last.example"));
        let Gate::Pending(loads) = gate else {
            unreachable!()
        };
        assert_eq!(
            loads,
            vec![
                (42, "https://last.example".into()),
                (11, "https://second.example".into())
            ]
        );
        assert!(!Gate::Ready.queue(42, "https://next.example"));
    }
}
