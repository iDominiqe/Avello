use super::*;
use policy::{Mode, Pressure};

#[test]
fn opt_in_migration_and_reset() {
    for json in [r#"{"mode":"Fast"}"#, r#"{"preload":"future"}"#, "{}"] {
        let p: Prefs = serde_json::from_str(json).unwrap();
        assert_eq!(p.preload, Preload::Off);
        assert!(!p.page_priority);
    }
    for preload in [Preload::Standard, Preload::Extended, Preload::Turbo] {
        let p = Prefs {
            preload,
            page_priority: true,
            ..Default::default()
        };
        let mut saved: Prefs = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(preload, saved.preload);
        assert!(saved.page_priority);
        saved.reset_performance();
        assert_eq!(saved.preload, Preload::Off);
        assert!(!saved.page_priority);
    }
}

#[test]
fn background_and_private_sessions_do_not_speculate() {
    assert!(!permitted(Preload::Off, false, Mode::Fast, true));
    for enabled in [Preload::Standard, Preload::Extended, Preload::Turbo] {
        for mode in [Mode::Fast, Mode::Balanced, Mode::Eco, Mode::Gaming] {
            assert!(!permitted(enabled, true, mode, true));
            assert!(!permitted(enabled, false, mode, false));
            assert_eq!(
                permitted(enabled, false, mode, true),
                matches!(mode, Mode::Fast | Mode::Balanced)
            );
        }
    }
    assert!(!resources_allow(Pressure::Elevated, true));
    assert!(!resources_allow(Pressure::Critical, true));
    assert!(!resources_allow(Pressure::Normal, false));
    assert!(resources_allow(Pressure::Normal, true));
}

#[test]
fn hints_require_a_public_https_site() {
    for url in [
        "https://localhost/",
        "https://intranet/",
        "https://box.local/",
        "https://test.invalid/",
        "https://127.0.0.1/",
        "https://[::1]/",
        "https://example.com:8443/",
        "http://example.com/",
        "https://admin.example.com/",
        "https://example.com/wp-admin/",
        "https://example.com/LOGIN",
        "https://example.com/cart",
        "https://example.com/payment",
        "https://user@github.com/",
        "https://example.com/?id=5",
        "https://example.com/#token",
        "https://example.com/%6cogin",
    ] {
        assert!(public_site(url).is_none(), "{url}");
    }
    let page = "https://docs.example.co.uk/docs/topic";
    assert_eq!(
        public_site(page),
        Some(("https://docs.example.co.uk".into(), "example.co.uk".into()))
    );
    assert!(page_script(page, Preload::Off).is_none());
    let script = page_script(page, Preload::Extended).unwrap();
    assert!(!script.contains("docs/topic"));
    assert!(script.contains(r#""extended":true"#));
}

#[test]
fn priority_preserves_manual_ceiling_and_never_ratchets_down() {
    let limiter = downloads::Limiter::new(0);
    let mut p = Priority::default();
    let start = Instant::now();
    let mib = 1024 * 1024;
    assert_eq!(p.limit(start, Some(1), false, true, 0), 0);
    let half = p.limit(start, Some(1), false, true, 8 * mib);
    assert_eq!(half, 4 * mib as usize);
    limiter.prioritize(half);
    assert_eq!(limiter.effective_rate(), half);
    assert_eq!(p.limit(start, Some(1), false, true, 4 * mib), half);
    assert_eq!(p.limit(start, None, true, true, 4 * mib), 6 * mib as usize);
    limiter.set(256);
    assert_eq!(limiter.effective_rate(), 256 * 1024);
    limiter.prioritize(p.limit(start, None, false, true, 8 * mib));
    assert_eq!(limiter.effective_rate(), 256 * 1024);
    limiter.set(0);
    assert_eq!(limiter.effective_rate(), 0);
    assert_eq!(p.limit(start, Some(2), false, true, 8 * mib), half);
    assert_eq!(
        p.limit(
            start + Duration::from_secs(10),
            Some(2),
            false,
            true,
            8 * mib
        ),
        0
    );
    assert_eq!(
        p.limit(
            start + Duration::from_secs(11),
            Some(3),
            false,
            false,
            8 * mib
        ),
        0
    );
}

// Alternating fresh profiles. Time only the foreground builder, after the same
// environment setup in each case. No Internet navigation or real user data.
#[test]
#[ignore = "Requires Windows WebView2 Runtime"]
fn webview_warmup() {
    use crate::runtime_test::pump;
    use std::rc::Rc;
    unsafe {
        assert!(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0);
        let h = CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            null(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            800,
            600,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!h.is_null());
        let mut network = Network::default();
        pump(|| {
            network.poll();
            network.sample.is_some()
        });
        println!("Windows unrestricted connection: {}", network.poll());
        drop(network);
        let mut samples = [Vec::new(), Vec::new()];
        for warm in [false, true, true, false, false, true] {
            let dir =
                std::env::temp_dir().join(format!("Avello-Preload-{}", passwords::random_nonce()));
            let mut context = WebContext::new(Some(dir.clone()));
            let got = Rc::new(RefCell::new(None));
            let reply = got.clone();
            create_environment(&dir, move |env| *reply.borrow_mut() = env).unwrap();
            pump(|| got.borrow().is_some());
            let env = got.borrow_mut().take().unwrap();
            let spare = Rc::new(RefCell::new(None));
            if warm {
                let reply = spare.clone();
                start_blank(h, &env, move |controller| *reply.borrow_mut() = controller).unwrap();
                pump(|| spare.borrow().is_some());
                let mut visible = windows::core::BOOL::default();
                spare
                    .borrow()
                    .as_ref()
                    .unwrap()
                    .0
                    .IsVisible(&mut visible)
                    .unwrap();
                assert!(!visible.as_bool());
            }
            let builder = WebViewBuilder::new_with_web_context(&mut context)
                .with_additional_browser_args(WEB_ARGS)
                .with_browser_extensions_enabled(true)
                .with_environment(env)
                .with_visible(false)
                .with_focused(false);
            let start = Instant::now();
            let view = builder.build_as_child(&Host(h)).unwrap();
            let ms = start.elapsed().as_millis();
            samples[usize::from(warm)].push(ms);
            drop(spare);
            let result = Arc::new(std::sync::Mutex::new(None));
            let reply = result.clone();
            let js = format!(
                "{}; HTMLScriptElement.supports('speculationrules')",
                page_script("https://example.com/", Preload::Turbo).unwrap()
            );
            view.evaluate_script_with_callback(&js, move |s| *reply.lock().unwrap() = Some(s))
                .unwrap();
            pump(|| result.lock().unwrap().is_some());
            let supports = result.lock().unwrap().take().unwrap();
            println!("warm={warm} build_ms={ms} speculationrules={supports}");
            assert!(matches!(supports.as_str(), "true" | "false"));
            drop(view);
            drop(context);
            for _ in 0..30 {
                if std::fs::remove_dir_all(&dir).is_ok() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        for s in &mut samples {
            s.sort();
        }
        println!(
            "Median foreground build without/with blank: {} / {} ms",
            samples[0][1], samples[1][1]
        );
        DestroyWindow(h);
        CoUninitialize();
    }
}

// Smoke test only. This measures completed navigations, not perceived speed
// or video playback. Do not persist URLs, page content, cookies or identifiers.
#[test]
#[ignore = "Requires WebView2 and access to four public websites"]
fn live_preload_pages() {
    use crate::runtime_test::pump;
    use std::{rc::Rc, sync::atomic::AtomicBool};
    unsafe {
        assert!(CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0);
        let h = CreateWindowExW(
            0,
            wide("STATIC").as_ptr(),
            null(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            1024,
            768,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!h.is_null());
        let dir = std::env::temp_dir().join(format!(
            "Avello-Preload-Smoke-{}",
            passwords::random_nonce()
        ));
        let mut context = WebContext::new(Some(dir.clone()));
        let got = Rc::new(RefCell::new(None));
        let reply = got.clone();
        create_environment(&dir, move |env| *reply.borrow_mut() = env).unwrap();
        pump(|| got.borrow().is_some());
        let env = got.borrow_mut().take().unwrap();
        let spare = Rc::new(RefCell::new(None));
        let reply = spare.clone();
        start_blank(h, &env, move |controller| *reply.borrow_mut() = controller).unwrap();
        pump(|| spare.borrow().is_some());
        let page = shield::State::default();
        let rules = Rc::new(RefCell::new(shield::Rules::default()));
        let done = Arc::new(AtomicBool::new(false));
        let flag = done.clone();
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_environment(env)
            .with_additional_browser_args(WEB_ARGS)
            .with_visible(false)
            .with_browser_extensions_enabled(true)
            .with_initialization_script(include_str!("../guard.js"))
            .with_navigation_handler(shield::navigation_handler(page.clone(), rules.clone()))
            .with_on_page_load_handler(move |ev, _| {
                flag.store(matches!(ev, wry::PageLoadEvent::Finished), Ordering::SeqCst)
            })
            .build_as_child(&Host(h))
            .unwrap();
        drop(spare);
        shield::attach(&view, h, page.clone(), rules).unwrap();
        let mut failed = Vec::new();
        for (name, url) in [
            ("GitHub", "https://github.com/iDominiqe/Avello"),
            ("YouTube", "https://www.youtube.com/"),
            ("Pinterest", "https://www.pinterest.com/"),
            ("WordPress", "https://wordpress.org/themes/"),
        ] {
            let start = Instant::now();
            done.store(false, Ordering::SeqCst);
            shield::load_url(&view, &page, url).unwrap();
            pump(|| done.load(Ordering::SeqCst) || start.elapsed() >= Duration::from_secs(10));
            let origin = serde_json::to_string(&public_site(url).unwrap().0).unwrap();
            let check = format!("[location.origin==={origin}, performance.getEntriesByType('navigation')[0]?.responseStatus, !!document.body, !!document.title, document.readyState]");
            let probe = |script: &str| -> serde_json::Value {
                let sample = Arc::new(std::sync::Mutex::new(None));
                let reply = sample.clone();
                view.evaluate_script_with_callback(script, move |s| {
                    *reply.lock().unwrap() = Some(s)
                })
                .unwrap();
                pump(|| sample.lock().unwrap().is_some());
                let value = sample.lock().unwrap().take().unwrap();
                serde_json::from_str(&value).unwrap_or_default()
            };
            // Completion of a replaced navigation can race the next document.
            // Require the target origin and a parsed document before injecting.
            let mut status = probe(&check);
            println!("{name} initial [same origin, HTTP status, body, title, state]={status}");
            while (status[0] != true
                || status[4] == "loading"
                || status[2] != true
                || status[3] != true)
                && start.elapsed() < Duration::from_secs(20)
            {
                let wait = Instant::now();
                pump(|| wait.elapsed() >= Duration::from_millis(200));
                status = probe(&check);
            }
            let script = page_script(url, Preload::Turbo).unwrap();
            let status = probe(&format!("{script}; {check}"));
            println!(
                "{name} elapsed_ms={} after hints={status}",
                start.elapsed().as_millis()
            );
            if status[0] != true
                || status[1] != 200
                || status[2] != true
                || status[3] != true
                || status[4] == "loading"
            {
                failed.push(name);
            }
            view.evaluate_script(STOP).unwrap();
        }
        drop(view);
        drop(context);
        DestroyWindow(h);
        CoUninitialize();
        for _ in 0..30 {
            if std::fs::remove_dir_all(&dir).is_ok() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(failed.is_empty(), "Check responses: {failed:?}");
    }
}
