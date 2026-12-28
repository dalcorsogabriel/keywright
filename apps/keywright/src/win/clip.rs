//! Reading and writing the Windows clipboard for the history (module 4).
//!
//! All clipboard access runs on one worker thread: reading may wait for the
//! app that copied (delayed rendering) and writing may wait for the previous
//! owner, and neither may ever block or re-enter the UI thread.
//!
//! Windows' own history (Win+V) is left alone. Keywright keeps its own
//! encrypted list and honours the formats password managers use to say "do
//! not keep this". Images are kept as PNG (screenshots arrive as PNG or as
//! a bitmap that is converted once).

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

use futures::channel::mpsc::UnboundedSender;
use keywright_core::clip::{Content, Why, sensitive};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, GetClipboardOwner,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, SetClipboardData,
};
use windows::Win32::System::Memory::{
    GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock,
};
use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP};
use windows::core::w;

use keywright_input_win::{send, winutil};

use super::app::Event;

/// Biggest raw bitmap we try to convert (a 8K screenshot is ~130 MB).
const MAX_DIB: usize = 160 * 1024 * 1024;
/// Formatting bigger than this is dropped (the plain text is kept).
const MAX_FORMATTING: usize = 2 * 1024 * 1024;
/// A longer text (in bytes, as UTF-16) is not worth keeping in a history
/// that lives in memory: 8 million characters.
const MAX_TEXT: usize = 16 * 1024 * 1024;

/// Limits from settings, copied for each read.
#[derive(Clone)]
pub struct Limits {
    pub images: bool,
    pub files: bool,
    pub rich_text: bool,
    pub skip_sensitive: bool,
    pub max_image_bytes: usize,
    pub ignore_apps: Vec<String>,
}

/// One capture. Images carry their PNG bytes (the app stores them as an
/// encrypted blob and fills in `Content::Image::blob`).
pub struct Captured {
    pub content: Content,
    pub png: Option<Vec<u8>>,
    pub source: Option<String>,
}

pub enum Read {
    Got(Captured),
    /// Not kept, and why (shown in Settings → Clipboard → Last copy).
    Skipped(Why),
    Nothing,
}

enum Job {
    Read(Limits),
    /// Copy the selection, change it, paste it back.
    Transform(String),
    Write {
        content: Content,
        png: Option<Vec<u8>>,
        plain: bool,
        paste_into: Option<isize>,
    },
}

pub struct Worker {
    tx: Sender<Job>,
}

impl Worker {
    pub fn start(owner: HWND, events: UnboundedSender<Event>) -> Worker {
        let (tx, rx) = channel::<Job>();
        let owner = winutil::to_raw(owner);
        let _ = std::thread::Builder::new()
            .name("keywright-clipboard".into())
            .spawn(move || work(winutil::from_raw(owner), &rx, &events));
        Worker { tx }
    }

    /// The clipboard changed: read it (coalesced with later changes).
    pub fn read(&self, limits: Limits) {
        let _ = self.tx.send(Job::Read(limits));
    }

    /// Runs a text transform (`keywright_core::text`) on the selection of
    /// the active app.
    pub fn transform(&self, name: &str) {
        let _ = self.tx.send(Job::Transform(name.to_string()));
    }

    /// Puts content on the clipboard; then, when `paste_into` is a window,
    /// brings it forward and pastes (Ctrl+V).
    pub fn write(
        &self,
        content: Content,
        png: Option<Vec<u8>>,
        plain: bool,
        paste_into: Option<isize>,
    ) {
        let _ = self.tx.send(Job::Write {
            content,
            png,
            plain,
            paste_into,
        });
    }
}

fn work(owner: HWND, rx: &Receiver<Job>, events: &UnboundedSender<Event>) {
    let mut last_seq = 0u32;
    while let Ok(job) = rx.recv() {
        match job {
            Job::Read(mut limits) => {
                // Let the app finish writing all its formats, then take only
                // the newest request (a burst of changes is read once).
                std::thread::sleep(Duration::from_millis(40));
                while let Ok(next) = rx.try_recv() {
                    match next {
                        Job::Read(l) => limits = l,
                        Job::Transform(name) => do_transform(owner, &name, events),
                        w @ Job::Write { .. } => {
                            do_write(owner, w, events);
                        }
                    }
                }
                // SAFETY: plain query.
                let seq = unsafe { GetClipboardSequenceNumber() };
                if seq != 0 && seq == last_seq {
                    continue;
                }
                last_seq = seq;
                let r = read(&limits);
                let _ = events.unbounded_send(Event::Clipboard(r));
            }
            Job::Transform(name) => do_transform(owner, &name, events),
            w @ Job::Write { .. } => do_write(owner, w, events),
        }
    }
}

fn do_transform(owner: HWND, name: &str, events: &UnboundedSender<Event>) {
    send::wait_modifiers_up(1500);
    // SAFETY: plain query.
    let before = unsafe { GetClipboardSequenceNumber() };
    send::copy();
    let start = std::time::Instant::now();
    // SAFETY: plain query.
    while unsafe { GetClipboardSequenceNumber() } == before {
        if start.elapsed() > Duration::from_millis(700) {
            let _ = events.unbounded_send(Event::NothingSelected);
            return;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    std::thread::sleep(Duration::from_millis(30));
    let text = {
        let Some(_open) = Open::new(None) else { return };
        data(u32::from(CF_UNICODETEXT.0), 16 * 1024 * 1024)
            .map(|b| utf16_text(&b))
            .unwrap_or_default()
    };
    if text.is_empty() {
        let _ = events.unbounded_send(Event::NothingSelected);
        return;
    }
    let mut out = keywright_core::text::transform(name, &text);
    if text.contains("\r\n") {
        out = out.replace("\r\n", "\n").replace('\n', "\r\n");
    }
    if write(owner, &Content::Text(out), None, true) {
        std::thread::sleep(Duration::from_millis(30));
        send::paste();
    }
}

fn do_write(owner: HWND, job: Job, events: &UnboundedSender<Event>) {
    let Job::Write {
        content,
        png,
        plain,
        paste_into,
    } = job
    else {
        return;
    };
    let ok = write(owner, &content, png.as_deref(), plain);
    let _ = events.unbounded_send(Event::ClipboardWritten(ok));
    if ok && let Some(target) = paste_into {
        // Give the popup a moment to close, then paste where the user was.
        std::thread::sleep(Duration::from_millis(60));
        let target = winutil::from_raw(target);
        winutil::force_foreground(target);
        std::thread::sleep(Duration::from_millis(70));
        // Shift+Enter is still held: Ctrl+Shift+V is another command.
        send::wait_modifiers_up(1000);
        // Never into a window the user did not choose: that one was closed,
        // or Windows kept another in front.
        let there = winutil::exists(target)
            && winutil::foreground().is_some_and(|h| winutil::pid(h) == winutil::pid(target));
        if there {
            send::paste();
        } else {
            let _ = events.unbounded_send(Event::NotPasted);
        }
    }
}

struct Open;

impl Open {
    /// The clipboard may be held for a moment by the app that wrote it
    /// (screenshot tools render on request): retry for up to ~1.5 s.
    fn new(owner: Option<HWND>) -> Option<Open> {
        for i in 0..30 {
            // SAFETY: plain call; closed in Drop.
            if unsafe { OpenClipboard(owner) }.is_ok() {
                return Some(Open);
            }
            std::thread::sleep(Duration::from_millis(if i < 10 { 15 } else { 70 }));
        }
        None
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        // SAFETY: we opened it.
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

fn format(name: windows::core::PCWSTR) -> u32 {
    // SAFETY: constant string.
    unsafe { RegisterClipboardFormatW(name) }
}

fn available(f: u32) -> bool {
    // SAFETY: plain query.
    unsafe { IsClipboardFormatAvailable(f) }.is_ok()
}

/// Copies the bytes of a clipboard handle (at most `max`).
fn bytes(h: HANDLE, max: usize) -> Option<Vec<u8>> {
    let g = HGLOBAL(h.0);
    // SAFETY: the handle belongs to the open clipboard; locked while copied.
    unsafe {
        let size = GlobalSize(g);
        if size == 0 || size > max {
            return None;
        }
        let p = GlobalLock(g) as *const u8;
        if p.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(p, size).to_vec();
        let _ = GlobalUnlock(g);
        Some(v)
    }
}

/// Bytes a format takes; 0 when it is not there.
fn size(f: u32) -> usize {
    if !available(f) {
        return 0;
    }
    // SAFETY: the clipboard is open (callers hold `Open`).
    unsafe { GetClipboardData(f).map_or(0, |h| GlobalSize(HGLOBAL(h.0))) }
}

fn data(f: u32, max: usize) -> Option<Vec<u8>> {
    if !available(f) {
        return None;
    }
    // SAFETY: the clipboard is open (callers hold `Open`).
    let h = unsafe { GetClipboardData(f) }.ok()?;
    bytes(h, max)
}

fn utf16_text(b: &[u8]) -> String {
    let units: Vec<u16> = b
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .take_while(|u| *u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

fn ascii_z(b: &[u8]) -> String {
    let end = b.iter().position(|c| *c == 0).unwrap_or(b.len());
    String::from_utf8_lossy(&b[..end]).into_owned()
}

/// Reads what is on the clipboard now.
pub fn read(limits: &Limits) -> Read {
    // Formats used by password managers and others to opt out
    // (documented by Microsoft for clipboard history and monitors).
    let exclude = format(w!("ExcludeClipboardContentFromMonitorProcessing"));
    let can_include = format(w!("CanIncludeInClipboardHistory"));
    let viewer_ignore = format(w!("Clipboard Viewer Ignore"));
    let png_format = format(w!("PNG"));
    let html_format = format(w!("HTML Format"));
    let rtf_format = format(w!("Rich Text Format"));
    if available(exclude) {
        return Read::Skipped(Why::Private);
    }
    // SAFETY: plain query.
    let source = unsafe { GetClipboardOwner() }
        .ok()
        .and_then(winutil::exe_of);
    if let Some(exe) = &source {
        if exe == "keywright.exe" {
            return Read::Nothing; // our own paste
        }
        if limits.ignore_apps.iter().any(|e| e == exe)
            || keywright_core::settings::ALWAYS_IGNORED.contains(&exe.as_str())
        {
            return Read::Skipped(Why::Ignored(exe.clone()));
        }
    }
    let Some(open) = Open::new(None) else {
        return Read::Skipped(Why::Busy);
    };
    if let Some(b) = data(can_include, 64)
        && b.len() >= 4
        && u32::from_le_bytes([b[0], b[1], b[2], b[3]]) == 0
    {
        return Read::Skipped(Why::Private);
    }
    if limits.files && available(u32::from(CF_HDROP.0)) {
        // SAFETY: clipboard is open; the HDROP is owned by the clipboard.
        if let Ok(h) = unsafe { GetClipboardData(u32::from(CF_HDROP.0)) } {
            let files = drop_files(HDROP(h.0));
            if !files.is_empty() {
                return Read::Got(Captured {
                    content: Content::Files(files),
                    png: None,
                    source,
                });
            }
        }
    }
    if size(u32::from(CF_UNICODETEXT.0)) > MAX_TEXT {
        return Read::Skipped(Why::TooLong);
    }
    if let Some(b) = data(u32::from(CF_UNICODETEXT.0), MAX_TEXT) {
        let text = utf16_text(&b);
        if !text.trim().is_empty() {
            // "Clipboard Viewer Ignore" is how many password tools hide a
            // copied secret; it applies to text only (some screenshot tools
            // set it too, and their images are what the user wants).
            if available(viewer_ignore) {
                return Read::Skipped(Why::Private);
            }
            if limits.skip_sensitive
                && let Some(kind) = sensitive(&text)
            {
                return Read::Skipped(Why::Sensitive(kind));
            }
            let (mut html, mut rtf) = (None, None);
            if limits.rich_text {
                html = data(html_format, MAX_FORMATTING).map(|b| ascii_z(&b));
                rtf = data(rtf_format, MAX_FORMATTING).map(|b| ascii_z(&b));
            }
            let content = if html.is_some() || rtf.is_some() {
                Content::Rich { text, html, rtf }
            } else {
                Content::Text(text)
            };
            return Read::Got(Captured {
                content,
                png: None,
                source,
            });
        }
    }
    if limits.images {
        let png = data(png_format, MAX_DIB).filter(|p| p.starts_with(b"\x89PNG"));
        let dib = match png {
            Some(_) => None,
            None => {
                data(u32::from(CF_DIB.0), MAX_DIB).or_else(|| data(u32::from(CF_DIBV5.0), MAX_DIB))
            }
        };
        // Converting takes a while: other programs may use the clipboard.
        drop(open);
        let png = png.or_else(|| dib_to_png(&dib?));
        if let Some(png) = png {
            if png.len() > limits.max_image_bytes {
                return Read::Skipped(Why::TooBig(png.len().div_ceil(1024 * 1024)));
            }
            let (width, height) = png_size(&png);
            return Read::Got(Captured {
                content: Content::Image {
                    blob: String::new(),
                    width,
                    height,
                    bytes: png.len() as u64,
                },
                png: Some(png),
                source,
            });
        }
    }
    Read::Nothing
}

fn png_size(png: &[u8]) -> (u32, u32) {
    if png.len() < 24 {
        return (0, 0);
    }
    let w = u32::from_be_bytes([png[16], png[17], png[18], png[19]]);
    let h = u32::from_be_bytes([png[20], png[21], png[22], png[23]]);
    (w, h)
}

/// Converts a packed DIB (any depth Windows produces) to PNG.
pub fn dib_to_png(dib: &[u8]) -> Option<Vec<u8>> {
    let bmp = bmp(dib);
    if bmp.is_empty() {
        return None;
    }
    let img = image::load_from_memory_with_format(&bmp, image::ImageFormat::Bmp).ok()?;
    // Screenshots often carry an all-zero alpha channel: keep RGB only.
    let rgb = img.to_rgb8();
    let mut out = std::io::Cursor::new(Vec::new());
    rgb.write_to(&mut out, image::ImageFormat::Png).ok()?;
    Some(out.into_inner())
}

/// A packed 32-bit DIB of a PNG (for apps that only take bitmaps).
pub(crate) fn png_to_dib(png: &[u8]) -> Option<Vec<u8>> {
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png).ok()?;
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut v = Vec::with_capacity(40 + (w * h * 4) as usize);
    v.extend_from_slice(&40u32.to_le_bytes());
    v.extend_from_slice(&(w as i32).to_le_bytes());
    v.extend_from_slice(&(h as i32).to_le_bytes()); // bottom-up
    v.extend_from_slice(&1u16.to_le_bytes());
    v.extend_from_slice(&32u16.to_le_bytes());
    v.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    v.extend_from_slice(&(w * h * 4).to_le_bytes());
    v.extend_from_slice(&[0u8; 16]);
    for y in (0..h).rev() {
        for x in 0..w {
            let p = rgba.get_pixel(x, y).0;
            v.extend_from_slice(&[p[2], p[1], p[0], p[3]]);
        }
    }
    Some(v)
}

fn drop_files(h: HDROP) -> Vec<String> {
    // SAFETY: valid HDROP from the clipboard; buffers sized from the query.
    unsafe {
        let n = DragQueryFileW(h, u32::MAX, None);
        (0..n.min(10_000))
            .filter_map(|i| {
                let len = DragQueryFileW(h, i, None) as usize;
                let mut buf = vec![0u16; len + 1];
                let got = DragQueryFileW(h, i, Some(&mut buf)) as usize;
                (got > 0).then(|| String::from_utf16_lossy(&buf[..got]))
            })
            .collect()
    }
}

pub(crate) fn global(data: &[u8]) -> Option<HANDLE> {
    // SAFETY: allocation filled before being handed to the clipboard, which
    // then owns it.
    unsafe {
        let g = GlobalAlloc(GMEM_MOVEABLE, data.len().max(1)).ok()?;
        let p = GlobalLock(g) as *mut u8;
        if p.is_null() {
            return None;
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        let _ = GlobalUnlock(g);
        Some(HANDLE(g.0))
    }
}

pub(crate) fn utf16z(s: &str) -> Vec<u8> {
    s.encode_utf16()
        .chain(std::iter::once(0))
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn ascii_bytes_z(s: &str) -> Vec<u8> {
    let mut v = s.as_bytes().to_vec();
    v.push(0);
    v
}

/// DROPFILES header + double-NUL list of wide paths.
pub(crate) fn hdrop_bytes(files: &[String]) -> Vec<u8> {
    let mut v = Vec::new();
    v.extend_from_slice(&20u32.to_le_bytes()); // pFiles: offset of the list
    v.extend_from_slice(&0i32.to_le_bytes()); // pt.x
    v.extend_from_slice(&0i32.to_le_bytes()); // pt.y
    v.extend_from_slice(&0u32.to_le_bytes()); // fNC
    v.extend_from_slice(&1u32.to_le_bytes()); // fWide
    for f in files {
        v.extend(utf16z(f));
    }
    v.extend_from_slice(&[0, 0]);
    v
}

/// Puts content on the clipboard. `plain` keeps text only (no formatting).
/// Returns false when it could not.
pub fn write(owner: HWND, content: &Content, png: Option<&[u8]>, plain: bool) -> bool {
    // Before the clipboard is taken: it can take a while.
    let dib = match content {
        Content::Image { .. } => png.and_then(png_to_dib),
        _ => None,
    };
    let Some(_open) = Open::new(Some(owner)) else {
        return false;
    };
    let set = |fmt: u32, data: &[u8]| -> bool {
        match global(data) {
            // SAFETY: the clipboard is open and owned by our window; the
            // handle is handed over to it.
            Some(h) => unsafe { SetClipboardData(fmt, Some(h)) }.is_ok(),
            None => false,
        }
    };
    // SAFETY: the clipboard is open.
    if unsafe { EmptyClipboard() }.is_err() {
        return false;
    }
    match content {
        Content::Text(t) => set(u32::from(CF_UNICODETEXT.0), &utf16z(t)),
        Content::Rich { text, html, rtf } => {
            let ok = set(u32::from(CF_UNICODETEXT.0), &utf16z(text));
            if ok && !plain {
                if let Some(h) = html {
                    set(format(w!("HTML Format")), &ascii_bytes_z(h));
                }
                if let Some(r) = rtf {
                    set(format(w!("Rich Text Format")), &ascii_bytes_z(r));
                }
            }
            ok
        }
        Content::Files(f) => {
            if plain {
                return set(u32::from(CF_UNICODETEXT.0), &utf16z(&f.join("\r\n")));
            }
            let ok = set(u32::from(CF_HDROP.0), &hdrop_bytes(f));
            // Plain-text paths too, for apps that do not take files.
            set(u32::from(CF_UNICODETEXT.0), &utf16z(&f.join("\r\n")));
            ok
        }
        Content::Image { .. } => {
            let Some(png) = png else { return false };
            let mut ok = false;
            if let Some(dib) = dib {
                ok = set(u32::from(CF_DIB.0), &dib);
            }
            ok |= set(format(w!("PNG")), png);
            ok
        }
    }
}

/// A BMP file (header + DIB), for decoding a bitmap from the clipboard.
pub fn bmp(dib: &[u8]) -> Vec<u8> {
    if dib.len() < 40 {
        return Vec::new();
    }
    let header = u32::from_le_bytes([dib[0], dib[1], dib[2], dib[3]]) as usize;
    if header < 40 || header > dib.len() {
        return Vec::new();
    }
    let bit_count = u16::from_le_bytes([dib[14], dib[15]]);
    let compression = u32::from_le_bytes([dib[16], dib[17], dib[18], dib[19]]);
    let clr_used = u32::from_le_bytes([dib[32], dib[33], dib[34], dib[35]]) as usize;
    let masks = if compression == 3 && header == 40 {
        12
    } else {
        0
    };
    let palette = if bit_count <= 8 {
        4 * if clr_used == 0 {
            1usize << bit_count
        } else {
            clr_used
        }
    } else {
        4 * clr_used
    };
    let offset = 14 + header + masks + palette;
    let size = 14 + dib.len();
    let mut v = Vec::with_capacity(size);
    v.extend_from_slice(b"BM");
    v.extend_from_slice(&(size as u32).to_le_bytes());
    v.extend_from_slice(&0u32.to_le_bytes());
    v.extend_from_slice(&(offset as u32).to_le_bytes());
    v.extend_from_slice(dib);
    v
}
