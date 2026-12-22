use super::*;

fn signal(frame: u64, active: bool) -> Update {
    Update {
        frame,
        target: None,
        info: Some(Info {
            active,
            video: true,
            visible: true,
            fit: true,
            ..Default::default()
        }),
    }
}

#[test]
fn sleep_guard_survives_muting_pausing_other_frames_and_manual_discard() {
    let mut tab = Tab::blank(7);
    tab.muted = true;
    tab.media.update(signal(0, false));
    assert!(!tab.media.protected());
    tab.media.update(signal(3, true));
    assert!(tab.media.video() && tab.media.protected());
    assert_eq!(tab.media.best().unwrap().frame, 3);
    assert_eq!(
        tab.sleep_reason(false, false, false, true, false),
        "Воспроизводит видео"
    );
    tab.media.update(signal(0, false));
    assert!(tab.media.playing());
    tab.media.floating = Some(3);
    tab.media.update(signal(3, false));
    assert!(tab.media.protected() && !tab.media.playing());
    tab.media.update(Update::clear(3));
    tab.media.floating = None;
    assert!(!tab.media.protected());
}

#[test]
fn auto_mini_requires_a_visible_healthy_player_and_is_opt_in() {
    assert!(!Prefs::default().auto_pip);
    let mut video = signal(0, true).info.unwrap();
    assert!(video.auto_eligible());
    video.visible = false;
    assert!(!video.auto_eligible());
    video.visible = true;
    video.wait = true;
    assert!(!video.auto_eligible());
    video.wait = false;
    video.fit = false;
    assert!(!video.auto_eligible());
    video.fit = true;
    video.code = 3;
    assert!(!video.auto_eligible());
    assert!(video.diagnostic().contains("декодирования"));
}
#[test]
fn only_bounded_scoped_messages_are_accepted() {
    assert!(parse("wrong:null", "test:").is_none());
    assert!(parse("test:null", "test:").unwrap().is_none());
    assert!(parse(&format!("test:{}", " ".repeat(900)), "test:").is_none());
    let data = r#"test:{"video":true,"active":true,"wait":false,"at":1,"duration":12,"volume":80,"muted":true,"width":1080,"height":720,"frames":12,"drops":2,"code":0,"fit":true,"visible":true}"#;
    assert_eq!(parse(data, "test:").unwrap().unwrap().volume, 80);
    assert!(parse(&data.replace(":80,", ":101,"), "test:").is_none());
    assert_eq!(time(330), "5:30");
    assert_eq!(time(4081), "1:08:01");

    let dl = parse_download(
        r#"test:DL:{"kind":"http","url":"https://example.com/song.mp3","filename":"track.mp3","video":false}"#,
        "test:",
    )
    .unwrap();
    assert_eq!(dl.kind, "http");
    assert_eq!(dl.url, "https://example.com/song.mp3");
    assert_eq!(safe_media_filename("Bad:Name/1?", true), "Bad Name 1.mp4");
    assert_eq!(safe_media_filename("podcast.ogg", false), "podcast.ogg");
    assert!(parse_download("wrong:DL:{}", "test:").is_none());

    let stream = parse_download(
        r#"test:DL:{"kind":"stream","url":"","filename":"Post.mp4","video":true,"page_url":"https://www.reddit.com/r/all/comments/abc/title/","fallback_url":"https://v.redd.it/xyz/HLSPlaylist.m3u8"}"#,
        "test:",
    )
    .unwrap();
    assert_eq!(stream.page_url, "https://www.reddit.com/r/all/comments/abc/title/");
    assert_eq!(stream.fallback_url, "https://v.redd.it/xyz/HLSPlaylist.m3u8");
}

#[test]
fn feed_root_promotes_stream_manifest() {
    assert!(is_feed_root_url("https://www.reddit.com/"));
    assert!(is_feed_root_url("https://x.com/home"));
    assert!(!is_feed_root_url("https://www.reddit.com/r/rust/comments/abc/clip/"));
    assert_eq!(
        select_stream_targets(
            Some("https://www.reddit.com/".into()),
            Some("https://v.redd.it/xyz/HLSPlaylist.m3u8".into()),
        ),
        (Some("https://v.redd.it/xyz/HLSPlaylist.m3u8".into()), None)
    );
    assert_eq!(
        select_stream_targets(Some("https://www.reddit.com/".into()), None),
        (None, None)
    );
    assert_eq!(
        select_stream_targets(
            Some("https://www.reddit.com/r/all/comments/1abc/clip/".into()),
            Some("https://v.redd.it/xyz/HLSPlaylist.m3u8".into()),
        ),
        (
            Some("https://www.reddit.com/r/all/comments/1abc/clip/".into()),
            Some("https://v.redd.it/xyz/HLSPlaylist.m3u8".into())
        )
    );
}

#[test]
fn volume_drag_clamps_at_slider_edges() {
    for (x, level) in [(-10, 0), (62, 0), (196, 50), (330, 100), (500, 100)] {
        assert_eq!(Browser::media_volume_at(x), Control::Volume(level));
    }
}

// AVELLO_TEST_VIDEO should point to a local clip longer than 10 seconds.
// Only this opt-in test enables Chromium's decoder diagnostics.
#[test]
#[ignore = "Requires Windows WebView2 and AVELLO_TEST_VIDEO"]
fn local_video_controls() {
    use runtime_test::pump;
    use windows::core::w;
    let clip = std::fs::canonicalize(std::env::var_os("AVELLO_TEST_VIDEO").unwrap()).unwrap();
    let clip = url::Url::from_file_path(clip).unwrap();
    let dir = std::env::temp_dir().join(format!("Avello-Video-{}", passwords::random_nonce()));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("player.html");
    std::fs::write(
        &file,
        format!(r#"<video autoplay muted loop width="480" src="{clip}"></video>"#),
    )
    .unwrap();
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
        let mut context = WebContext::new(Some(dir.join("profile")));
        let key = passwords::random_nonce();
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_additional_browser_args(WEB_ARGS)
            .with_initialization_script_for_main_only(script(&key), false)
            .build_as_child(&Host(h))
            .unwrap();
        attach(&view, h, 1, key);
        let core = view.webview();
        let receiver = core
            .GetDevToolsProtocolEventReceiver(w!("Media.playerPropertiesChanged"))
            .unwrap();
        let mut token = 0;
        receiver
            .add_DevToolsProtocolEventReceived(
                &webview2_com::DevToolsProtocolEventReceivedEventHandler::create(Box::new(
                    move |_, args| {
                        if let Some(a) = args {
                            let mut raw = PWSTR::null();
                            a.ParameterObjectAsJson(&mut raw)?;
                            let data = take_pwstr(raw);
                            if let Ok(json) = serde_json::from_str::<serde_json::Value>(&data) {
                                if let Some(properties) = json["properties"].as_array() {
                                    for p in properties {
                                        if p["name"].as_str().is_some_and(|n| n.contains("Decoder"))
                                        {
                                            println!("{} {}", p["name"], p["value"]);
                                        }
                                    }
                                }
                            }
                        }
                        Ok(())
                    },
                )),
                &mut token,
            )
            .unwrap();
        core.CallDevToolsProtocolMethod(
            w!("Media.enable"),
            w!("{}"),
            &webview2_com::CallDevToolsProtocolMethodCompletedHandler::create(Box::new(
                |status, _| {
                    if let Err(e) = status {
                        println!("Decoder diagnostics unavailable {e}");
                    }
                    Ok(())
                },
            )),
        )
        .unwrap();
        view.load_url(url::Url::from_file_path(file).unwrap().as_str())
            .unwrap();
        let mut tab = Tab::blank(1);
        tab.web = Some(view);
        let wait = |tab: &mut Tab, check: fn(&Info) -> bool| {
            pump(|| {
                while let Some(event) = QUEUE.with(|q| q.borrow_mut().pop_front()) {
                    if let Event::Media(1, u) = event {
                        tab.media.update(u);
                    }
                }
                tab.media.info().is_some_and(check)
            });
            println!("{:?}", tab.media.info().unwrap());
        };
        // Give WebView2 time to report decoder properties and prove that the
        // playback clock advances before testing the control channel.
        wait(&mut tab, |s| {
            s.active && s.width > 0 && !s.wait && s.at >= 2
        });
        assert!(tab.media.protected());
        assert!(tab.player_action(Control::Toggle));
        wait(&mut tab, |s| !s.active);
        assert!(!tab.media.protected());
        assert!(tab.player_action(Control::Volume(37)));
        wait(&mut tab, |s| !s.muted && s.volume == 37);
        assert!(tab.player_action(Control::Seek(-10)));
        wait(&mut tab, |s| s.at < 2);
        assert!(tab.player_action(Control::Seek(5)));
        wait(&mut tab, |s| s.at >= 5);
        receiver
            .remove_DevToolsProtocolEventReceived(token)
            .unwrap();
        drop(receiver);
        drop(core);
        drop(tab);
        drop(context);
        DestroyWindow(h);
        CoUninitialize();
    }
    let _ = std::fs::remove_dir_all(dir);
}
