//! A hidden top-level window on the UI thread. GPUI's message loop
//! dispatches its messages like any other window's; the procedure turns them
//! into [`Event`]s for the app task. It owns the tray callback, the
//! clipboard listener, power/session notifications and Everything replies.

use std::cell::RefCell;
use std::sync::OnceLock;

use futures::channel::mpsc::UnboundedSender;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, COPYDATASTRUCT, RemoveClipboardFormatListener,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, RegisterClassW, RegisterWindowMessageW, WINDOW_EX_STYLE,
    WM_APP, WM_CLIPBOARDUPDATE, WM_CONTEXTMENU, WM_COPYDATA, WM_HOTKEY, WM_LBUTTONUP,
    WM_POWERBROADCAST, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_WTSSESSION_CHANGE, WNDCLASSW,
    WS_OVERLAPPED,
};
use windows::core::{PCWSTR, w};

use super::app::Event;
use super::everything;
use super::tray::{self, MenuItem};

pub const WM_TRAY: u32 = WM_APP + 2;
const PBT_APMRESUMEAUTOMATIC: usize = 0x12;
const WTS_SESSION_UNLOCK: usize = 0x8;

static EVENTS: OnceLock<UnboundedSender<Event>> = OnceLock::new();

struct Menu {
    items: Vec<MenuItem>,
    actions: Vec<String>,
}

thread_local! {
    static MENU: RefCell<Menu> = const { RefCell::new(Menu { items: Vec::new(), actions: Vec::new() }) };
    static TASKBAR_CREATED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

fn emit(e: Event) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.unbounded_send(e);
    }
}

/// Replaces the tray menu. Item ids index into `actions` (1-based).
pub fn set_menu(items: Vec<MenuItem>, actions: Vec<String>) {
    MENU.with_borrow_mut(|m| *m = Menu { items, actions });
}

pub fn create(events: UnboundedSender<Event>) -> windows::core::Result<HWND> {
    let _ = EVENTS.set(events);
    // SAFETY: registering a class with a static window procedure and
    // creating a hidden, never-shown top-level window (message-only windows
    // do not receive the TaskbarCreated broadcast).
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = w!("KeywrightHiddenWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance.into(),
            lpszClassName: class,
            ..Default::default()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            class,
            w!("Keywright"),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        let _ = WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        Ok(hwnd)
    }
}

pub fn listen_clipboard(hwnd: HWND, on: bool) {
    // SAFETY: our own window.
    unsafe {
        if on {
            let _ = AddClipboardFormatListener(hwnd);
        } else {
            let _ = RemoveClipboardFormatListener(hwnd);
        }
    }
}

pub fn destroy(hwnd: HWND) {
    // SAFETY: our own window.
    unsafe {
        let _ = RemoveClipboardFormatListener(hwnd);
        let _ = WTSUnRegisterSessionNotification(hwnd);
        let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_TRAY => {
            match (lparam.0 & 0xffff) as u32 {
                WM_LBUTTONUP => emit(Event::Action("settings.open".into())),
                WM_RBUTTONUP | WM_CONTEXTMENU => {
                    // The menu runs a nested loop; the menu state is copied
                    // out first so nothing is borrowed meanwhile.
                    let items = MENU.with_borrow_mut(|m| std::mem::take(&mut m.items));
                    let chosen = tray::menu(hwnd, &items);
                    let action = MENU.with_borrow_mut(|m| {
                        if m.items.is_empty() {
                            m.items = items;
                        }
                        chosen.and_then(|id| m.actions.get(id as usize - 1).cloned())
                    });
                    if let Some(a) = action {
                        emit(Event::Action(a));
                    }
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_HOTKEY => {
            emit(Event::Hotkey(wparam.0 as i32));
            LRESULT(0)
        }
        WM_CLIPBOARDUPDATE => {
            emit(Event::ClipboardChanged);
            LRESULT(0)
        }
        WM_COPYDATA => {
            // SAFETY: for WM_COPYDATA lparam points to a COPYDATASTRUCT valid
            // during the call; the bytes are copied out.
            let cds = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
            if cds.dwData == everything::REPLY_ID && !cds.lpData.is_null() {
                let bytes = unsafe {
                    std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize)
                };
                emit(Event::SearchResults(everything::parse(bytes)));
                return LRESULT(1);
            }
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            // Windows switched between light and dark, or changed its accent.
            // SAFETY: lparam is null or a NUL-terminated string, valid
            // during the call.
            let look = lparam.0 != 0
                && unsafe { PCWSTR(lparam.0 as *const u16).to_string() }
                    .is_ok_and(|s| s == "ImmersiveColorSet");
            if look {
                emit(Event::LookChanged);
            }
            LRESULT(0)
        }
        WM_POWERBROADCAST if wparam.0 == PBT_APMRESUMEAUTOMATIC => {
            emit(Event::Resumed);
            LRESULT(1)
        }
        WM_WTSSESSION_CHANGE if wparam.0 == WTS_SESSION_UNLOCK => {
            emit(Event::Resumed);
            LRESULT(0)
        }
        _ => {
            let tc = TASKBAR_CREATED.get();
            if tc != 0 && msg == tc {
                emit(Event::TaskbarCreated);
                return LRESULT(0);
            }
            // SAFETY: default handling.
            unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
        }
    }
}
