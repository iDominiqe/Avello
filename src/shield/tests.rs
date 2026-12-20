use super::*;

const SCRIPT: COREWEBVIEW2_WEB_RESOURCE_CONTEXT = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
const PING: COREWEBVIEW2_WEB_RESOURCE_CONTEXT = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_PING;
const FETCH: COREWEBVIEW2_WEB_RESOURCE_CONTEXT = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH;

#[test]
fn temporary_pause_is_exact_reversible_and_not_in_profile() {
    let mut r = Rules::default();
    let site = "watch.example.org";
    let profile = serde_json::to_string(&r.cfg).unwrap();
    let mut pg = Page::from_host(site.into(), false);
    assert!(!r.toggle_pause(""));
    assert!(r.request(&mut pg, "doubleclick.net", "/", SCRIPT));
    assert!(r.toggle_pause(site));
    assert!(r.styles(site).is_none());
    assert!(!r.request(&mut pg, "doubleclick.net", "/", SCRIPT));
    assert!(r.popup(&pg, "popads.net", false).is_none());
    assert!(r.enabled("cdn.watch.example.org"));
    assert!(r.enabled("example.org"));
    assert_eq!(profile, serde_json::to_string(&r.cfg).unwrap());
    assert!(r.toggle_pause(site));
    assert!(r.request(&mut pg, "doubleclick.net", "/", SCRIPT));
    r.cfg.exceptions.insert(site.into());
    assert!(!r.toggle_pause(site));
}

#[test]
fn ad_redirect_does_not_replace_page_or_block_direct_address() {
    let mut r = Rules::default();
    let page = State::default();
    let site = "https://watch.example.org/film";
    let ad = "https://cdn.popcash.net/page?private=hidden";
    assert!(navigate(&page, site, &r));
    assert!(!navigate(&page, ad, &r));
    {
        let pg = page.borrow();
        assert_eq!(pg.host, "watch.example.org");
        assert_eq!(pg.log[0].reason, Reason::Redirect);
        assert_eq!(&*pg.log[0].host, "cdn.popcash.net");
    }
    assert!(navigate(&page, "https://other.example.com", &r));
    page.borrow_mut().direct_host = host(ad);
    assert!(navigate(&page, ad, &r));
    assert!(navigate(&page, "https://www.popcash.net/", &r));
    assert!(navigate(&page, site, &r));
    assert!(!navigate(&page, ad, &r));
    assert!(r.toggle_pause("watch.example.org"));
    assert!(navigate(&page, ad, &r));
}

#[test]
fn click_filter_targets_known_popunders_not_normal_links_or_video() {
    let mut r = Rules::default();
    let mut pg = Page::from_host("watch.example.org".into(), false);
    assert_eq!(
        r.popup(&pg, "ads.popcash.net", true),
        Some(Reason::AdWindow)
    );
    assert_eq!(r.popup(&pg, "accounts.google.com", true), None);
    assert_eq!(r.popup(&pg, "notpopcash.net", true), None);
    assert_eq!(r.popup(&pg, "popcash.net.example.org", true), None);
    assert_eq!(r.popup(&pg, "elsewhere.org", false), Some(Reason::Popup));
    assert_eq!(
        r.classify(&mut pg, "x.popads.net", "/play", SCRIPT),
        Some(Reason::ClickScript)
    );
    assert!(!r.request(
        &mut pg,
        "x.popads.net",
        "/play",
        COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA
    ));
    assert_eq!(
        r.classify(&mut pg, "bat.bing.com", "/x", FETCH),
        Some(Reason::ExtraTracker)
    );
    r.cfg.mode = Mode::Basic;
    r.generation += 1;
    assert!(!r.request(&mut pg, "bat.bing.com", "/x", FETCH));
}

#[test]
fn challenge_assets_in_all_modes_with_conflicting_filters() {
    for mode in [Mode::Basic, Mode::Balanced, Mode::Strict] {
        let mut r = Rules::default();
        r.cfg.mode = mode;
        let mut pg = Page::from_host("login.example.org".into(), false);
        for (target, path, context) in [
            ("challenges.cloudflare.com", "/turnstile/v0/api.js", SCRIPT),
            (
                "challenges.cloudflare.com",
                "/cdn-cgi/challenge-platform/",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
            ),
            ("js.hcaptcha.com", "/1/api.js", SCRIPT),
            (
                "newassets.hcaptcha.com",
                "/captcha/v1/asset",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
            ),
            ("api.hcaptcha.com", "/checksiteconfig", FETCH),
            (
                "recaptcha.google.com",
                "/recaptcha/api2/anchor",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
            ),
            ("www.google.com", "/recaptcha/enterprise.js", SCRIPT),
            ("www.gstatic.com", "/recaptcha/releases/v1.js", SCRIPT),
        ] {
            let fake = format!("{target}.example.net");
            r.lists.ads.extend([target.to_owned(), fake.clone()]);
            r.generation += 1;
            assert!(!r.request(&mut pg, target, path, context));
            assert!(r.request(&mut pg, &fake, path, context));
        }
        assert!(r.request(&mut pg, "www.google.com", "/recaptcha-fake/api.js", SCRIPT));
        assert!(r.request(&mut pg, "recaptcha.google.com", "/track", FETCH));
        assert!(r.request(&mut pg, "doubleclick.net", "/recaptcha/api.js", SCRIPT));
    }
}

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
    let r = Rules::default();
    navigate(&state, "https://example.org/", &r);
    {
        let mut pg = state.borrow_mut();
        for i in 0..120 {
            pg.record(format!("{i}.net").into(), Reason::Ad, "Скрипт");
        }
        pg.record("0.net".into(), Reason::Tracker, "Fetch");
        pg.record("x.org".into(), Reason::Popup, "Окно");
        assert_eq!(pg.log.len(), LOG_LIMIT);
        assert_eq!(&*pg.log.front().unwrap().host, "58.net");
        assert_eq!(pg.log.back().unwrap().reason, Reason::Popup);
        assert_eq!(
            (pg.ads, pg.trackers, pg.popups, pg.count()),
            (120, 1, 1, 122)
        );
        assert_eq!(pg.domains.len(), 100);
        assert_eq!(pg.domains["0.net"], 2);
    }
    navigate(&state, "https://example.org/next", &r);
    assert_eq!(state.borrow().count(), 0);
    assert!(state.borrow().domains.is_empty());
    assert!(state.borrow().log.is_empty());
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
