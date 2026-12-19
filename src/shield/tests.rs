use super::*;

const SCRIPT: COREWEBVIEW2_WEB_RESOURCE_CONTEXT = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
const PING: COREWEBVIEW2_WEB_RESOURCE_CONTEXT = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING;
const FETCH: COREWEBVIEW2_WEB_RESOURCE_CONTEXT = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH;

#[test]
fn compatibility_keeps_ads_blocked_and_does_not_change_sibling_tabs() {
    let mut rules = Rules::default();
    rules.cfg.mode = Mode::Strict;
    let mut movie = Page::from_host("film.example.com".into(), false);
    let mut other = Page::from_host("docs.example.com".into(), false);
    let sdk = "imasdk.googleapis.com";
    let bootstrap = "/js/sdkloader/ima3.js";
    for pg in [&mut movie, &mut other] {
        assert_eq!(
            rules.classify(pg, "cdn.example.net", "/event", PING),
            Some(Reason::Tracker)
        );
        assert_eq!(
            rules.classify(pg, "cdn.example.net", "/app.js", SCRIPT),
            None
        );
        assert!(rules.request(pg, sdk, bootstrap, SCRIPT));
        assert!(rules.request(pg, "www.google-analytics.com", "/", SCRIPT));
    }
    rules.cfg.compatibility.insert(movie.host.clone());
    rules.generation += 1;
    assert!(rules.styles(&movie.host).is_none());
    assert_eq!(rules.styles(&other.host), Some(BANNERS));
    assert!(rules.request(&mut movie, sdk, "/ad", SCRIPT));
    assert!(!rules.request(&mut movie, sdk, bootstrap, SCRIPT));
    assert!(rules.request(&mut movie, sdk, bootstrap, FETCH));
    assert!(rules.request(&mut other, sdk, bootstrap, SCRIPT));
    assert!(!rules.request(&mut movie, "cdn.example.net", "/event", PING));
    assert!(!rules.request(&mut movie, "www.google-analytics.com", "/", SCRIPT));
    assert!(rules.request(&mut other, "www.google-analytics.com", "/", SCRIPT));
    assert_eq!(
        rules.classify(&mut movie, "ads.doubleclick.net", "/ad", PING),
        Some(Reason::Ad)
    );
    assert!(rules.request(&mut movie, "cdn.goatsbat.com", "/popup.js", SCRIPT));
    assert!(!rules.request(&mut movie, "notgoatsbat.com", "/page.js", SCRIPT));
    rules.cfg.compatibility.clear();
    rules.generation += 1;
    assert!(rules.request(&mut movie, sdk, bootstrap, SCRIPT));
    assert!(rules.request(&mut movie, "cdn.example.net", "/event", PING));
}

#[test]
fn embeds_and_captcha_do_not_exempt_whole_hosts_or_cache_paths() {
    let mut rules = Rules::default();
    rules.cfg.mode = Mode::Strict;
    let mut pg = Page::from_host("movie.example".into(), false);
    let frame = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT;
    let media = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA;
    for (host, path, kind) in [
        ("r2.googlevideo.com", "/videoplayback", media),
        ("rr1.googlevideo.com", "/videoplayback", FETCH),
        ("www.youtube-nocookie.com", "/embed/abc", frame),
        ("www.youtube.com", "/s/player/abc/base.js", SCRIPT),
        ("www.youtube.com", "/youtubei/v1/player", FETCH),
        ("www.youtube.com", "/api/timedtext", FETCH),
        ("www.google.com", "/recaptcha/api.js", SCRIPT),
        ("www.gstatic.com", "/recaptcha/releases/code.js", SCRIPT),
        ("www.recaptcha.net", "/recaptcha/anchor", frame),
    ] {
        rules.lists.ads.insert(host.into());
        rules.generation += 1;
        assert!(rules.request(&mut pg, host, "/other", kind));
        assert!(!rules.request(&mut pg, host, path, kind));
        assert!(rules.request(&mut pg, host, path, PING));
        assert!(rules.request(&mut pg, host, "/other", kind));
        let spoof = format!("{host}.example.net");
        rules.lists.ads.insert(spoof.clone());
        assert!(rules.request(&mut pg, &spoof, path, kind));
    }
    assert!(!rules.request(
        &mut pg,
        "challenges.cloudflare.com",
        "/turnstile/v0/api.js",
        SCRIPT
    ));
    assert!(rules.styles("challenges.cloudflare.com").is_none());
}

#[test]
fn explicit_ad_subdomains_and_youtube_path_boundaries() {
    let mut rules = Rules::default();
    for (site, ad) in [
        ("mail.google.com", "adservice.google.com"),
        ("mail.yahoo.com", "ads.yahoo.com"),
        ("www.yandex.ru", "an.yandex.ru"),
    ] {
        let mut pg = Page::from_host(site.into(), false);
        assert!(rules.request(&mut pg, ad, "/", SCRIPT));
        assert!(!rules.request(&mut pg, site, "/", SCRIPT));
    }
    let mut pg = Page::from_host("m.youtube.com".into(), false);
    assert_eq!(rules.styles(&pg.host), Some(WITH_YOUTUBE));
    for path in [
        "/ptracking-data",
        "/pcs/activeviewer",
        "/youtubei/v1/player",
    ] {
        assert!(!rules.request(&mut pg, "www.youtube.com", path, FETCH));
    }
    assert!(rules.request(&mut pg, "www.youtube.com", "/ptracking", FETCH));
    rules.cfg.youtube_off = true;
    assert_eq!(rules.styles(&pg.host), Some(BANNERS));
    assert!(!rules.request(&mut pg, "www.youtube.com", "/ptracking", FETCH));
}

#[test]
fn reason_totals_survive_domain_limit_and_reset_on_navigation() {
    let state = State::default();
    navigate(&state, "https://example.org/");
    {
        let mut pg = state.borrow_mut();
        for i in 0..120 {
            pg.record(format!("{i}.net"), Reason::Ad);
        }
        pg.record("0.net".into(), Reason::Tracker);
        pg.record("x.org".into(), Reason::Popup);
        assert_eq!(
            (pg.ads, pg.trackers, pg.popups, pg.count()),
            (120, 1, 1, 122)
        );
        assert_eq!(pg.domains.len(), 100);
        assert_eq!(pg.domains["0.net"], 2);
    }
    navigate(&state, "https://example.org/next");
    assert_eq!(state.borrow().count(), 0);
    assert!(state.borrow().domains.is_empty());
}

#[test]
fn request_path_ignores_long_queries_and_handles_unicode() {
    use windows_sys::Win32::System::Com::CoTaskMemAlloc;
    for (s, expected) in [
        (
            format!(
                "https://r.googlevideo.com/videoplayback?{}",
                "x".repeat(4000)
            ),
            "https://r.googlevideo.com/videoplayback",
        ),
        (
            "https://example.org/кино#часть".into(),
            "https://example.org/кино",
        ),
        (
            "https://example.org/%3Fpage".into(),
            "https://example.org/%3Fpage",
        ),
    ] {
        let buf = wide(&s);
        unsafe {
            let mem = CoTaskMemAlloc(buf.len() * 2).cast::<u16>();
            assert!(!mem.is_null());
            std::ptr::copy_nonoverlapping(buf.as_ptr(), mem, buf.len());
            with_request_path(PWSTR(mem), |path| assert_eq!(path, expected));
        }
    }
}
