use super::*;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc,
    },
    time::Duration,
};
fn pump(mut ready: impl FnMut() -> bool) {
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
        tab.web.as_ref().unwrap().set_visible(true).unwrap();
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
        extensions::verify_runtime(view, h, &ext_dir, |pred| pump(pred));
        drop(tab);
        shield::verify_runtime(&mut context, h, |flag| pump(|| flag.load(Ordering::SeqCst)));
        drop(context);
        DestroyWindow(h);
        CoUninitialize();
        let _ = std::fs::remove_dir_all(dir);
    }
}
