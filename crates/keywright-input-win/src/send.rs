//! Injecting input with SendInput. Everything is tagged with
//! [`INJECTED_SIGNATURE`] so our own hook lets it through untouched.

use keywright_core::macros::Button;
use keywright_input::Key;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, KEYEVENTF_UNICODE,
    MOUSE_EVENT_FLAGS, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_HWHEEL, MOUSEEVENTF_LEFTDOWN,
    MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_MOVE,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_VIRTUALDESK, MOUSEEVENTF_WHEEL,
    MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT, SendInput, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

use crate::INJECTED_SIGNATURE;

fn key_input(sc: u16, down: bool) -> INPUT {
    let key = Key(sc);
    let mut flags = KEYEVENTF_SCANCODE;
    if key.is_extended() {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: u16::from(key.scancode()),
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INJECTED_SIGNATURE,
            },
        },
    }
}

fn vk_input(vk: u16, down: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if down {
                    KEYBD_EVENT_FLAGS(0)
                } else {
                    KEYEVENTF_KEYUP
                },
                time: 0,
                dwExtraInfo: INJECTED_SIGNATURE,
            },
        },
    }
}

fn unicode_input(unit: u16, down: bool) -> INPUT {
    let mut flags = KEYEVENTF_UNICODE;
    if !down {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INJECTED_SIGNATURE,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    if inputs.is_empty() {
        return;
    }
    // SAFETY: a valid slice of INPUT structures.
    unsafe {
        SendInput(inputs, std::mem::size_of::<INPUT>() as i32);
    }
}

/// Key events by scancode.
pub fn keys(keys: &[(Key, bool)]) {
    let v: Vec<INPUT> = keys.iter().map(|&(k, d)| key_input(k.0, d)).collect();
    send(&v);
}

pub fn key(sc: u16, down: bool) {
    send(&[key_input(sc, down)]);
}

/// A full press of a virtual key `n` times.
pub fn tap_vk(vk: u16, n: usize) {
    let mut v = Vec::with_capacity(n * 2);
    for _ in 0..n {
        v.push(vk_input(vk, true));
        v.push(vk_input(vk, false));
    }
    send(&v);
}

/// An unassigned virtual key (0xE8) pressed and released: stops a lone
/// Alt or Win release from opening a menu or Start after a gesture.
pub fn menu_mask() {
    tap_vk(0xE8, 1);
}

pub const VK_BACK: u16 = 0x08;
pub const VK_LEFT: u16 = 0x25;
const VK_RETURN: u16 = 0x0D;
const VK_TAB: u16 = 0x09;

/// Types text as Unicode, with Enter for new lines and Tab for tabs.
pub fn text(s: &str) {
    let mut v = Vec::with_capacity(s.len() * 2);
    for ch in s.chars() {
        match ch {
            '\n' => {
                v.push(vk_input(VK_RETURN, true));
                v.push(vk_input(VK_RETURN, false));
            }
            '\t' => {
                v.push(vk_input(VK_TAB, true));
                v.push(vk_input(VK_TAB, false));
            }
            '\r' => {}
            c => {
                let mut buf = [0u16; 2];
                for &u in c.encode_utf16(&mut buf).iter() {
                    v.push(unicode_input(u, true));
                    v.push(unicode_input(u, false));
                }
            }
        }
    }
    // Large texts go in chunks so the target app keeps up.
    for chunk in v.chunks(200) {
        send(chunk);
    }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, x: i32, y: i32, data: i32) -> INPUT {
    // Absolute coordinates are 0..65535 over the virtual desktop.
    // SAFETY: GetSystemMetrics has no preconditions.
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(2),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(2),
        )
    };
    let nx = ((x - vx) as i64 * 65535 / (vw - 1) as i64) as i32;
    let ny = ((y - vy) as i64 * 65535 / (vh - 1) as i64) as i32;
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx: nx,
                dy: ny,
                mouseData: data as u32,
                dwFlags: flags | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                time: 0,
                dwExtraInfo: INJECTED_SIGNATURE,
            },
        },
    }
}

pub fn move_to(x: i32, y: i32) {
    send(&[mouse(MOUSEEVENTF_MOVE, x, y, 0)]);
}

pub fn button(b: Button, down: bool, x: i32, y: i32) {
    let (flags, data) = button_flags(b, down);
    send(&[mouse(flags | MOUSEEVENTF_MOVE, x, y, data)]);
}

/// A button event where the cursor already is.
pub fn button_here(b: Button, down: bool) {
    let (flags, data) = button_flags(b, down);
    send(&[mouse(flags, 0, 0, data)]);
}

fn button_flags(b: Button, down: bool) -> (MOUSE_EVENT_FLAGS, i32) {
    match (b, down) {
        (Button::Left, true) => (MOUSEEVENTF_LEFTDOWN, 0),
        (Button::Left, false) => (MOUSEEVENTF_LEFTUP, 0),
        (Button::Right, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
        (Button::Right, false) => (MOUSEEVENTF_RIGHTUP, 0),
        (Button::Middle, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
        (Button::Middle, false) => (MOUSEEVENTF_MIDDLEUP, 0),
        (Button::X1, true) => (MOUSEEVENTF_XDOWN, 1),
        (Button::X1, false) => (MOUSEEVENTF_XUP, 1),
        (Button::X2, true) => (MOUSEEVENTF_XDOWN, 2),
        (Button::X2, false) => (MOUSEEVENTF_XUP, 2),
    }
}

pub fn wheel(delta: i32, horizontal: bool, x: i32, y: i32) {
    let flag = if horizontal {
        MOUSEEVENTF_HWHEEL
    } else {
        MOUSEEVENTF_WHEEL
    };
    send(&[mouse(flag, x, y, delta)]);
}

/// Ctrl+V by scancode (works on every layout).
pub fn paste() {
    keys(&[
        (keywright_input::keys::LCTRL, true),
        (Key::sc(0x2F), true),
        (Key::sc(0x2F), false),
        (keywright_input::keys::LCTRL, false),
    ]);
}

/// Ctrl+C by scancode.
pub fn copy() {
    keys(&[
        (keywright_input::keys::LCTRL, true),
        (Key::sc(0x2E), true),
        (Key::sc(0x2E), false),
        (keywright_input::keys::LCTRL, false),
    ]);
}

/// Waits (up to `max_ms`) until Shift, Ctrl, Alt and Win are all released,
/// so a synthetic shortcut is not mixed with keys the user still holds.
pub fn wait_modifiers_up(max_ms: u64) {
    use windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    let start = std::time::Instant::now();
    loop {
        // SAFETY: plain queries.
        let any = [0x10, 0x11, 0x12, 0x5B, 0x5C]
            .iter()
            .any(|vk| unsafe { GetAsyncKeyState(*vk) } as u16 & 0x8000 != 0);
        if !any || start.elapsed().as_millis() as u64 >= max_ms {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}
