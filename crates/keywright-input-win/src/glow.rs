//! The light along the edges of the screen while Hyper is held. Four
//! layered windows that the mouse goes through, on a thread of their own so
//! drawing never holds up a key.

use keywright_core::glow::{pieces, pixels};
use keywright_core::zones::Rect;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, SIZE, WPARAM};
use windows::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION,
    CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, HGDIOBJ,
    SelectObject,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW,
    KillTimer, MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, RegisterClassW,
    SW_SHOWNOACTIVATE, SetTimer, ShowWindow, ULW_ALPHA, UpdateLayeredWindow, WM_APP, WM_QUIT,
    WM_TIMER, WM_USER, WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST,
    WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::w;

use crate::winutil;

const WM_LIGHT: u32 = WM_APP + 1;
const WM_COLOURS: u32 = WM_APP + 2;

/// A quick Hyper shortcut shows nothing.
const WAIT_MS: u32 = 130;
const STEP_MS: u32 = 15;
/// Steps from dark to full light.
const STEPS: i32 = 9;
/// Depth of the light at 100 % scale.
const DEPTH: i32 = 64;

/// The handle of the thread that shows the light. Dropping it ends it.
pub struct Glow {
    thread: u32,
    on: bool,
}

impl Glow {
    pub fn start(a: u32, b: u32) -> Option<Glow> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::Builder::new()
            .name("glow".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let mut msg = MSG::default();
                // SAFETY: creates the queue of this thread before its id is
                // given away.
                let id = unsafe {
                    let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
                    GetCurrentThreadId()
                };
                let _ = tx.send(id);
                run(a, b);
            })
            .ok()?;
        Some(Glow {
            thread: rx.recv().ok()?,
            on: false,
        })
    }

    fn post(&self, m: u32, a: usize, b: isize) {
        // SAFETY: a message to our own thread; fails harmlessly if it ended.
        unsafe {
            let _ = PostThreadMessageW(self.thread, m, WPARAM(a), LPARAM(b));
        }
    }

    pub fn colours(&self, a: u32, b: u32) {
        self.post(WM_COLOURS, a as usize, b as isize);
    }

    /// Hyper went down or up. Cheap: called for every key.
    pub fn set(&mut self, on: bool) {
        if on != self.on {
            self.on = on;
            self.post(WM_LIGHT, usize::from(on), 0);
        }
    }
}

impl Drop for Glow {
    fn drop(&mut self) {
        self.post(WM_QUIT, 0, 0);
    }
}

unsafe extern "system" fn proc_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: default handling.
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// One edge of the screen: a layered window with its picture.
struct Piece(HWND);

impl Piece {
    fn new(screen: Rect, r: Rect, depth: i32, a: u32, b: u32) -> Option<Piece> {
        if r.w <= 0 || r.h <= 0 {
            return None;
        }
        let class = w!("KeywrightGlow");
        // SAFETY: a static class; a hidden window owned by this thread; the
        // bitmap is `r.w * r.h` pixels of 32 bits, exactly what is copied in,
        // and every GDI object is released before returning.
        unsafe {
            let inst = GetModuleHandleW(None).ok()?;
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc_),
                hInstance: inst.into(),
                lpszClassName: class,
                ..Default::default()
            });
            let h = CreateWindowExW(
                WS_EX_LAYERED
                    | WS_EX_TRANSPARENT
                    | WS_EX_TOOLWINDOW
                    | WS_EX_TOPMOST
                    | WS_EX_NOACTIVATE,
                class,
                w!(""),
                WS_POPUP,
                r.x,
                r.y,
                r.w,
                r.h,
                None,
                None,
                Some(inst.into()),
                None,
            )
            .ok()?;
            let piece = Piece(h);
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: r.w,
                    biHeight: -r.h, // rows from the top
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB.0,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
            let data = pixels(screen, r, depth, a, b);
            std::ptr::copy_nonoverlapping(data.as_ptr(), bits.cast::<u32>(), data.len());
            let dc = CreateCompatibleDC(None);
            let old = SelectObject(dc, HGDIOBJ(bitmap.0));
            let ok = UpdateLayeredWindow(
                h,
                None,
                Some(&POINT { x: r.x, y: r.y }),
                Some(&SIZE { cx: r.w, cy: r.h }),
                Some(dc),
                Some(&POINT::default()),
                COLORREF(0),
                Some(&blend(0)),
                ULW_ALPHA,
            )
            .is_ok();
            SelectObject(dc, old);
            let _ = DeleteDC(dc);
            let _ = DeleteObject(HGDIOBJ(bitmap.0));
            if !ok {
                return None; // the window goes with `piece`
            }
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            Some(piece)
        }
    }

    fn light(&self, alpha: u8) {
        // SAFETY: our own window; only its overall alpha changes.
        unsafe {
            let _ = UpdateLayeredWindow(
                self.0,
                None,
                None,
                None,
                None,
                None,
                COLORREF(0),
                Some(&blend(alpha)),
                ULW_ALPHA,
            );
        }
    }
}

impl Drop for Piece {
    fn drop(&mut self) {
        // SAFETY: created by this thread.
        unsafe {
            let _ = DestroyWindow(self.0);
        }
    }
}

fn blend(alpha: u8) -> BLENDFUNCTION {
    BLENDFUNCTION {
        BlendOp: AC_SRC_OVER as u8,
        BlendFlags: 0,
        SourceConstantAlpha: alpha,
        AlphaFormat: AC_SRC_ALPHA as u8,
    }
}

/// The pieces for the screen in use; none over a full-screen app.
fn build(a: u32, b: u32) -> Vec<Piece> {
    let front = winutil::foreground();
    if front.is_some_and(winutil::is_fullscreen) {
        return Vec::new();
    }
    let screen = match front {
        Some(h) => winutil::monitor_of(h).0,
        None => {
            let mut p = POINT::default();
            // SAFETY: valid out pointer.
            unsafe {
                let _ = GetCursorPos(&mut p);
            }
            winutil::monitor_at(p.x, p.y)
        }
    };
    let depth = DEPTH * winutil::dpi_at(screen.x + screen.w / 2, screen.y + screen.h / 2) / 96;
    pieces(screen, depth)
        .into_iter()
        .filter_map(|r| Piece::new(screen, r, depth, a, b))
        .collect()
}

fn run(mut a: u32, mut b: u32) {
    let mut lit: Vec<Piece> = Vec::new();
    let mut on = false;
    let mut step = 0;
    let mut timer = 0usize;
    // One timer: first the wait, then the steps of the fade.
    let set = |timer: &mut usize, ms: u32| {
        // SAFETY: a thread timer; its id comes back to kill it.
        unsafe {
            if *timer != 0 {
                let _ = KillTimer(None, *timer);
            }
            *timer = if ms == 0 {
                0
            } else {
                SetTimer(None, 0, ms, None)
            };
        }
    };
    let mut msg = MSG::default();
    // SAFETY: standard message loop on this thread.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        match msg.message {
            WM_LIGHT => {
                on = msg.wParam.0 != 0;
                if on && lit.is_empty() {
                    set(&mut timer, WAIT_MS);
                } else if !on && lit.is_empty() {
                    set(&mut timer, 0);
                } else {
                    set(&mut timer, STEP_MS);
                }
            }
            WM_COLOURS => (a, b) = (msg.wParam.0 as u32, msg.lParam.0 as u32),
            WM_TIMER if msg.hwnd.0.is_null() && msg.wParam.0 == timer => {
                if on && lit.is_empty() {
                    lit = build(a, b);
                    step = 0;
                    set(&mut timer, if lit.is_empty() { 0 } else { STEP_MS });
                    continue;
                }
                step = (step + if on { 1 } else { -1 }).clamp(0, STEPS);
                let t = step as f32 / STEPS as f32;
                // Slows down as it arrives.
                let alpha = (1.0 - (1.0 - t) * (1.0 - t)) * 255.0;
                for p in &lit {
                    p.light(alpha as u8);
                }
                if step == 0 && !on {
                    lit.clear();
                    set(&mut timer, 0);
                } else if step == STEPS {
                    set(&mut timer, 0);
                }
            }
            // SAFETY: dispatching to the pieces' procedure.
            _ => unsafe {
                DispatchMessageW(&msg);
            },
        }
    }
}
