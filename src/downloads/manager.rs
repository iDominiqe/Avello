use super::*;
use web::{Download, DownloadKind};

pub const PARALLEL: [usize; 5] = [1, 2, 3, 4, 6];
pub const RATES: [usize; 7] = [0, 256, 512, 1024, 2048, 5120, 10240];
pub const TYPES: [&str; 8] = [
    "Все файлы",
    "Архивы",
    "Видео",
    "Музыка",
    "Изображения",
    "Документы",
    "Программы",
    "Прочее",
];
pub const STATES: [&str; 5] = ["Все", "Активные", "Очередь", "На паузе", "Готовые"];

#[derive(PartialEq, Eq, Clone, Copy, Debug)]
pub enum Control {
    Type,
    Slots,
    Rate,
    Filter(usize),
    Parallel(usize),
    Limit(usize),
    State(usize),
    PauseAll,
    ResumeAll,
    Clear,
    ConfirmClear,
}

pub fn category(name: &str) -> usize {
    match name
        .rsplit_once('.')
        .map(|p| p.1)
        .unwrap_or("")
        .to_ascii_lowercase()
        .as_str()
    {
        "zip" | "rar" | "7z" | "gz" | "tar" | "xz" | "bz2" | "iso" | "zst" => 1,
        "mp4" | "mkv" | "mov" | "avi" | "webm" | "flv" | "wmv" | "m4v" => 2,
        "mp3" | "ogg" | "aac" | "wav" | "flac" | "m4a" | "opus" | "wma" => 3,
        "png" | "jpg" | "jpeg" | "webp" | "avif" | "gif" | "bmp" | "svg" | "heic" | "tiff" => 4,
        "pdf" | "doc" | "docx" | "txt" | "csv" | "xls" | "xlsx" | "ppt" | "pptx" | "epub"
        | "odt" | "rtf" | "md" => 5,
        "exe" | "msi" | "msix" | "apk" | "appx" | "dmg" | "deb" | "rpm" => 6,
        _ => 7,
    }
}

pub fn rate_label(kib: usize) -> String {
    match kib {
        0 => "Без лимита".to_owned(),
        _ => format!("{}/с", format_size(kib as u64 * 1024)),
    }
}

pub struct Manager {
    pub limiter: Arc<Limiter>,
    pub filter: usize,
    pub query: String,
    pub state: usize,
    pub speeds: [u64; 48],
    ticket: u64,
    changed: bool,
    saved: Instant,
    writer: history::Writer,
    dir: PathBuf,
    persist: bool,
}

pub(super) fn next(entries: &[Download]) -> Option<usize> {
    entries
        .iter()
        .enumerate()
        .filter_map(|(i, d)| {
            let ticket = d.queued?;
            if d.running || !d.resumable {
                return None;
            }
            if let DownloadKind::Multi(job) = &d.kind {
                if job.active_workers.load(Ordering::SeqCst) > 0 {
                    return None;
                }
            }
            Some((ticket, i))
        })
        .min()
        .map(|v| v.1)
}

pub(super) fn hold(d: &mut Download, cancel: bool) -> bool {
    let success = match &d.kind {
        DownloadKind::Multi(job) => {
            if cancel {
                job.cancel()
            } else {
                job.pause()
            }
            true
        }
        DownloadKind::Stream(task) => {
            if cancel {
                task.cancel();
                true
            } else {
                false
            }
        }
        DownloadKind::WebView(op) => unsafe {
            if cancel {
                op.Cancel()
            } else {
                op.Pause()
            }
        }
        .is_ok(),
        DownloadKind::Past => false,
    };
    if success {
        d.queued = None;
    }
    d.refresh();
    success
}

impl Manager {
    pub(super) fn rows(&self, entries: &[Download]) -> Vec<usize> {
        let query = self.query.trim().to_lowercase();
        let mut indices: Vec<_> = entries
            .iter()
            .enumerate()
            .filter(|(_, d)| {
                (query.is_empty() || d.name.to_lowercase().contains(&query))
                    && (self.filter == 0 || self.filter == category(&d.name))
                    && match self.state {
                        1 => d.running,
                        2 => d.queued.is_some(),
                        3 => d.resumable && d.queued.is_none(),
                        4 => d.completed,
                        _ => true,
                    }
            })
            .map(|(i, _)| i)
            .collect();
        if self.state == 2 {
            indices.sort_by_key(|&i| entries[i].queued);
        }
        indices
    }
    pub fn load_records(dir: &Path) -> history::Loaded {
        history::load_raw(dir)
    }
    pub fn build_entries(&self, snapshot: history::Loaded) -> Vec<Download> {
        snapshot.into_downloads(&self.limiter)
    }
    pub fn empty(limiter: Arc<Limiter>, guest: bool) -> Self {
        Self {
            limiter,
            dir: path(),
            persist: !guest,
            filter: 0,
            query: String::new(),
            state: 0,
            speeds: [0; 48],
            ticket: 0,
            changed: false,
            saved: Instant::now(),
            writer: history::Writer::default(),
        }
    }
    #[cfg(test)]
    pub fn new(prefs: &Prefs, guest: bool) -> (Self, Vec<Download>) {
        let limiter = Limiter::new(prefs.download_kib);
        let mgr = Self::empty(limiter, guest);
        let entries = if guest {
            Vec::new()
        } else {
            mgr.build_entries(Self::load_records(&mgr.dir))
        };
        (mgr, entries)
    }

    pub(super) fn enqueue(&mut self, d: &mut Download) {
        self.ticket += 1;
        d.queued = Some(self.ticket);
        d.refresh();
    }

    pub(super) fn dispatch(&mut self, entries: &mut [Download], limit: usize) -> Option<String> {
        let mut problem = None;
        for _ in entries.iter().filter(|d| d.running).count()..limit {
            let Some(i) = next(entries) else {
                break;
            };
            let d = &mut entries[i];
            d.queued = None;
            let result = match &d.kind {
                DownloadKind::Multi(j) => j.resume(),
                DownloadKind::WebView(op) => {
                    unsafe { op.Resume() }.map_err(|_| "Не удалось продолжить загрузку".to_owned())
                }
                DownloadKind::Stream(_) | DownloadKind::Past => continue,
            };
            d.refresh();
            self.changed = true;
            if let Err(msg) = result {
                problem = Some(msg);
            }
        }
        problem
    }

    fn save(&mut self, entries: &[Download], exit: bool) -> bool {
        if !self.persist {
            return true;
        }
        if self.changed
            || ((exit || self.saved.elapsed() >= Duration::from_secs(4))
                && entries
                    .iter()
                    .any(|d| matches!(d.kind, DownloadKind::Multi(_)) && (exit || d.running)))
        {
            self.writer.stage(entries);
            self.saved = Instant::now();
            self.changed = false;
        }
        self.writer.flush(&self.dir, exit)
    }
}

impl Browser {
    pub fn download_rows(&self) -> Vec<usize> {
        self.transfers.rows(&self.downloads)
    }

    pub fn add_download(&mut self, mut d: Download) {
        let busy = self.downloads.iter().filter(|e| e.running).count()
            >= self.prefs.parallel_downloads
            || self.downloads.iter().any(|e| e.queued.is_some());
        if matches!(d.kind, DownloadKind::Multi(_)) || (busy && d.running && hold(&mut d, false)) {
            self.transfers.enqueue(&mut d);
        }
        self.downloads.insert(0, d);
        self.download_changed();
        self.notify(if self.downloads[0].queued.is_some() {
            "Добавлено в очередь   ·   Ctrl + J"
        } else {
            "Загрузка   ·   Ctrl + J"
        });
        if self.popup.downloads {
            self.position_popup();
        }
    }

    fn download_changed(&mut self) {
        self.transfers.changed = true;
        if let Some(msg) = self
            .transfers
            .dispatch(&mut self.downloads, self.prefs.parallel_downloads)
        {
            self.notify(&msg);
        }
        let mut count = 0;
        self.downloads.retain(|d| {
            if !matches!(d.kind, DownloadKind::Past) {
                return true;
            }
            count += 1;
            count <= history::HISTORY
        });
        if !self.transfers.save(&self.downloads, false) {
            self.notify("Не удалось сохранить историю загрузок");
        }
    }

    pub fn tick_downloads(&mut self) {
        let mut changed = false;
        let mut active = false;
        let mut speed = 0;
        for d in &mut self.downloads {
            if matches!(d.kind, DownloadKind::Past) {
                continue;
            }
            let was = (d.running, d.resumable, d.completed);
            d.refresh();
            changed |= was != (d.running, d.resumable, d.completed);
            active |= d.running;
            speed += d.speed();
        }
        let graph_changed = self.transfers.speeds[0] > 0;
        self.transfers.speeds.rotate_left(1);
        self.transfers.speeds[47] = speed;
        if changed
            || (self.downloads.iter().any(|d| d.queued.is_some())
                && self.downloads.iter().filter(|d| d.running).count()
                    < self.prefs.parallel_downloads)
        {
            self.download_changed();
        } else if !self.transfers.save(&self.downloads, false) {
            self.notify("Не удалось сохранить историю загрузок");
        }
        if self.popup.downloads && (active || changed) {
            unsafe {
                InvalidateRect(self.popup.window, null(), 0);
            }
        }
        if changed {
            self.redraw()
        } else if self.internal_page == pages::DOWNLOADS
            && (active || graph_changed || self.transfers.speeds.iter().any(|&s| s > 0))
        {
            self.redraw_list()
        }
    }

    pub fn finish_downloads(&mut self) {
        for d in &mut self.downloads {
            if let DownloadKind::Multi(j) = &d.kind {
                j.pause();
                if !self.transfers.persist || !j.can_restore() {
                    j.cancel();
                }
                self.transfers.changed = true;
            }
            if !matches!(d.kind, DownloadKind::Past) {
                d.refresh();
                self.transfers.changed = true;
            }
        }
        self.transfers.save(&self.downloads, true);
    }

    pub fn download_menu(&mut self, id: usize) {
        let Some(d)=self.downloads.iter().find(|d|d.id==id) else {return};
        let mut rows=Vec::new();
        if d.completed {rows.push(("Открыть файл",A::Download(id,2)));}
        if d.running || d.resumable || d.queued.is_some(){
            if !matches!(d.kind, DownloadKind::Stream(_)) {
                let action=if d.queued.is_some() {"Убрать из очереди"}
                    else if d.running {"Приостановить"} else {"Продолжить"};
                rows.push((action,A::Download(id,0)));
            }
            rows.push(("Отменить загрузку",A::Download(id,1)));
        }
        rows.push(("Показать в папке",if d.path.as_os_str().is_empty(){A::None}else{A::Download(id,3)}));
        if matches!(d.kind,DownloadKind::Past){
            rows.push(("",A::None));
            rows.push(("Убрать из списка",A::Download(id,4)));
        }
        if let A::Download(id,op)=actions::choose(self.h,&rows){
            self.download_action(id,op);
        }
    }
    pub fn download_action(&mut self, id: usize, op: u8) {
        let Some(i) = self.downloads.iter().position(|d| d.id == id) else {
            return;
        };
        let d = &mut self.downloads[i];
        match op {
            0 if d.queued.is_some() => {
                d.queued = None;
                d.refresh();
            }
            0 if d.resumable => self.transfers.enqueue(d),
            0 | 1 if d.running || d.resumable => {
                if !hold(d, op == 1) {
                    self.notify("Действие недоступно");
                }
            }
            2 if d.completed => {
                if !web::open_download_file(self.h, &d.path) {
                    self.notify("Файл не найден");
                }
                return;
            }
            3 => {
                if d.path.as_os_str().is_empty() || !web::reveal_in_folder(self.h, &d.path) {
                    self.notify("Папка недоступна");
                }
                return;
            }
            4 if matches!(d.kind, DownloadKind::Past) => {
                self.downloads.remove(i);
            }
            _ => return,
        }
        self.download_changed();
    }

    pub fn download_control(&mut self, control: Control) {
        use Control::*;
        let mut choices: Vec<(String, A)> = vec![];
        let marked = |active:bool,s:String| if active {format!("✓  {s}")}else{s};
        let mut pref = false;
        let mut reset = false;
        match control {
            Type => {
                for (i, label) in TYPES.iter().enumerate() {
                    choices.push((marked(self.transfers.filter==i,label.to_string()), A::Downloads(Filter(i))))
                }
            }
            Slots => {
                for i in PARALLEL {
                    choices.push((marked(self.prefs.parallel_downloads==i,format!("Одновременно · {i}")), A::Downloads(Parallel(i))))
                }
            }
            Rate => {
                choices.push(("Только потоки Avello".into(), A::None));
                for i in RATES {
                    choices.push((marked(self.prefs.download_kib==i,rate_label(i)), A::Downloads(Limit(i))))
                }
            }
            Clear => {
                choices.push((
                    "Очистить историю загрузок".into(),
                    A::Downloads(ConfirmClear),
                ));
                choices.push(("Файлы останутся на диске".into(), A::None));
            }
            ConfirmClear => {
                self.downloads
                    .retain(|d| !matches!(d.kind, DownloadKind::Past));
            }
            State(i) => {
                self.transfers.state = i;
                reset = true;
            }
            Filter(i) => {
                self.transfers.filter = i;
                reset = true;
            }
            Parallel(i) => {
                self.prefs.parallel_downloads = i;
                pref = true;
            }
            Limit(i) => {
                self.prefs.download_kib = i;
                self.transfers.limiter.set(i);
                pref = true;
            }
            PauseAll => {
                for d in &mut self.downloads {
                    if d.running {
                        hold(d, false);
                    } else if d.queued.take().is_some() {
                        d.refresh();
                    }
                }
            }
            ResumeAll => {
                for d in self.downloads.iter_mut().rev() {
                    if d.resumable && d.queued.is_none() {
                        self.transfers.enqueue(d);
                    }
                }
            }
        }
        if !choices.is_empty() {
            let rows: Vec<_> = choices.iter().map(|(s, a)| (s.as_str(), *a)).collect();
            if let A::Downloads(c) = actions::choose(self.h, &rows) {
                self.download_control(c);
            }
            return;
        }
        if reset {
            self.scroll = Default::default();
            self.offset = 0;
            return;
        }
        if pref {
            self.dirty = true;
            self.save();
        }
        self.download_changed();
    }
}
