use super::*;
use serde::{Deserialize, Serialize};
use web::{Download, DownloadKind};

const FILE: &str = "downloads.dat";
const DOMAIN: &[u8] = b"AvelloNative-Downloads-v1";
const MAX_BYTES: usize = 8 * 1024 * 1024;
pub(super) const HISTORY: usize = 200;

#[derive(Serialize, Deserialize)]
pub(super) struct Record {
    path: PathBuf,
    status: String,
    completed: bool,
    resume: Option<Checkpoint>,
}

pub struct Loaded(Vec<Record>);

impl Loaded {
    pub(super) fn into_downloads(self, limiter: &Arc<Limiter>) -> Vec<Download> {
        self.0
            .into_iter()
            .map(|r| r.into_download(limiter.clone()))
            .collect()
    }
}

#[derive(Serialize, Deserialize)]
struct Checkpoint {
    url: String,
    validator: String,
    part: PathBuf,
    created: u64,
    total: u64,
    chunks: Vec<ChunkState>,
}

fn safe_url(url: &str) -> bool {
    url.len() <= 16384
        && url::Url::parse(url).is_ok_and(|u| {
            matches!(u.scheme(), "http" | "https")
                && u.has_host()
                && u.username().is_empty()
                && u.password().is_none()
        })
}

fn stable(value: &str) -> bool {
    !value.trim().is_empty()
        && value.len() <= 1024
        && !value.starts_with("W/")
        && !value.chars().any(char::is_control)
}

impl Job {
    pub(super) fn can_restore(&self) -> bool {
        !self.single_stream
            && self.validator.as_deref().is_some_and(stable)
            && safe_url(&self.url)
            && self.cookies.is_empty()
    }

    fn checkpoint(&self) -> Option<Checkpoint> {
        let validator = self.validator.as_deref()?;
        if !self.can_restore() {
            return None;
        }
        let chunks = self.chunks.lock().ok()?.clone();
        Some(Checkpoint {
            url: self.url.clone(),
            validator: validator.into(),
            part: self.part_path.clone(),
            created: self.created,
            total: self.total.load(Ordering::Relaxed),
            chunks,
        })
    }
}

impl Checkpoint {
    fn restore(self, dest: &Path, limiter: Arc<Limiter>) -> Option<Arc<Job>> {
        let threads = self.chunks.len();
        if !safe_url(&self.url)
            || !stable(&self.validator)
            || !(2..=8).contains(&threads)
            || self.total < MIN_MULTI_SIZE
            || self.total > i64::MAX as u64
            || self.part.parent() != dest.parent()
            || !dest.is_absolute()
        {
            return None;
        }
        let part_name = self.part.file_name()?.to_str()?;
        let prefix = format!("{}.", dest.file_name()?.to_str()?);
        let suffix = part_name.strip_prefix(&prefix)?.strip_suffix(".avpart")?;
        let (pid, seq) = suffix.split_once('.')?;
        pid.parse::<u32>().ok()?;
        seq.parse::<u64>().ok()?;
        let mut start = 0;
        let mut got = 0;
        for c in &self.chunks {
            if c.end < start || c.end >= self.total || !(start..=c.end + 1).contains(&c.cursor) {
                return None;
            }
            got += c.cursor - start;
            start = c.end + 1;
        }
        if start != self.total {
            return None;
        }
        let job = Arc::new(Job {
            url: self.url,
            cookies: String::new(),
            referer: String::new(),
            single_stream: false,
            validator: Some(self.validator),
            part_path: self.part,
            total: AtomicU64::new(self.total),
            created: self.created,
            limiter,
            dest: dest.into(),
            threads,
            chunks: Mutex::new(self.chunks),
            downloaded: AtomicU64::new(got),
            state: AtomicU8::new(STATE_PAUSED),
            active_workers: AtomicUsize::new(0),
            final_name: Mutex::new(dest.file_name()?.to_string_lossy().into_owned()),
            final_path: Mutex::new(dest.into()),
            err: Mutex::new(None),
        });
        job.valid_part().then_some(job)
    }
}

impl Record {
    fn from_download(d: &Download) -> Option<Self> {
        if !d.path.is_absolute() || d.path.file_name().is_none() {
            return None;
        }
        let resume = match &d.kind {
            DownloadKind::Multi(job) => job.checkpoint(),
            _ => None,
        };
        let status = if d.running || d.resumable {
            "Прервано · начните заново на сайте".into()
        } else {
            d.status.clone()
        };
        Some(Self {
            path: d.path.clone(),
            status,
            completed: d.completed,
            resume,
        })
    }
    fn into_download(self, limiter: Arc<Limiter>) -> Download {
        if let Some(job) = self.resume.and_then(|p| p.restore(&self.path, limiter)) {
            return Download::multi(job);
        }
        Download::past(self.path, self.status, self.completed)
    }
}

fn decode_records(bytes: &[u8]) -> Option<Vec<Record>> {
    if bytes.len() > MAX_BYTES {
        return None;
    }
    let plain = passwords::unprotect_local(bytes, DOMAIN).ok()?;
    serde_json::from_slice(&plain).ok()
}

pub(super) fn load_raw(dir: &Path) -> Loaded {
    let file = dir.join(FILE);
    if !file.metadata().is_ok_and(|m| m.len() <= MAX_BYTES as u64) {
        return Loaded(vec![]);
    }
    Loaded(
        fs::read(file)
            .ok()
            .and_then(|b| decode_records(&b))
            .unwrap_or_default(),
    )
}

#[cfg(test)]
pub(super) fn load(dir: &Path, limiter: &Arc<Limiter>) -> Vec<Download> {
    load_raw(dir).into_downloads(limiter)
}

fn save(dir: &Path, mut records: Vec<Record>) -> Result<(), ()> {
    // A saved cursor must never advance beyond durable file data.
    for r in &mut records {
        if let Some(p) = &r.resume {
            if OpenOptions::new()
                .write(true)
                .open(&p.part)
                .and_then(|f| f.sync_data())
                .is_err()
            {
                r.resume = None;
            }
        }
    }
    let plain = serde_json::to_vec(&records).map_err(|_| ())?;
    let blob = passwords::protect_local(&plain, DOMAIN, "AvelloDownloads")?;
    if blob.len() > MAX_BYTES {
        return Err(());
    }
    profile::write_atomic(dir, FILE, &blob).map_err(|_| ())
}

// Snapshot on the UI thread, then encrypt and flush on a single writer.
// Drop superseded pending snapshots, never the final one at shutdown.
#[derive(Default)]
pub(super) struct Writer {
    worker: Option<std::thread::JoinHandle<Result<(), ()>>>,
    pending: Option<Vec<Record>>,
}

impl Writer {
    pub fn stage(&mut self, entries: &[Download]) {
        self.pending = Some(entries.iter().filter_map(Record::from_download).collect());
    }
    pub fn flush(&mut self, dir: &Path, wait: bool) -> bool {
        let mut ok = true;
        if self
            .worker
            .as_ref()
            .is_some_and(|w| wait || w.is_finished())
        {
            ok = self.worker.take().unwrap().join().is_ok_and(|r| r.is_ok());
        }
        if self.worker.is_none() {
            if let Some(records) = self.pending.take() {
                if wait {
                    return save(dir, records).is_ok();
                }
                let root = dir.to_owned();
                self.worker = Some(std::thread::spawn(move || save(&root, records)));
            }
        }
        ok
    }
}
