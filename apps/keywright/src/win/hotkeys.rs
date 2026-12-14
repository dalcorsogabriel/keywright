//! Shortcuts without Hyper (Ctrl/Alt/Win + key) are registered with Windows
//! (RegisterHotKey on the hidden window). A shortcut another app already
//! owns fails to register; the settings page shows which one.

use keywright_core::keyboard::Chord;
use keywright_input::Key;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    HOT_KEY_MODIFIERS, MAPVK_VSC_TO_VK_EX, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN,
    MapVirtualKeyW, RegisterHotKey, UnregisterHotKey,
};

const FIRST_ID: i32 = 0x4B00;

#[derive(Default)]
pub struct Hotkeys {
    ids: Vec<(i32, String)>,
}

impl Hotkeys {
    /// Replaces the registered shortcuts. Returns the ones that failed.
    pub fn set(&mut self, hwnd: HWND, global: &[(Chord, String)]) -> Vec<String> {
        self.clear(hwnd);
        let mut problems = Vec::new();
        for (i, (chord, action)) in global.iter().enumerate() {
            let id = FIRST_ID + i as i32;
            let Some(vk) = chord.key().and_then(vk_of) else {
                problems.push(format!(
                    "{}: this key cannot be a global shortcut",
                    chord.label()
                ));
                continue;
            };
            let mut mods = MOD_NOREPEAT;
            if chord.ctrl {
                mods |= MOD_CONTROL;
            }
            if chord.alt {
                mods |= MOD_ALT;
            }
            if chord.shift {
                mods |= MOD_SHIFT;
            }
            if chord.win {
                mods |= MOD_WIN;
            }
            if register(hwnd, id, mods, vk) {
                self.ids.push((id, action.clone()));
            } else {
                problems.push(format!(
                    "{}: already used by Windows or another app",
                    chord.label()
                ));
            }
        }
        problems
    }

    pub fn action(&self, id: i32) -> Option<&str> {
        self.ids
            .iter()
            .find(|(i, _)| *i == id)
            .map(|(_, a)| a.as_str())
    }

    pub fn clear(&mut self, hwnd: HWND) {
        for (id, _) in self.ids.drain(..) {
            // SAFETY: ids we registered on our own window.
            unsafe {
                let _ = UnregisterHotKey(Some(hwnd), id);
            }
        }
    }
}

fn register(hwnd: HWND, id: i32, mods: HOT_KEY_MODIFIERS, vk: u32) -> bool {
    // SAFETY: our own window.
    unsafe { RegisterHotKey(Some(hwnd), id, mods, vk) }.is_ok()
}

/// Virtual-key code of a key (by scancode, so it follows the layout).
fn vk_of(key: Key) -> Option<u32> {
    let mut code = u32::from(key.0 & 0xFF);
    if key.0 & 0xE000 != 0 {
        code |= 0xE000;
    }
    // Keys whose scancode does not map cleanly.
    match key.0 {
        0xE037 => return Some(0x2C),        // Print Screen
        0x45 | 0xE045 => return Some(0x90), // Num Lock
        _ => {}
    }
    // SAFETY: plain query.
    let vk = unsafe { MapVirtualKeyW(code, MAPVK_VSC_TO_VK_EX) };
    (vk != 0).then_some(vk)
}
