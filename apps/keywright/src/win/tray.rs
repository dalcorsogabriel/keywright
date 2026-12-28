//! Notification-area icon, tooltip, balloons and the context menu.

use keywright_core::i18n::Strings;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_ERROR, NIIF_INFO, NIIF_NOSOUND, NIM_ADD,
    NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIcon, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    GetSystemMetrics, HICON, HMENU, MF_CHECKED, MF_GRAYED, MF_POPUP, MF_SEPARATOR, MF_STRING,
    PostMessageW, SM_CXSMICON, SetForegroundWindow, TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu,
    WM_NULL,
};
use windows::core::PCWSTR;

use super::{fill, wide};

const ICON_ID: u32 = 1;

pub struct Tray {
    hwnd: HWND,
    callback_msg: u32,
    icons: [HICON; 2], // [running, paused]
    added: bool,
}

/// One entry of the tray menu.
#[derive(Clone)]
pub enum MenuItem {
    Header(String),
    Separator,
    Item {
        id: u32,
        text: String,
        checked: bool,
    },
    Submenu {
        text: String,
        items: Vec<MenuItem>,
    },
}

pub enum Balloon {
    Info,
    Error,
}

impl Tray {
    pub fn new(hwnd: HWND, callback_msg: u32) -> Tray {
        // SAFETY: GetSystemMetrics has no preconditions.
        let size = unsafe { GetSystemMetrics(SM_CXSMICON) }.clamp(16, 64) as u32;
        Tray {
            hwnd,
            callback_msg,
            icons: [make_icon(size, false), make_icon(size, true)],
            added: false,
        }
    }

    fn data(&self) -> NOTIFYICONDATAW {
        NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: ICON_ID,
            ..Default::default()
        }
    }

    /// Adds the icon (again, after Explorer restarts) with the given state.
    pub fn show(&mut self, paused: bool, s: &Strings) {
        let mut d = self.data();
        d.uFlags = NIF_ICON | NIF_TIP | NIF_MESSAGE;
        d.uCallbackMessage = self.callback_msg;
        d.hIcon = self.icons[paused as usize];
        fill(
            &mut d.szTip,
            if paused { s.tip_paused } else { s.tip_running },
        );
        // SAFETY: `d` is fully initialised and sized.
        self.added = unsafe { Shell_NotifyIconW(NIM_ADD, &d) }.as_bool();
        if !self.added {
            self.update(paused, s);
        }
    }

    pub fn update(&mut self, paused: bool, s: &Strings) {
        let mut d = self.data();
        d.uFlags = NIF_ICON | NIF_TIP;
        d.hIcon = self.icons[paused as usize];
        fill(
            &mut d.szTip,
            if paused { s.tip_paused } else { s.tip_running },
        );
        // SAFETY: as above.
        self.added |= unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) }.as_bool();
    }

    /// Removes the icon now (quitting); Drop would do it too.
    pub fn remove(&mut self) {
        if self.added {
            let d = self.data();
            // SAFETY: removing our own icon.
            unsafe {
                let _ = Shell_NotifyIconW(NIM_DELETE, &d);
            }
            self.added = false;
        }
    }

    pub fn balloon(&self, kind: Balloon, title: &str, text: &str) {
        let mut d = self.data();
        d.uFlags = NIF_INFO;
        fill(&mut d.szInfoTitle, title);
        fill(&mut d.szInfo, text);
        d.dwInfoFlags = match kind {
            Balloon::Info => NIIF_INFO | NIIF_NOSOUND,
            Balloon::Error => NIIF_ERROR,
        };
        // SAFETY: as above.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_MODIFY, &d);
        }
    }
}

/// Shows the menu at the cursor and returns the chosen id. A free
/// function: the menu runs a nested message loop, so callers must not hold
/// app state borrowed while it is open.
pub fn menu(hwnd: HWND, items: &[MenuItem]) -> Option<u32> {
    // SAFETY: menu created, used and destroyed here (DestroyMenu also
    // destroys submenus); strings outlive the calls.
    unsafe {
        let menu = build(items)?;
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // Required so the menu closes when the user clicks elsewhere.
        let _ = SetForegroundWindow(hwnd);
        let id = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            None,
            hwnd,
            None,
        );
        // Without it the next menu can close by itself (documented quirk).
        let _ = PostMessageW(Some(hwnd), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        (id.0 > 0).then_some(id.0 as u32)
    }
}

/// # Safety
/// The caller owns (and destroys) the returned menu.
unsafe fn build(items: &[MenuItem]) -> Option<HMENU> {
    // SAFETY: see the function's contract.
    unsafe {
        let menu = CreatePopupMenu().ok()?;
        for item in items {
            match item {
                MenuItem::Submenu { text, items } => {
                    if let Some(sub) = build(items) {
                        let w = wide(text);
                        let _ = AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(w.as_ptr()));
                    }
                }
                MenuItem::Header(t) => {
                    let w = wide(t);
                    let _ = AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, PCWSTR(w.as_ptr()));
                }
                MenuItem::Separator => {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                }
                MenuItem::Item { id, text, checked } => {
                    let w = wide(text);
                    let flags = if *checked {
                        MF_STRING | MF_CHECKED
                    } else {
                        MF_STRING
                    };
                    let _ = AppendMenuW(menu, flags, *id as usize, PCWSTR(w.as_ptr()));
                }
            }
        }
        Some(menu)
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let d = self.data();
        // SAFETY: removing our own icon and destroying icons we created.
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &d);
            for i in self.icons {
                let _ = DestroyIcon(i);
            }
        }
    }
}

fn make_icon(size: u32, paused: bool) -> HICON {
    let bgra = keywright_core::icon::render(size, paused);
    // AND mask all zero: the alpha channel of the 32-bit image decides.
    // Mask rows are padded to 16-bit boundaries.
    let row = size.div_ceil(16) * 2;
    let mask = vec![0u8; (row * size) as usize];
    // SAFETY: buffers match the declared size and bit depth.
    unsafe {
        CreateIcon(
            None,
            size as i32,
            size as i32,
            1,
            32,
            mask.as_ptr(),
            bgra.as_ptr(),
        )
        .unwrap_or_default()
    }
}
