use super::*;

const HOST: &str = "raw.githubusercontent.com";
const URL_PATH: &str = "/iDominiqe/Avello/main/filters/shield-v1.json";
const CACHE: &str = "shield-extra-v1.json";
const LIMIT: usize = 256 * 1024;
const DAY: Duration = Duration::from_secs(86400);
const RETRY: Duration = Duration::from_secs(3600);

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
struct Fix {
    target: String,
    path: String,
    kind: Kind,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Script,
    Frame,
    Fetch,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
pub(super) struct Filters {
    format: u8,
    pub revision: u32,
    pub ads: HashSet<String>,
    pub trackers: HashSet<String>,
    popunders: HashSet<String>,
    fixes: HashMap<String, Vec<Fix>>,
}

fn domain(value: &str) -> bool {
    value.len() <= 253
        && value.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
        })
        && psl::domain_str(value).is_some()
        && value
            .rsplit('.')
            .next()
            .is_some_and(|t| t.bytes().any(|c| c.is_ascii_lowercase()))
}

impl Default for Filters {
    fn default() -> Self {
        Self::parse(include_bytes!("../../filters/shield-v1.json")).expect("bundled Shield filters")
    }
}

impl Filters {
    pub(super) fn parse(data: &[u8]) -> Option<Self> {
        if data.len() > LIMIT {
            return None;
        }
        let f: Self = serde_json::from_slice(data).ok()?;
        let count = f.ads.len() + f.trackers.len() + f.popunders.len();
        if f.format != 1
            || f.revision == 0
            || count > 4096
            || f.fixes.len() > 128
            || !f.ads.is_disjoint(&f.trackers)
            || !f
                .ads
                .iter()
                .chain(&f.trackers)
                .chain(&f.popunders)
                .all(|s| domain(s))
        {
            return None;
        }
        for (site, fixes) in &f.fixes {
            if !domain(site)
                || fixes.len() > 16
                || fixes.iter().any(|fix| {
                    !domain(&fix.target)
                        || !fix.path.starts_with('/')
                        || fix.path.len() > 512
                        || !fix
                            .path
                            .bytes()
                            .all(|b| b.is_ascii_graphic() && !b"?#*\\".contains(&b))
                })
            {
                return None;
            }
        }
        Some(f)
    }

    pub fn popunder(&self, target: &str) -> bool {
        let mut suffix = target;
        while let Some((_, rest)) = suffix.split_once('.') {
            if self.popunders.contains(suffix) {
                return true;
            }
            suffix = rest;
        }
        false
    }

    // Only correct simplified EasyList/EasyPrivacy matches on a specific request.
    pub fn fixes(
        &self,
        site: &str,
        target: &str,
        path: &str,
        ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
    ) -> bool {
        self.fixes.get(site).is_some_and(|rules| {
            rules.iter().any(|fix| {
                fix.target == target
                    && fix.path == path
                    && match fix.kind {
                        Kind::Script => ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
                        Kind::Frame => ctx == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
                        Kind::Fetch => matches!(
                            ctx,
                            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
                                | COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST
                        ),
                    }
            })
        })
    }

    fn accepts(&self, candidate: &Self) -> bool {
        candidate.revision > self.revision || candidate == self
    }
}

fn fetch() -> Option<Filters> {
    let data = updater::winhttp_get(HOST, URL_PATH, None, false, LIMIT).ok()?;
    Filters::parse(&data)
}

enum Message {
    Apply(Arc<Filters>),
    Done(&'static str, Duration),
}

fn refresh(mut active: Arc<Filters>, initial: bool, tx: mpsc::Sender<Message>) {
    use Message::*;
    if initial {
        let file = path().join(CACHE);
        if let Ok(meta) = file.metadata() {
            if let Some(cached) = (meta.len() <= LIMIT as u64)
                .then(|| std::fs::read(file).ok())
                .flatten()
                .and_then(|b| Filters::parse(&b))
                .filter(|f| active.accepts(f))
            {
                active = Arc::new(cached);
                if tx.send(Apply(active.clone())).is_err() {
                    return;
                }
                if let Some(age) = meta
                    .modified()
                    .ok()
                    .and_then(|t| t.elapsed().ok())
                    .filter(|d| *d < DAY)
                {
                    let _ = tx.send(Done("Из кеша", DAY - age));
                    return;
                }
            }
        }
    }
    let Some(next) = fetch().filter(|f| active.accepts(f)) else {
        let _ = tx.send(Done("Проверка не удалась", RETRY));
        return;
    };
    let saved = write_json(CACHE, &next).is_ok();
    if next != *active {
        let _ = tx.send(Apply(Arc::new(next)));
    }
    let _ = tx.send(if saved {
        Done("Актуальны", DAY)
    } else {
        Done("Кеш не сохранён", RETRY)
    });
}

pub(super) struct Updates {
    rx: Option<mpsc::Receiver<Message>>,
    next: Instant,
    pub status: &'static str,
}

impl Updates {
    pub fn new(rules: &Shared) -> Self {
        let mut updates = Self {
            rx: None,
            next: Instant::now(),
            status: "",
        };
        updates.start(rules, true);
        updates
    }
    pub fn start(&mut self, rules: &Shared, initial: bool) {
        if self.rx.is_some() {
            return;
        }
        let active = rules.borrow().extra.clone();
        let (tx, rx) = mpsc::channel();
        self.status = "Проверка…";
        self.rx = Some(rx);
        std::thread::spawn(move || refresh(active, initial, tx));
    }
    pub fn poll(&mut self, rules: &Shared) {
        if self.rx.is_none() && Instant::now() >= self.next {
            self.start(rules, false);
        }
        while let Some(rx) = &self.rx {
            match rx.try_recv() {
                Ok(Message::Apply(filters)) => {
                    let mut r = rules.borrow_mut();
                    r.extra = filters;
                    r.generation += 1;
                }
                Ok(Message::Done(status, delay)) => {
                    self.status = status;
                    self.next = Instant::now() + delay;
                    self.rx = None;
                }
                Err(mpsc::TryRecvError::Empty) => break,
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.status = "Ошибка проверки";
                    self.next = Instant::now() + RETRY;
                    self.rx = None;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accept_only_valid_monotonic_data() {
        let bundled = Filters::default();
        let raw = serde_json::to_string(&bundled).unwrap();
        assert!(bundled.accepts(&Filters::parse(raw.as_bytes()).unwrap()));
        for bad in [
            ".com",
            "com",
            "co.uk",
            "example.org.",
            "foo..org",
            "-bad.net",
            "*.org",
            "1.2.3.4",
            "site.org/path",
            "https://site.org",
        ] {
            assert!(!domain(bad), "{bad}");
        }
        for malformed in [
            raw.replace("goatsbat.com", "a..com"),
            raw.replace("\"format\":1", "\"format\":2"),
            raw.replace("\"fixes\":{}", "\"js\":\"alert(1)\""),
            raw.replace("\"fixes\":{}", "\"fixes\":{\"site.org\":[{\"target\":\"cdn.com\",\"path\":\"/*\",\"kind\":\"script\"}]}"),
            format!("{raw}{}", " ".repeat(LIMIT)),
        ] {
            assert!(Filters::parse(malformed.as_bytes()).is_none());
        }
        let mut new = Filters::default();
        new.ads.insert("ads.example.org".into());
        assert!(!bundled.accepts(&new));
        new.revision += 1;
        assert!(bundled.accepts(&new));
        assert!(!new.accepts(&bundled));
    }

    #[test]
    fn update_invalidates_hot_decisions_and_error_keeps_rules() {
        let rules = Shared::default();
        let mut pg = Page::from_host("test.org".into(), false);
        let request = |p: &mut Page| {
            rules.borrow().classify(
                p,
                "ads.example.net",
                "/",
                COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
            )
        };
        assert_eq!(request(&mut pg), None);
        let mut next = Filters::default();
        next.revision += 1;
        next.ads.insert("ads.example.net".into());
        let (tx, rx) = mpsc::channel();
        let mut updates = Updates {
            rx: Some(rx),
            next: Instant::now(),
            status: "",
        };
        tx.send(Message::Apply(Arc::new(next))).unwrap();
        updates.poll(&rules);
        assert_eq!(request(&mut pg), Some(Reason::ExtraAd));
        tx.send(Message::Done("Ошибка", RETRY)).unwrap();
        updates.poll(&rules);
        assert_eq!(request(&mut pg), Some(Reason::ExtraAd));
        assert!(updates.rx.is_none() && updates.next > Instant::now());
    }

    #[test]
    fn fix_is_exact_and_does_not_leak_into_decision_cache() {
        let mut r = Rules::default();
        let mut pg = Page::from_host("movie.example.org".into(), false);
        let target = "cdn.example.net";
        let mut other = Page::from_host("other.example.org".into(), false);
        r.lists.ads.insert(target.into());
        let mut data = serde_json::to_value(&r.extra.as_ref()).unwrap();
        data["fixes"] = serde_json::json!({
            "movie.example.org": [
                {"target":target,"path":"/video.js","kind":"script"},
                {"target":"doubleclick.net","path":"/video.js","kind":"script"}
            ]
        });
        r.extra = Arc::new(Filters::parse(&serde_json::to_vec(&data).unwrap()).unwrap());
        let script = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT;
        assert!(!r.request(&mut pg, target, "/video.js", script));
        assert!(r.request(&mut pg, target, "/video.js/", script));
        assert!(r.request(
            &mut pg,
            target,
            "/video.js",
            COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FETCH
        ));
        assert!(r.request(&mut pg, "sub.cdn.example.net", "/video.js", script));
        assert!(r.request(&mut other, target, "/video.js", script));
        assert!(r.request(&mut pg, "doubleclick.net", "/video.js", script));
        assert!(!r.request(&mut pg, target, "/video.js", script));
    }

    #[test]
    #[ignore = "Reads the public Avello rules from GitHub"]
    fn public_feed() {
        let remote = fetch().expect("valid public feed");
        assert!(Filters::default().accepts(&remote));
        println!("Public Shield rules v{}", remote.revision);
    }
}
