use super::*;
use std::io::{BufRead, BufReader, Write};
use std::net::{TcpListener, TcpStream};
use std::thread;
use web::{Download, DownloadKind};

struct Sandbox(PathBuf);
impl Sandbox {
    fn new(label: &str) -> Self {
        let root = std::env::temp_dir().join(format!(
            "avello-transfers-{}-{label}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }
}
impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn wait(mut ok: impl FnMut() -> bool) {
    let start = Instant::now();
    while !ok() {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "download wait timed out"
        );
        thread::sleep(Duration::from_millis(15));
    }
}
fn reply(mut stream: TcpStream, bytes: &[u8]) -> (usize, usize) {
    let mut lines = BufReader::new(&stream)
        .lines()
        .map_while(Result::ok)
        .take_while(|s| !s.is_empty());
    let mut span = None;
    let mut conditional = false;
    for line in &mut lines {
        let Some((header, value)) = line.split_once(':') else {
            continue;
        };
        if header.eq_ignore_ascii_case("Range") {
            let (l, r) = value
                .trim()
                .strip_prefix("bytes=")
                .unwrap()
                .split_once('-')
                .unwrap();
            span = Some((l.parse::<usize>().unwrap(), r.parse::<usize>().unwrap()));
        }
        if header.eq_ignore_ascii_case("If-Range") {
            conditional = value.trim() == "\"release\"";
        }
    }
    let (l, r) = span.unwrap();
    assert!(conditional || (l == 0 && r == 0));
    let header=format!("HTTP/1.1 206 Partial Content\r\nETag: \"release\"\r\nContent-Length: {}\r\nContent-Range: bytes {l}-{r}/{}\r\nConnection: close\r\n\r\n",r-l+1,bytes.len());
    stream.write_all(header.as_bytes()).unwrap();
    let _ = stream.write_all(&bytes[l..=r]);
    (l, r)
}

#[test]
fn restart_preserves_only_durable_segments_and_downloads_the_remaining_bytes() {
    let tmp = Sandbox::new("server");
    let dest = tmp.0.join("resume.bin");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/bundle?test=1", listener.local_addr().unwrap());
    let payload = Arc::new(
        (0..MIN_MULTI_SIZE)
            .map(|n| ((n * 7 + 31) % 251) as u8)
            .collect::<Vec<_>>(),
    );
    let expected = payload.clone();
    let requests = Arc::new(Mutex::new(Vec::new()));
    let log = requests.clone();
    let server = thread::spawn(move || {
        let mut handlers = Vec::new();
        for stream in listener.incoming().take(5) {
            let data = payload.clone();
            let seen = log.clone();
            handlers.push(thread::spawn(move || {
                let r = reply(stream.unwrap(), &data);
                seen.lock().unwrap().push(r);
            }));
        }
        for h in handlers {
            h.join().unwrap();
        }
    });
    let info = probe_download(&url, "").unwrap();
    let limit = Limiter::new(512);
    let job = Job::prepare(info, dest.clone(), 2, limit.clone()).unwrap();
    let start = Instant::now();
    job.resume().unwrap();
    wait(|| job.snapshot().got >= 256 * 1024);
    job.pause();
    wait(|| job.active_workers.load(Ordering::SeqCst) == 0);
    let got = job.snapshot().got;
    assert!(got < MIN_MULTI_SIZE / 2);
    assert!(got as f64 <= 512. * 1024. * (start.elapsed().as_secs_f64() + 0.17));
    wait(|| requests.lock().unwrap().len() == 3);
    let mut writer = history::Writer::default();
    writer.stage(&[Download::multi(job.clone())]);
    assert!(writer.flush(&tmp.0, true));
    drop(job);
    let blob = fs::read(tmp.0.join("downloads.dat")).unwrap();
    assert!(!blob.windows(url.len()).any(|w| w == url.as_bytes()));
    let restored = history::load(&tmp.0, &limit);
    assert_eq!(restored.len(), 1);
    let d = &restored[0];
    assert!(d.resumable && !d.running && d.got == got);
    let DownloadKind::Multi(job) = &d.kind else {
        panic!("missing checkpoint")
    };
    limit.set(0);
    // Never overwrite a file created by another program while Avello was closed.
    fs::write(&dest, b"keep").unwrap();
    job.resume().unwrap();
    wait(|| !job.snapshot().running);
    let snap = job.snapshot();
    assert!(snap.completed, "{}", snap.status);
    server.join().unwrap();
    let remaining: usize = requests.lock().unwrap()[3..]
        .iter()
        .map(|(a, b)| b - a + 1)
        .sum();
    assert_eq!(remaining as u64, MIN_MULTI_SIZE - got);
    assert_eq!(fs::read(dest).unwrap(), b"keep");
    assert!(fs::read(snap.path).unwrap() == *expected);
}

fn probe() -> ProbeInfo {
    ProbeInfo {
        final_url: "https://example.org/bundle".into(),
        validator: Some("\"release\"".into()),
        total: MIN_MULTI_SIZE,
        cookies: String::new(),
    }
}

#[test]
fn missing_files_bad_state_and_session_secrets_do_not_resume() {
    let tmp = Sandbox::new("privacy");
    let limit = Limiter::new(0);
    let mut entries = vec![];
    for (i, info) in [
        probe(),
        ProbeInfo {
            cookies: "session=secret".into(),
            ..probe()
        },
        ProbeInfo {
            validator: None,
            ..probe()
        },
        ProbeInfo {
            validator: Some("W/\"weak\"".into()),
            ..probe()
        },
        ProbeInfo {
            final_url: "https://user:private@example.org/file".into(),
            ..probe()
        },
    ]
    .into_iter()
    .enumerate()
    {
        let job = Job::prepare(info, tmp.0.join(format!("{i}.zip")), 4, limit.clone()).unwrap();
        assert_eq!(job.can_restore(), i == 0);
        entries.push(Download::multi(job));
    }
    let mut writer = history::Writer::default();
    writer.stage(&entries);
    assert!(writer.flush(&tmp.0, true));
    let DownloadKind::Multi(job) = &entries[0].kind else {
        unreachable!()
    };
    fs::remove_file(&job.part_path).unwrap();
    let list = history::load(&tmp.0, &limit);
    assert_eq!(list.len(), 5);
    assert!(list
        .iter()
        .all(|e| !e.resumable && !e.running && !e.completed));
    fs::write(tmp.0.join("downloads.dat"), b"broken").unwrap();
    assert!(history::load(&tmp.0, &limit).is_empty());
}

#[test]
fn latest_history_wins_and_clearing_leaves_files_alone() {
    let tmp = Sandbox::new("writer");
    let path = tmp.0.join("test.zip");
    fs::write(&path, b"content").unwrap();
    let mut writer = history::Writer::default();
    let limit = Limiter::new(0);
    let mut list = vec![Download::past(path.clone(), "done".into(), true)];
    writer.stage(&list);
    assert!(writer.flush(&tmp.0, false));
    list.push(Download::past(tmp.0.join("img.jpg"), "done".into(), true));
    writer.stage(&list);
    assert!(writer.flush(&tmp.0, true));
    let restored = history::load(&tmp.0, &limit);
    assert_eq!(restored.len(), 2);
    assert!(restored[0].completed && restored[0].path == path);
    writer.stage(&[]);
    assert!(writer.flush(&tmp.0, true));
    assert!(history::load(&tmp.0, &limit).is_empty());
    assert_eq!(fs::read(path).unwrap(), b"content");
}

#[test]
#[ignore = "Requires Windows WebView2 Runtime"]
fn webview_queue_pause_resume() {
    use runtime_test::pump;
    let tmp = Sandbox::new("webview");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!(
        "http://{}/avello-download-qa.txt",
        listener.local_addr().unwrap()
    );
    let len = 1024 * 1024;
    let server = thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        let mut header = String::new();
        let mut reader = BufReader::new(&socket);
        while reader.read_line(&mut header).unwrap() > 0 && !header.ends_with("\r\n\r\n") {}
        write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\"avello-download-qa.txt\"\r\nContent-Length: {len}\r\nConnection: close\r\n\r\n").unwrap();
        for _ in 0..len / 16384 {
            if socket.write_all(&[b'x'; 16384]).is_err() {
                break;
            }
            thread::sleep(Duration::from_millis(20));
        }
    });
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
        let mut context = WebContext::new(Some(tmp.0.join("webview")));
        let dest = tmp.0.join("example.txt");
        let path = dest.clone();
        let view = WebViewBuilder::new_with_web_context(&mut context)
            .with_visible(false)
            .with_download_started_handler(move |_, out| {
                *out = path.clone();
                true
            })
            .build_as_child(&Host(h))
            .unwrap();
        web::attach(&view, h, 1, Arc::new(AtomicUsize::new(1)));
        view.load_url(&url).unwrap();
        let mut entry = None;
        pump(|| {
            QUEUE.with(|q| {
                if let Some(Event::Download(op)) = q.borrow_mut().pop_front() {
                    entry = Some(Download::new(op));
                }
                entry.is_some()
            })
        });
        let mut d = entry.unwrap();
        assert!(d.running, "{}", d.status);
        assert!(manager::hold(&mut d, false));
        let (mut mgr, history) = Manager::new(&Prefs::default(), true);
        assert!(history.is_empty());
        mgr.enqueue(&mut d);
        pump(|| {
            d.refresh();
            !d.running
        });
        assert!(d.resumable && d.queued.is_some(), "{}", d.status);
        let mut entries = [d];
        assert!(mgr.dispatch(&mut entries, 1).is_none());
        pump(|| {
            entries[0].refresh();
            entries[0].completed
        });
        assert!(entries[0].queued.is_none());
        assert_eq!(entries[0].path, dest);
        assert!(fs::read(dest).unwrap() == vec![b'x'; len]);
        drop(entries);
        drop(view);
        drop(context);
        DestroyWindow(h);
        CoUninitialize();
    }
    server.join().unwrap();
}

#[test]
fn search_and_status_filters_preserve_file_identity_and_queue_order() {
    let (mut mgr, _) = Manager::new(&Prefs::default(), true);
    let mut entries: Vec<_> = ["File.zip", "КНИГА.pdf", "book.PDF", "clip.mp4"]
        .into_iter()
        .map(|name| Download::past(name.into(), "done".into(), true))
        .collect();
    mgr.query = " книга ".into();
    mgr.filter = 5;
    mgr.state = 4;
    assert_eq!(mgr.rows(&entries), vec![1]);
    mgr.query.clear();
    assert_eq!(mgr.rows(&entries), vec![1, 2]);
    mgr.state = 2;
    entries[1].queued = Some(33);
    entries[2].queued = Some(21);
    assert_eq!(mgr.rows(&entries), vec![2, 1]);
}

#[test]
fn eta_categories_limits_and_queue_order() {
    assert_eq!(eta(100, 0, 0), None);
    assert_eq!(eta(0, 10, 1), None);
    assert_eq!(eta(123, 2, 2).unwrap(), "1 мин 1 с");
    assert_eq!(eta(3660, 0, 1).unwrap(), "1 ч 1 мин");
    assert_eq!(category("clip.mp4.ZIP"), 1);
    assert_eq!(category("video.webm"), 2);
    assert_eq!(category("note"), 7);
    let mut prefs = Prefs {
        parallel_downloads: 0,
        download_kib: usize::MAX,
        ..Default::default()
    };
    prefs.migrate_mode();
    assert_eq!((prefs.parallel_downloads, prefs.download_kib), (3, 0));
    let mut entries: Vec<_> = [Some(3), Some(1), Some(2), None]
        .into_iter()
        .map(|queued| {
            let mut d = Download::past(PathBuf::new(), String::new(), false);
            d.queued = queued;
            d.resumable = true;
            d
        })
        .collect();
    assert_eq!(manager::next(&entries), Some(1));
    entries[1].running = true;
    assert_eq!(manager::next(&entries), Some(2));
    entries[2].queued = None;
    assert_eq!(manager::next(&entries), Some(0));
}
