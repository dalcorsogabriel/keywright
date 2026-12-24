//! "Copy text from the screen": freezes a picture of the screen, lets the
//! user drag over an area and reads the text in it with the recogniser that
//! comes with Windows. The picture lives in memory for as long as that
//! takes; it is never written anywhere or sent anywhere.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering};

use keywright_core::ocr;
use keywright_core::zones::Rect;
use keywright_input_win::winutil;
use windows::Globalization::Language;
use windows::Graphics::Imaging::{BitmapPixelFormat, SoftwareBitmap};
use windows::Media::Ocr::OcrEngine;
use windows::Storage::Streams::DataWriter;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BeginPaint, BitBlt, CAPTUREBLT, CreateCompatibleBitmap,
    CreateCompatibleDC, CreateSolidBrush, DIB_RGB_COLORS, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, FrameRect, GetDC, GetDIBits,
    HDC, InvalidateRect, PAINTSTRUCT, ROP_CODE, ReleaseDC, SRCCOPY, SelectObject, SetBkMode,
    SetTextColor, StretchDIBits, TRANSPARENT,
};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetSystemMetrics, IDC_CROSS, LoadCursorW, MSG, PostQuitMessage, RegisterClassW,
    SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN, SW_SHOWNA,
    ShowWindow, TranslateMessage, WM_ACTIVATE, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_PAINT, WM_RBUTTONDOWN, WNDCLASSW, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::w;

/// Smaller selections are taken for a click by mistake.
const MIN_SIDE: i32 = 6;

/// A picture of part of the screen: 32-bit BGRA rows, top to bottom.
struct Shot {
    area: Rect,
    px: Vec<u32>,
}

fn dib_header(w: i32, h: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top to bottom
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    }
}

fn virtual_screen() -> Rect {
    // SAFETY: plain queries.
    unsafe {
        Rect::new(
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN),
            GetSystemMetrics(SM_CYVIRTUALSCREEN),
        )
    }
}

fn shoot(area: Rect) -> Option<Shot> {
    if area.w <= 0 || area.h <= 0 {
        return None;
    }
    let mut px = vec![0u32; area.w as usize * area.h as usize];
    // SAFETY: every GDI object made here is released here; the pixel buffer
    // has exactly the size the header describes.
    unsafe {
        let screen = GetDC(None);
        let mem = CreateCompatibleDC(Some(screen));
        let bmp = CreateCompatibleBitmap(screen, area.w, area.h);
        let old = SelectObject(mem, bmp.into());
        let copied = BitBlt(
            mem,
            0,
            0,
            area.w,
            area.h,
            Some(screen),
            area.x,
            area.y,
            ROP_CODE(SRCCOPY.0 | CAPTUREBLT.0),
        )
        .is_ok();
        SelectObject(mem, old);
        let mut info = dib_header(area.w, area.h);
        let lines = GetDIBits(
            mem,
            bmp,
            0,
            area.h as u32,
            Some(px.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        );
        let _ = DeleteObject(bmp.into());
        let _ = DeleteDC(mem);
        ReleaseDC(None, screen);
        (copied && lines == area.h).then_some(Shot { area, px })
    }
}

impl Shot {
    fn crop(&self, r: Rect) -> Shot {
        let mut px = Vec::with_capacity(r.w as usize * r.h as usize);
        for y in r.y..r.bottom() {
            let row = (y - self.area.y) as usize * self.area.w as usize;
            let from = row + (r.x - self.area.x) as usize;
            px.extend_from_slice(&self.px[from..from + r.w as usize]);
        }
        Shot { area: r, px }
    }
}

struct Select {
    shot: Shot,
    dim: Vec<u32>,
    from: Option<(i32, i32)>,
    to: (i32, i32),
    /// In window coordinates.
    picked: Option<Rect>,
    hint: Vec<u16>,
    accent: u32,
}

impl Select {
    fn rect(&self) -> Option<Rect> {
        let (x, y) = self.from?;
        let (a, b) = self.to;
        Some(Rect::new(x.min(a), y.min(b), (x - a).abs(), (y - b).abs()))
    }
}

thread_local! {
    static SELECT: RefCell<Option<Select>> = const { RefCell::new(None) };
}

/// Copies `part` of a `w`-wide picture to `to`. Starting the buffer at the
/// first wanted row keeps clear of GDI's rules for source rows of top-down
/// bitmaps.
fn blit(dc: HDC, px: &[u32], w: i32, part: Rect, to: (i32, i32)) {
    let from = part.y as usize * w as usize;
    let rows = &px[from..from + part.h as usize * w as usize];
    let info = dib_header(w, part.h);
    // SAFETY: `rows` holds exactly the rows the header describes.
    unsafe {
        StretchDIBits(
            dc,
            to.0,
            to.1,
            part.w,
            part.h,
            part.x,
            0,
            part.w,
            part.h,
            Some(rows.as_ptr().cast()),
            &info,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
    }
}

fn intersect(a: Rect, b: Rect) -> Option<Rect> {
    let (x, y) = (a.x.max(b.x), a.y.max(b.y));
    let (w, h) = (a.right().min(b.right()) - x, a.bottom().min(b.bottom()) - y);
    (w > 0 && h > 0).then(|| Rect::new(x, y, w, h))
}

fn paint(h: HWND) {
    // SAFETY: standard paint cycle; all drawing goes to a back buffer the
    // size of the area to repaint, so nothing flickers. Every object made
    // here is released here.
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h, &mut ps);
        let dirty = winutil::rect(ps.rcPaint);
        if dirty.w > 0 && dirty.h > 0 {
            SELECT.with_borrow(|s| {
                let Some(s) = s else { return };
                let w = s.shot.area.w;
                let all = Rect::new(0, 0, w, s.shot.area.h);
                let mem = CreateCompatibleDC(Some(dc));
                let bmp = CreateCompatibleBitmap(dc, dirty.w, dirty.h);
                let old = SelectObject(mem, bmp.into());
                if let Some(p) = intersect(all, dirty) {
                    blit(mem, &s.dim, w, p, (p.x - dirty.x, p.y - dirty.y));
                }
                if let Some(sel) = s.rect() {
                    if let Some(p) = intersect(sel, dirty).and_then(|p| intersect(p, all)) {
                        blit(mem, &s.shot.px, w, p, (p.x - dirty.x, p.y - dirty.y));
                    }
                    let c = s.accent;
                    let brush = CreateSolidBrush(COLORREF(
                        (c >> 16) & 0xff | c & 0xff00 | (c & 0xff) << 16,
                    ));
                    for i in 0..2 {
                        let r = RECT {
                            left: sel.x - dirty.x - i,
                            top: sel.y - dirty.y - i,
                            right: sel.right() - dirty.x + i,
                            bottom: sel.bottom() - dirty.y + i,
                        };
                        FrameRect(mem, &r, brush);
                    }
                    let _ = DeleteObject(brush.into());
                } else {
                    draw_hint(mem, s, dirty);
                }
                let _ = BitBlt(
                    dc,
                    dirty.x,
                    dirty.y,
                    dirty.w,
                    dirty.h,
                    Some(mem),
                    0,
                    0,
                    SRCCOPY,
                );
                SelectObject(mem, old);
                let _ = DeleteObject(bmp.into());
                let _ = DeleteDC(mem);
            });
        }
        let _ = EndPaint(h, &ps);
    }
}

/// Instructions at the top of the screen the pointer is on.
unsafe fn draw_hint(mem: HDC, s: &Select, dirty: Rect) {
    use windows::Win32::Graphics::Gdi::{
        CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, CreateFontW, DEFAULT_CHARSET, FW_SEMIBOLD,
        OUT_DEFAULT_PRECIS,
    };
    // SAFETY: drawing into our own back buffer; objects are released here.
    unsafe {
        let scale = GetDpiForSystem() as i32;
        let px = |v: i32| v * scale / 96;
        let (sx, sy) = winutil::cursor_pos().unwrap_or_default();
        let work = winutil::work_area_at(sx, sy);
        let (w, h) = (px(520), px(40));
        let left = work.x - s.shot.area.x + (work.w - w) / 2 - dirty.x;
        let top = work.y - s.shot.area.y + px(24) - dirty.y;
        let mut r = RECT {
            left,
            top,
            right: left + w,
            bottom: top + h,
        };
        let back = CreateSolidBrush(COLORREF(0x0020_2020));
        FillRect(mem, &r, back);
        let _ = DeleteObject(back.into());
        let font = CreateFontW(
            -px(15),
            0,
            0,
            0,
            FW_SEMIBOLD.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS,
            CLIP_DEFAULT_PRECIS,
            CLEARTYPE_QUALITY,
            0,
            w!("Segoe UI"),
        );
        let old = SelectObject(mem, font.into());
        SetBkMode(mem, TRANSPARENT);
        SetTextColor(mem, COLORREF(0x00FF_FFFF));
        let mut text = s.hint.clone();
        DrawTextW(
            mem,
            &mut text,
            &mut r,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
        );
        SelectObject(mem, old);
        let _ = DeleteObject(font.into());
    }
}

/// Repaints a rectangle and its border.
fn dirty(h: HWND, r: Rect) {
    let r = RECT {
        left: r.x - 3,
        top: r.y - 3,
        right: r.right() + 3,
        bottom: r.bottom() + 3,
    };
    // SAFETY: our own window.
    unsafe {
        let _ = InvalidateRect(Some(h), Some(&r), false);
    }
}

fn point(l: LPARAM) -> (i32, i32) {
    (
        i32::from(l.0 as u16 as i16),
        i32::from((l.0 >> 16) as u16 as i16),
    )
}

unsafe extern "system" fn select_proc(h: HWND, m: u32, wp: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: calls on our own window from its own thread.
    unsafe {
        match m {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                paint(h);
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                SetCapture(h);
                SELECT.with_borrow_mut(|s| {
                    if let Some(s) = s {
                        s.from = Some(point(l));
                        s.to = point(l);
                    }
                });
                // The instructions go away.
                let _ = InvalidateRect(Some(h), None, false);
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                let change = SELECT.with_borrow_mut(|s| {
                    let s = s.as_mut()?;
                    let old = s.rect()?;
                    s.to = point(l);
                    Some((old, s.rect()?))
                });
                if let Some((old, new)) = change {
                    dirty(h, old);
                    dirty(h, new);
                }
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                let _ = ReleaseCapture();
                let done = SELECT.with_borrow_mut(|s| {
                    let Some(s) = s else { return true };
                    let all = Rect::new(0, 0, s.shot.area.w, s.shot.area.h);
                    s.picked = s
                        .rect()
                        .filter(|r| r.w >= MIN_SIDE && r.h >= MIN_SIDE)
                        .and_then(|r| intersect(r, all));
                    if s.picked.is_none() {
                        s.from = None; // a stray click: try again
                    }
                    s.picked.is_some()
                });
                if done {
                    PostQuitMessage(0);
                } else {
                    let _ = InvalidateRect(Some(h), None, false);
                }
                return LRESULT(0);
            }
            WM_RBUTTONDOWN => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            WM_KEYDOWN if wp.0 == 0x1B => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            // Another window took over (Alt+Tab, a notification).
            WM_ACTIVATE if wp.0 as u16 == 0 => PostQuitMessage(0),
            _ => {}
        }
        DefWindowProcW(h, m, wp, l)
    }
}

/// Shows the frozen screen and waits for a selection. `None` = cancelled.
fn select(hint: &str, accent: u32) -> Option<Shot> {
    let shot = shoot(virtual_screen())?;
    let area = shot.area;
    // Half brightness for everything outside the selection.
    let dim = shot.px.iter().map(|p| (p >> 1) & 0x007F_7F7F).collect();
    SELECT.set(Some(Select {
        shot,
        dim,
        from: None,
        to: (0, 0),
        picked: None,
        hint: hint.encode_utf16().collect(),
        accent,
    }));
    let class = w!("KeywrightScreenSelect");
    // SAFETY: a static class, a window owned by this thread and its message
    // loop, which ends with PostQuitMessage above.
    unsafe {
        let inst = GetModuleHandleW(None).ok()?;
        let wc = WNDCLASSW {
            lpfnWndProc: Some(select_proc),
            hInstance: inst.into(),
            lpszClassName: class,
            hCursor: LoadCursorW(None, IDC_CROSS).unwrap_or_default(),
            ..Default::default()
        };
        RegisterClassW(&wc);
        let h = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
            class,
            w!("Keywright: select text"),
            WS_POPUP,
            area.x,
            area.y,
            area.w,
            area.h,
            None,
            None,
            Some(inst.into()),
            None,
        )
        .ok()?;
        let _ = ShowWindow(h, SW_SHOWNA);
        winutil::force_foreground(h);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = DestroyWindow(h);
    }
    let s = SELECT.take()?;
    let r = s.picked?;
    Some(s.shot.crop(Rect::new(r.x + area.x, r.y + area.y, r.w, r.h)))
}

/// Why there is no text.
#[derive(Debug)]
pub enum Failed {
    /// Windows has no recognition language installed.
    NoLanguage,
    Other(String),
}

/// Languages Windows can read, as (tag, name).
pub fn languages() -> Vec<(String, String)> {
    let read = || -> windows::core::Result<Vec<(String, String)>> {
        let mut out = Vec::new();
        for l in OcrEngine::AvailableRecognizerLanguages()? {
            out.push((l.LanguageTag()?.to_string(), l.NativeName()?.to_string()));
        }
        Ok(out)
    };
    read().unwrap_or_default()
}

fn engine(language: &str) -> Option<OcrEngine> {
    let by_tag = |tag: &str| {
        Language::CreateLanguage(&tag.into())
            .and_then(|l| OcrEngine::TryCreateFromLanguage(&l))
            .ok()
    };
    (language != "auto")
        .then(|| by_tag(language))
        .flatten()
        .or_else(|| OcrEngine::TryCreateFromUserProfileLanguages().ok())
        .or_else(|| by_tag(&languages().first()?.0))
}

fn recognise(shot: &Shot, language: &str, keep_lines: bool) -> Result<String, Failed> {
    let (w, h) = (shot.area.w as u32, shot.area.h as u32);
    let bytes: Vec<u8> = shot
        .px
        .iter()
        .flat_map(|p| (p | 0xFF00_0000).to_le_bytes())
        .collect();
    let img = image::RgbaImage::from_raw(w, h, bytes)
        .ok_or_else(|| Failed::Other("bad image size".into()))?;
    recognise_image(img, language, keep_lines)
}

/// The text of a stored picture (PNG). Waits for Windows' recogniser: call
/// it from a thread of its own.
pub fn read_picture(png: &[u8], language: &str) -> Result<String, Failed> {
    init_thread();
    let img = image::load_from_memory_with_format(png, image::ImageFormat::Png)
        .map_err(|e| Failed::Other(e.to_string()))?;
    let mut img = img.into_rgba8();
    // Windows wants blue first, and see-through parts on a page: white.
    for p in img.pixels_mut() {
        let [r, g, b, a] = p.0.map(u32::from);
        let on_white = |c: u32| ((c * a + 255 * (255 - a)) / 255) as u8;
        p.0 = [on_white(b), on_white(g), on_white(r), 255];
    }
    recognise_image(img, language, true)
}

/// COM for a thread that reads text; the recogniser wants no message loop,
/// so the multithreaded apartment.
fn init_thread() {
    // SAFETY: once per thread, which ends with its work.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

/// `img` holds its pixels blue first (BGRA).
fn recognise_image(
    img: image::RgbaImage,
    language: &str,
    keep_lines: bool,
) -> Result<String, Failed> {
    use image::imageops::{FilterType, resize};
    let other = |e: windows::core::Error| Failed::Other(e.message());
    let engine = engine(language).ok_or(Failed::NoLanguage)?;
    let max = OcrEngine::MaxImageDimension().map_err(other)?;
    let (w, h) = img.dimensions();
    let k = ocr::scale(w as i32, h as i32, max);
    let side = |v: u32| ((v as f32 * k) as u32).clamp(1, max);
    // The engine needs some room around small text.
    let img = if k == 1.0 {
        img
    } else {
        resize(&img, side(w), side(h), FilterType::CatmullRom)
    };
    let (w, h) = img.dimensions();
    let writer = DataWriter::new().map_err(other)?;
    writer.WriteBytes(img.as_raw()).map_err(other)?;
    let buffer = writer.DetachBuffer().map_err(other)?;
    let bitmap =
        SoftwareBitmap::CreateCopyFromBuffer(&buffer, BitmapPixelFormat::Bgra8, w as i32, h as i32)
            .map_err(other)?;
    let result = engine
        .RecognizeAsync(&bitmap)
        .and_then(|r| r.join())
        .map_err(other)?;
    let mut lines = Vec::new();
    for l in result.Lines().map_err(other)? {
        lines.push(l.Text().map_err(other)?.to_string());
    }
    Ok(ocr::join(&lines, keep_lines))
}

static BUSY: AtomicBool = AtomicBool::new(false);

pub struct Options {
    /// Read this area instead of asking for one.
    pub area: Option<Rect>,
    pub language: String,
    pub keep_lines: bool,
    pub hint: &'static str,
    pub accent: u32,
}

/// Asks for an area and reads it, on a thread of its own. `done` gets
/// `Ok(None)` when the user cancelled. Does nothing while a selection is
/// already on screen.
pub fn start(o: Options, done: impl FnOnce(Result<Option<String>, Failed>) + Send + 'static) {
    if BUSY.swap(true, Ordering::SeqCst) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("keywright-screen-text".into())
        .spawn(move || {
            init_thread();
            let shot = match o.area {
                Some(r) => shoot(r),
                None => select(o.hint, o.accent),
            };
            BUSY.store(false, Ordering::SeqCst);
            done(match shot {
                Some(s) => recognise(&s, &o.language, o.keep_lines).map(Some),
                None => Ok(None),
            });
        });
    if spawned.is_err() {
        BUSY.store(false, Ordering::SeqCst);
    }
}
