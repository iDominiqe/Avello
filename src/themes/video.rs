use super::*;
use std::{ffi::c_void, time::Duration};
use windows::{
    core::{Interface, HRESULT},
    Win32::Media::MediaFoundation::*,
};

pub struct Frame {
    pub pixels: Vec<u32>,
    pub width: i32,
    // Output is normalized to top-down DIB order.
    pub dib_height: i32,
}
pub struct Player {
    pub file: String,
    pub frames: mpsc::Receiver<Frame>,
}
pub fn valid_file(file: &str) -> bool {
    let path = Path::new(file);
    matches!(path.components().next(),Some(std::path::Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)))
        && path.is_absolute()
        && file.len() <= 4096
        && !file.contains('\0')
        && path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("mp4"))
}
impl Player {
    pub fn open(file: &str) -> Self {
        // One frame of backpressure. Dropping the receiver stops the worker,
        // including a decoder currently blocked while the UI is busy.
        let (tx, frames) = mpsc::sync_channel(1);
        let path = file.to_owned();
        std::thread::spawn(move || unsafe {
            if !valid_file(&path) || !Path::new(&path).is_file() {
                return;
            }
            if CoInitializeEx(null(), COINIT_MULTITHREADED as u32) < 0 {
                return;
            }
            let _ = play(&path, &tx);
            CoUninitialize();
        });
        Self {
            file: file.to_owned(),
            frames,
        }
    }
}

// Media Foundation is optional on Windows N. Resolve its entry points only
// when a user chooses a local video, keeping the base browser independent.
struct Module(HMODULE);
impl Drop for Module {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}
impl Module {
    unsafe fn system(name: &str) -> Option<Self> {
        let h = LoadLibraryExW(
            wide(name).as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        (!h.is_null()).then(|| Self(h))
    }
}
type Out = *mut *mut c_void;
unsafe fn play(path: &str, tx: &mpsc::SyncSender<Frame>) -> Option<()> {
    let platform = Module::system("mfplat.dll")?;
    let readwrite = Module::system("mfreadwrite.dll")?;
    macro_rules! symbol {
        ($dll:expr,$name:literal,$ty:ty) => {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, $ty>(GetProcAddress(
                $dll.0,
                concat!($name, "\0").as_ptr(),
            )?)
        };
    }
    let start = symbol!(
        platform,
        "MFStartup",
        unsafe extern "system" fn(u32, u32) -> HRESULT
    );
    let stop = symbol!(
        platform,
        "MFShutdown",
        unsafe extern "system" fn() -> HRESULT
    );
    let attributes = symbol!(
        platform,
        "MFCreateAttributes",
        unsafe extern "system" fn(Out, u32) -> HRESULT
    );
    let media_type = symbol!(
        platform,
        "MFCreateMediaType",
        unsafe extern "system" fn(Out) -> HRESULT
    );
    let open = symbol!(
        readwrite,
        "MFCreateSourceReaderFromURL",
        unsafe extern "system" fn(*const u16, *mut c_void, Out) -> HRESULT
    );
    start(MF_VERSION, MFSTARTUP_LITE).ok().ok()?;
    let result = (|| {
        let mut raw = null_mut();
        attributes(&mut raw, 1).ok().ok()?;
        let attrs = IMFAttributes::from_raw(raw);
        attrs
            .SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)
            .ok()?;
        media_type(&mut raw).ok().ok()?;
        let output = IMFMediaType::from_raw(raw);
        output.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video).ok()?;
        output.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_RGB32).ok()?;
        let path = wide(path);
        loop {
            open(path.as_ptr(), attrs.as_raw(), &mut raw).ok().ok()?;
            let reader = IMFSourceReader::from_raw(raw);
            if !decode(&reader, &output, tx)? {
                return Some(());
            }
        }
    })();
    let _ = stop();
    result
}

unsafe fn decode(
    reader: &IMFSourceReader,
    out: &IMFMediaType,
    tx: &mpsc::SyncSender<Frame>,
) -> Option<bool> {
    let stream = MF_SOURCE_READER_FIRST_VIDEO_STREAM.0 as u32;
    reader
        .SetStreamSelection(MF_SOURCE_READER_ALL_STREAMS.0 as u32, false)
        .ok()?;
    reader.SetStreamSelection(stream, true).ok()?;
    let size = reader
        .GetCurrentMediaType(stream)
        .ok()?
        .GetUINT64(&MF_MT_FRAME_SIZE)
        .ok()?;
    let (w, h) = ((size >> 32) as usize, size as u32 as usize);
    if !(16..=1920).contains(&w) || !(16..=1920).contains(&h) || w * h > 1920 * 1080 {
        return None;
    }
    reader.SetCurrentMediaType(stream, None, out).ok()?;
    // H.264 decoders often align the output height to 16 lines on the first
    // sample (e.g. 360 -> 368 or 1080 -> 1088). Never show the padding.
    let layout = || {
        let format = reader.GetCurrentMediaType(stream).ok()?;
        let size = format.GetUINT64(&MF_MT_FRAME_SIZE).ok()?;
        let (fw, fh) = ((size >> 32) as usize, size as u32 as usize);
        if !(w..=w + 63).contains(&fw)
            || !(h..=h + 63).contains(&fh)
            || format.GetGUID(&MF_MT_SUBTYPE).ok()? != MFVideoFormat_RGB32
        {
            return None;
        }
        let stride = format
            .GetUINT32(&MF_MT_DEFAULT_STRIDE)
            .unwrap_or((fw * 4) as u32) as i32;
        ((w * 4..=fw * 4 + 256).contains(&(stride.unsigned_abs() as usize))).then_some((stride, fh))
    };
    let (mut stride, mut rows) = layout()?;
    let mut previous = None;
    let mut deadline = Instant::now();
    let mut sent = 0;
    let mut skipped = 0;
    loop {
        let (mut sample, mut flags, mut timestamp) = (None, 0, 0);
        reader
            .ReadSample(
                stream,
                0,
                None,
                Some(&mut flags),
                Some(&mut timestamp),
                Some(&mut sample),
            )
            .ok()?;
        if flags & MF_SOURCE_READERF_ENDOFSTREAM.0 as u32 != 0 {
            return (sent > 1).then_some(true);
        }
        if flags & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
            (stride, rows) = layout()?;
        }
        skipped += 1;
        if skipped > 90 {
            return None;
        }
        let Some(sample) = sample else {
            continue;
        };
        if let Some(last) = previous {
            let delay = timestamp.saturating_sub(last);
            if delay < 320_000 {
                continue;
            }
            deadline += Duration::from_micros((delay / 10).min(150_000) as u64);
            std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
            if deadline.elapsed() > Duration::from_millis(100) {
                deadline = Instant::now();
            }
        }
        previous = Some(timestamp);
        skipped = 0;
        let buf = sample.ConvertToContiguousBuffer().ok()?;
        let (mut data, mut len) = (null_mut(), 0);
        buf.Lock(&mut data, None, Some(&mut len)).ok()?;
        let mut pixels = vec![0u32; w * h];
        let pitch = stride.unsigned_abs() as usize;
        let valid = !data.is_null() && (len as usize) >= pitch * rows;
        if valid {
            for row in 0..h {
                let line = if stride < 0 { rows - 1 - row } else { row };
                copy_nonoverlapping(
                    data.add(line * pitch),
                    pixels.as_mut_ptr().add(row * w).cast::<u8>(),
                    w * 4,
                );
            }
        }
        buf.Unlock().ok()?;
        if !valid {
            return None;
        }
        let frame = Frame {
            width: w as i32,
            dib_height: -(h as i32),
            pixels,
        };
        if tx.send(frame).is_err() {
            return Some(false);
        }
        sent += 1;
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_paths_only() {
        assert!(valid_file(r"C:\Videos\sky.MP4"));
        for path in [
            "https://site/video.mp4",
            r"\\server\share\clip.mp4",
            "../video.mp4",
            r"C:\test.html",
        ] {
            assert!(!valid_file(path));
        }
    }
    #[test]
    #[ignore = "Requires a local MP4 file in AVELLO_TEST_VIDEO"]
    fn decode_clip() {
        let path = std::env::var("AVELLO_TEST_VIDEO").unwrap();
        let player = Player::open(&path);
        for _ in 0..36 {
            let frame = player.frames.recv_timeout(Duration::from_secs(4)).unwrap();
            assert_eq!(
                frame.pixels.len(),
                (frame.width * frame.dib_height.abs()) as usize
            );
            assert!(frame.pixels.iter().any(|&v| v & 0xffffff != 0));
        }
    }
}
