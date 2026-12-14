//! The translucent rectangle that previews where a dragged window will
//! snap. A plain layered Win32 window owned by the input thread: cheap to
//! show and move from inside a gesture.

use keywright_core::zones::Rect;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{CreateSolidBrush, HBRUSH};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, HWND_TOPMOST, LWA_ALPHA, RegisterClassW, SW_HIDE,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetWindowPos, ShowWindow,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT,
    WS_POPUP,
};
use windows::core::w;

pub struct Overlay {
    hwnd: Option<HWND>,
    accent: u32,
    shown: Option<Rect>,
}

unsafe extern "system" fn proc_(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    // SAFETY: default handling.
    unsafe { DefWindowProcW(h, m, w, l) }
}

impl Overlay {
    pub fn new(accent: u32) -> Overlay {
        Overlay {
            hwnd: None,
            accent,
            shown: None,
        }
    }

    pub fn set_accent(&mut self, accent: u32) {
        if accent != self.accent {
            self.hide();
            self.hwnd = None; // recreated with the new brush on next show
            self.accent = accent;
        }
    }

    fn ensure(&mut self) -> Option<HWND> {
        if self.hwnd.is_none() {
            let (r, g, b) = (
                (self.accent >> 16) & 0xff,
                (self.accent >> 8) & 0xff,
                self.accent & 0xff,
            );
            let class = w!("KeywrightSnapOverlay");
            // SAFETY: a static class and a hidden popup owned by this thread.
            unsafe {
                let inst = GetModuleHandleW(None).ok()?;
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(proc_),
                    hInstance: inst.into(),
                    lpszClassName: class,
                    hbrBackground: HBRUSH(CreateSolidBrush(COLORREF(r | (g << 8) | (b << 16))).0),
                    ..Default::default()
                };
                RegisterClassW(&wc);
                let h = CreateWindowExW(
                    WS_EX_LAYERED
                        | WS_EX_TRANSPARENT
                        | WS_EX_TOOLWINDOW
                        | WS_EX_TOPMOST
                        | WS_EX_NOACTIVATE,
                    class,
                    w!(""),
                    WS_POPUP,
                    0,
                    0,
                    0,
                    0,
                    None,
                    None,
                    Some(inst.into()),
                    None,
                )
                .ok()?;
                let _ = SetLayeredWindowAttributes(h, COLORREF(0), 72, LWA_ALPHA);
                let pref = DWMWCP_ROUND;
                let _ = DwmSetWindowAttribute(
                    h,
                    DWMWA_WINDOW_CORNER_PREFERENCE,
                    &pref as *const _ as *const _,
                    std::mem::size_of_val(&pref) as u32,
                );
                self.hwnd = Some(h);
            }
        }
        self.hwnd
    }

    pub fn show(&mut self, r: Rect) {
        if self.shown == Some(r) {
            return;
        }
        if let Some(h) = self.ensure() {
            let r2 = r.inset(4);
            // SAFETY: our own window.
            unsafe {
                let _ = SetWindowPos(
                    h,
                    Some(HWND_TOPMOST),
                    r2.x,
                    r2.y,
                    r2.w,
                    r2.h,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
            self.shown = Some(r);
        }
    }

    pub fn hide(&mut self) {
        if let (Some(h), Some(_)) = (self.hwnd, self.shown.take()) {
            // SAFETY: our own window.
            unsafe {
                let _ = ShowWindow(h, SW_HIDE);
            }
        }
    }
}
