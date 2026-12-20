use super::*;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
pub(crate) fn pump(mut ready: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(
            start.elapsed() < Duration::from_secs(12),
            "WebView2 timeout"
        );
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}
// Changing the profile preference is asynchronous in the renderer.
fn check_scheme(view: &WebView, light: bool, domain: Option<&str>) {
    let start = Instant::now();
    loop {
        let result = Arc::new(std::sync::Mutex::new(None));
        let got = result.clone();
        view.evaluate_script_with_callback(
            r#"[location.hostname, matchMedia('(prefers-color-scheme: dark)').matches,
                matchMedia('(prefers-color-scheme: light)').matches,
                document.documentElement.getAttribute('data-color-mode'),
                document.documentElement.hasAttribute('dark'),
                getComputedStyle(document.body).backgroundColor]"#,
            move |value| *got.lock().unwrap() = Some(value),
        ).unwrap();
        pump(|| result.lock().unwrap().is_some());
        let value = result.lock().unwrap().take().unwrap();
        let state: serde_json::Value = serde_json::from_str(&value).unwrap();
        if domain.is_none_or(|host| state[0] == host) && state[1] == (!light) && state[2] == light {
            println!("Page appearance {state}");
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(5), "light={light}, {state}");
        let last = Instant::now();
        pump(|| last.elapsed() >= Duration::from_millis(100));
    }
}

#[test]
#[ignore = "Requires Windows WebView2 and public GitHub and YouTube access"]
fn live_site_appearance() {
    unsafe {
        assert!(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0);
        let h = CreateWindowExW(
            0, wide("STATIC").as_ptr(), null(), WS_OVERLAPPEDWINDOW,
            0, 0, 980, 700, null_mut(), null_mut(), GetModuleHandleW(null()), null(),
        );
        assert!(!h.is_null());
        let dir = std::env::temp_dir().join(format!("Avello-Colors-{}", passwords::random_nonce()));
        let mut context = WebContext::new(Some(dir.clone()));
        let mut prefs = Prefs::default();
        let mut views: Vec<WebView> = Vec::new();
        for url in ["https://github.com/iDominiqe/Avello", "https://www.youtube.com/"] {
            let ready = Arc::new(AtomicBool::new(false));
            let done = ready.clone();
            let mut builder = WebViewBuilder::new_with_web_context(&mut context)
                .with_additional_browser_args(WEB_ARGS)
                .with_on_page_load_handler(move |e, _| {
                    done.store(matches!(e, wry::PageLoadEvent::Finished), Ordering::SeqCst)
                });
            if let Some(first) = views.first() {
                builder = builder.with_environment(first.environment());
            }
            let view = builder.build_as_child(&Host(h)).unwrap();
            website_scheme(&view, &prefs).unwrap();
            view.load_url(url).unwrap();
            pump(|| ready.load(Ordering::SeqCst));
            views.push(view);
        }
        for light in [false, true, false] {
            prefs.native_theme(usize::from(light));
            website_scheme(&views[0], &prefs).unwrap();
            let start = Instant::now();
            pump(|| start.elapsed() > Duration::from_millis(800));
            for (view, domain) in views.iter().zip(["github.com", "www.youtube.com"]) {
                check_scheme(view, light, Some(domain));
            }
        }
        drop(views);
        drop(context);
        DestroyWindow(h);
        CoUninitialize();
        let _ = std::fs::remove_dir_all(dir);
    }
}
#[test]
#[ignore = "Requires Windows WebView2 Runtime"]
fn sleep_and_resume() {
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
        let mut tab = Tab::blank(1);
        let dir = std::env::temp_dir().join(format!("Avello-Test-{}", std::process::id()));
        let mut context = WebContext::new(Some(dir.clone()));
        let ready = Arc::new(AtomicBool::new(false));
        let flag = ready.clone();
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_additional_browser_args(WEB_ARGS)
            .with_visible(false)
            .with_browser_extensions_enabled(true)
            .with_initialization_script(include_str!("guard.js"))
            .with_html("<input id='draft'>")
            .with_on_page_load_handler(move |event, _| {
                flag.store(
                    matches!(event, wry::PageLoadEvent::Finished),
                    Ordering::SeqCst,
                )
            })
            .build_as_child(&Host(h))
            .unwrap();
        pump(|| ready.load(Ordering::SeqCst));
        tools::enable(&view);
        let mut prefs = Prefs::default();
        for light in [false, true] {
            prefs.native_theme(usize::from(light));
            website_scheme(&view, &prefs).unwrap();
            check_scheme(&view, light, None);
        }
        let mut enabled = windows::core::BOOL::default();
        view.webview()
            .Settings()
            .unwrap()
            .AreDevToolsEnabled(&mut enabled)
            .unwrap();
        assert!(enabled.as_bool());
        tools::request(&view, h);
        pump(|| {
            QUEUE.with(|q| match q.borrow_mut().pop_front() {
                Some(Event::PageCode(data)) => {
                    let (html, dom) = data.unwrap();
                    assert!(dom && html.contains("draft"));
                    tools::verify_search(h, &html);
                    true
                }
                _ => false,
            })
        });
        let done = ready.clone();
        ready.store(false, Ordering::SeqCst);
        view.evaluate_script_with_callback(
            "document.getElementById('draft').value='saved'",
            move |_| done.store(true, Ordering::SeqCst),
        )
        .unwrap();
        pump(|| ready.load(Ordering::SeqCst));
        let checked = ready.clone();
        ready.store(false, Ordering::SeqCst);
        view.evaluate_script_with_callback("window.__avelloCanSleep()", move |res| {
            checked.store(res == "false", Ordering::SeqCst)
        })
        .unwrap();
        pump(|| ready.load(Ordering::SeqCst));
        // Verify onbeforeunload, active video/audio, and RTCPeerConnection protections in guard.js.
        let guard_ok = ready.clone();
        ready.store(false, Ordering::SeqCst);
        view.evaluate_script_with_callback(
            "(()=>{document.body.innerHTML='<video id=v></video>';const v=document.getElementById('v');Object.defineProperty(v,'paused',{get:()=>false});const vBlk=window.__avelloCanSleep()===false;v.remove();window.onbeforeunload=()=>'unsaved';const buBlk=window.__avelloCanSleep()===false;window.onbeforeunload=null;let rtcBlk=true;if(typeof RTCPeerConnection==='function'){const pc=new RTCPeerConnection();Object.defineProperty(pc,'connectionState',{value:'connected'});rtcBlk=window.__avelloCanSleep()===false;pc.close();}return vBlk&&buBlk&&rtcBlk;})()",
            move |res| guard_ok.store(res == "true", Ordering::SeqCst),
        )
        .unwrap();
        pump(|| ready.load(Ordering::SeqCst));
        let restore_input = ready.clone();
        ready.store(false, Ordering::SeqCst);
        view.evaluate_script_with_callback(
            "document.body.innerHTML=\"<input id='draft'>\";document.getElementById('draft').value='saved';",
            move |_| restore_input.store(true, Ordering::SeqCst),
        )
        .unwrap();
        pump(|| ready.load(Ordering::SeqCst));
        tab.web = Some(view);
        tab.capture = true;
        assert!(!tab.suspend(h));
        tab.capture = false;
        let mut monitor = resources::Monitor::default();
        monitor.update(std::slice::from_ref(&tab));
        println!("{:?}", monitor.rows);
        assert!(!monitor.rows[2].starts_with("0.0 "));
        tab.pinned = true;
        assert!(!tab.suspend(h));
        tab.pinned = false;
        tab.busy = true;
        assert!(!tab.suspend(h));
        tab.busy = false;
        assert!(tab.suspend(h));
        pump(|| QUEUE.with(|q| matches!(q.borrow_mut().pop_front(), Some(Event::Suspended(1)))));
        assert!(tab.sleeping());
        tab.pending = false;
        tab.wake();
        let done = ready.clone();
        ready.store(false, Ordering::SeqCst);
        tab.web
            .as_ref()
            .unwrap()
            .evaluate_script_with_callback("document.getElementById('draft').value", move |s| {
                done.store(s.contains("saved"), Ordering::SeqCst)
            })
            .unwrap();
        pump(|| ready.load(Ordering::SeqCst));
        assert!(!tab.sleeping());
        // Check the actual controller after wake, split resizing and reselect.
        tab.reveal();
        tab.resize_view(R(4, 8, 300, 360));
        tab.resize_view(R(4, 8, 300, 360));
        let assert_view = |tab: &Tab, visible: bool, width: i32| {
            let v = tab.web.as_ref().unwrap();
            let mut shown = Default::default();
            v.controller().IsVisible(&mut shown).unwrap();
            assert_eq!(shown.as_bool(), visible);
            let mut rect = windows::Win32::Foundation::RECT::default();
            v.controller().Bounds(&mut rect).unwrap();
            assert_eq!(rect.right - rect.left, width);
            let core: ICoreWebView2_19 = windows::core::Interface::cast(&v.webview()).unwrap();
            let mut memory = Default::default();
            core.MemoryUsageTargetLevel(&mut memory).unwrap();
            assert_eq!(memory.0, i32::from(!visible));
        };
        assert_view(&tab, true, 300);
        let prefs = Prefs::default();
        // A quick switch hides the view immediately without a memory
        // downgrade. Expiry can then lower the target on the hidden view.
        let before = view_state::trace_snapshot();
        tab.hide(false, &prefs);
        let after = view_state::trace_snapshot();
        assert_eq!(after[0], before[0] + 1);
        assert_eq!(after[2], before[2]);
        tab.reveal();
        assert_eq!(view_state::trace_snapshot()[2], before[2]);
        assert_view(&tab, true, 300);
        tab.hide(false, &prefs);
        tab.memory_target(true);
        tab.hide(true, &prefs);
        assert_view(&tab, false, 300);
        tab.resize_view(R(0, 0, 600, 360));
        tab.reveal();
        tab.reveal();
        assert_view(&tab, true, 600);
        SetWindowPos(
            h,
            HWND_BOTTOM,
            -30000,
            -30000,
            640,
            480,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        web::thumbnail(&tab, h);
        pump(|| {
            QUEUE.with(|q|matches!(q.borrow_mut().pop_front(),Some(Event::Thumbnail(1,_,web::Thumb(_,w,h))) if w>0 && h>0 && w<=264 && h<=112))
        });
        passwords::verify(tab.web.as_ref().unwrap(), h, |kind| {
            pump(|| {
                QUEUE.with(|q| match q.borrow_mut().pop_front() {
                    Some(Event::Cleared(k, ok)) => {
                        assert_eq!(k, kind);
                        assert!(ok);
                        true
                    }
                    _ => false,
                })
            });
        });
        let view = tab.web.as_ref().unwrap();
        let injected = ready.clone();
        ready.store(false, Ordering::SeqCst);
        view.evaluate_script_with_callback(
            "document.body.innerHTML=\"<form><input id='u' type='text'><input id='p' type='password'></form>\";",
            move |_| injected.store(true, Ordering::SeqCst),
        )
        .unwrap();
        pump(|| ready.load(Ordering::SeqCst));
        assert!(passwords::fill_tab(view, "avello_user", "S3cret!Pass"));
        let filled = ready.clone();
        ready.store(false, Ordering::SeqCst);
        view.evaluate_script_with_callback(
            "document.getElementById('u').value + ':' + document.getElementById('p').value",
            move |s| filled.store(s.contains("avello_user:S3cret!Pass"), Ordering::SeqCst),
        )
        .unwrap();
        pump(|| ready.load(Ordering::SeqCst));
        let ext_dir = dir.join("test-mv3-ext");
        std::fs::create_dir_all(&ext_dir).unwrap();
        std::fs::write(
            ext_dir.join("manifest.json"),
            r#"{"manifest_version":3,"name":"Avello Test Ext","version":"1.0.0"}"#,
        )
        .unwrap();
        let metadata = ext_dir.join("_metadata");
        std::fs::create_dir_all(&metadata).unwrap();
        std::fs::write(metadata.join("test.txt"), "fixture").unwrap();
        let imported = dir.join("imported-extension");
        extensions::copy_dir_safe(&ext_dir, &imported).unwrap();
        assert!(metadata.exists() && !imported.join("_metadata").exists());
        extensions::verify_runtime(view, h, &imported, |pred| pump(pred));
        assert!(!web::is_muted(view));
        assert!(web::set_muted(view, true));
        assert!(web::is_muted(view));
        assert!(web::set_muted(view, false));
        assert!(!web::is_muted(view));
        find::verify_runtime(view, |flag| pump(|| flag.load(Ordering::SeqCst)));
        let loaded = ready.clone();
        ready.store(false, Ordering::SeqCst);
        view.evaluate_script_with_callback(
            r#"(()=>{document.body.innerHTML='<main><article style="height:64px"><b>Avello</b><span>Test</span></article></main>'.repeat(10000);
                document.title='Long feed';window.scrollTo(0,120000);
                return document.getElementsByTagName('article').length===10000 && scrollY===120000})()"#,
            move |s|loaded.store(s=="true",Ordering::SeqCst)).unwrap();
        pump(|| ready.load(Ordering::SeqCst));
        let scrolled = ready.clone();
        ready.store(false, Ordering::SeqCst);
        view.evaluate_script_with_callback(
            "window.scrollBy({top:2400,behavior:'smooth'});true",
            move |_| {},
        )
        .unwrap();
        let pending = Arc::new(AtomicBool::new(false));
        pump(|| {
            if ready.load(Ordering::SeqCst) {
                return true;
            }
            if !pending.swap(true, Ordering::SeqCst) {
                let flag = scrolled.clone();
                let done = pending.clone();
                view.evaluate_script_with_callback("scrollY >= 122399", move |s| {
                    flag.store(s == "true", Ordering::SeqCst);
                    done.store(false, Ordering::SeqCst);
                })
                .unwrap();
            }
            false
        });
        drop(tab);
        shield::verify_runtime(&mut context, h, |flag| pump(|| flag.load(Ordering::SeqCst)));
        drop(context);
        DestroyWindow(h);
        CoUninitialize();
        let _ = std::fs::remove_dir_all(dir);
    }
}

pub fn verify_source(view: &WebView, h: HWND, no_store: bool) {
    tools::request(view, h);
    pump(|| {
        QUEUE.with(|q| match q.borrow_mut().pop_front() {
            Some(Event::PageCode(data)) => {
                let (html, dom) = data.unwrap();
                assert!(html.contains("<title>fixture</title>"));
                if !no_store || !dom {
                    assert!(
                        !dom && html.starts_with("<!doctype html>"),
                        "dom={dom} {html}"
                    );
                }
                true
            }
            _ => false,
        })
    });
}
