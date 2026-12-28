//! Module 5: text expansion. Keeps the last few characters typed in the
//! focused window (memory only, never logged or stored, D-017) and, when
//! they end with a trigger, replaces it after the key reaches the app.
//!
//! Characters come from `ToUnicodeEx` with flag 0x4 ("do not change keyboard
//! state", Windows 10 1607+), so dead keys on ABNT2/Italian layouts keep
//! working in the app. A dead-key composition (´ + a) is seen as its base
//! letter; triggers should use plain characters.

use std::time::{Duration, Instant};

use keywright_core::snippets::{self, Case, MAX_TRIGGER, Snippet, Vars};
use windows::Win32::Foundation::{HANDLE, HGLOBAL, HWND};
use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW, ToUnicodeEx,
};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use crate::{ExpansionOptions, Notice, send, winutil};

/// An expansion waiting to run once the trigger's last key was delivered.
pub struct Pending {
    pub snippet: Snippet,
    pub typed_len: usize,
    /// The trigger was typed capitalized or in capitals.
    pub case: Case,
}

pub struct LastExpansion {
    trigger: String,
    inserted_chars: usize,
    caret_left: usize,
    at: Instant,
}

pub struct Expander {
    pub opts: ExpansionOptions,
    buf: String,
    window: isize,
    window_ignored: bool,
    app: Option<String>,
    last: Option<LastExpansion>,
}

/// Physical modifier state the hook tracks.
#[derive(Clone, Copy, Default)]
pub struct Mods {
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub altgr: bool,
    pub win: bool,
}

impl Expander {
    pub fn new(opts: ExpansionOptions) -> Expander {
        Expander {
            opts,
            buf: String::new(),
            window: 0,
            window_ignored: false,
            app: None,
            last: None,
        }
    }

    pub fn reset(&mut self) {
        self.buf.clear();
        self.last = None;
    }

    fn check_window(&mut self) -> bool {
        // SAFETY: no arguments.
        let fg = unsafe { GetForegroundWindow() };
        let raw = winutil::to_raw(fg);
        if raw != self.window {
            self.window = raw;
            self.buf.clear();
            self.last = None;
            let exe = winutil::exe_of(fg).unwrap_or_default();
            // Never expand inside Keywright itself (the snippet editor would
            // expand the trigger being typed).
            self.window_ignored = exe == "keywright.exe"
                || self.opts.ignore_apps.contains(&exe)
                || keywright_core::settings::ALWAYS_IGNORED.contains(&exe.as_str());
            self.app = (!exe.is_empty()).then_some(exe);
        }
        !self.window_ignored
    }

    /// A physical Backspace right after an expansion: the undo to run (the
    /// key is then swallowed).
    pub fn backspace_undo(&mut self) -> Option<LastExpansion> {
        if !self.opts.enabled || !self.opts.undo_with_backspace {
            return None;
        }
        self.last
            .take()
            .filter(|l| l.at.elapsed() < Duration::from_secs(5))
    }

    /// Runs outside the hook: puts the trigger back.
    pub fn undo(&mut self, l: LastExpansion) {
        tap_right(l.caret_left);
        send::tap_vk(send::VK_BACK, l.inserted_chars);
        send::text(&l.trigger);
        self.buf.clear();
    }

    /// A key went down and reached the app. Returns a pending expansion.
    pub fn key_down(&mut self, sc: u16, mods: Mods) -> Option<Pending> {
        if !self.opts.enabled || self.opts.snippets.is_empty() {
            return None;
        }
        if !self.check_window() {
            return None;
        }
        // Navigation, Enter, Esc, Tab: a new context.
        let ext = sc & 0xE000 != 0;
        let code = (sc & 0xFF) as u8;
        if ext || matches!(code, 0x01 | 0x0F | 0x1C) {
            if !(ext && matches!(code, 0x1D | 0x38)) {
                self.reset();
            }
            return None;
        }
        if code == 0x0E {
            self.buf.pop();
            self.last = None;
            return None;
        }
        if (mods.ctrl && !mods.altgr) || (mods.alt && !mods.altgr) || mods.win {
            self.reset();
            return None;
        }
        let ch = to_char(sc, mods)?;
        self.last = None;
        self.buf.push(ch);
        if self.buf.chars().count() > MAX_TRIGGER {
            let cut = self.buf.char_indices().nth(1).map_or(0, |(i, _)| i);
            self.buf.drain(..cut);
        }
        let (s, case) = snippets::find_in(&self.opts.snippets, &self.buf, self.app.as_deref())?;
        let s = s.clone();
        let typed_len = s.trigger.chars().count();
        Some(Pending {
            snippet: s,
            typed_len,
            case,
        })
    }

    /// Runs after the hook returned (the trigger is now in the app).
    /// `shift`: the Shift keys held right now.
    pub fn perform(
        &mut self,
        p: Pending,
        shift: &[u16],
        notices: &crossbeam_channel::Sender<Notice>,
    ) {
        let vars = Vars {
            date: today(&self.opts.date_format),
            time: now_hm(),
            clipboard: if p.snippet.replace.contains("{{clipboard}}") {
                clipboard_soon()
            } else {
                String::new()
            },
        };
        let mut r = snippets::render(&p.snippet.replace, &vars);
        r.text = p.case.apply(&r.text);
        send::tap_vk(send::VK_BACK, p.typed_len);
        send::text(&r.text);
        if r.caret_left > 0 {
            // With Shift still down from the trigger the caret would select.
            for sc in shift {
                send::key(*sc, false);
            }
            send::tap_vk(send::VK_LEFT, r.caret_left);
            for sc in shift {
                send::key(*sc, true);
            }
        }
        self.buf.clear();
        self.last = Some(LastExpansion {
            trigger: p.snippet.trigger.clone(),
            inserted_chars: r.text.chars().filter(|c| *c != '\r').count(),
            caret_left: r.caret_left,
            at: Instant::now(),
        });
        let _ = notices.send(Notice::Expanded(p.snippet.trigger));
    }
}

fn tap_right(n: usize) {
    send::tap_vk(0x27, n);
}

fn to_char(sc: u16, mods: Mods) -> Option<char> {
    // SAFETY: plain queries; the state array and output buffer are locals.
    unsafe {
        let fg = GetForegroundWindow();
        let tid = GetWindowThreadProcessId(fg, None);
        let layout = GetKeyboardLayout(tid);
        let mut code = u32::from(sc & 0xFF);
        if sc & 0xE000 != 0 {
            code |= 0xE000;
        }
        let vk = MapVirtualKeyExW(code, MAPVK_VSC_TO_VK_EX, Some(layout));
        if vk == 0 {
            return None;
        }
        let mut state = [0u8; 256];
        let set = |s: &mut [u8; 256], vk: usize| s[vk] = 0x80;
        if mods.shift {
            set(&mut state, 0x10);
            set(&mut state, 0xA0);
        }
        if mods.altgr {
            set(&mut state, 0x11);
            set(&mut state, 0xA2);
            set(&mut state, 0x12);
            set(&mut state, 0xA5);
        }
        if GetKeyState(0x14) & 1 != 0 {
            state[0x14] = 0x01;
        }
        let mut out = [0u16; 8];
        let n = ToUnicodeEx(vk, code, &state, &mut out, 0x4, Some(layout));
        match n {
            1 => char::from_u32(u32::from(out[0])).filter(|c| !c.is_control()),
            n if n > 1 => String::from_utf16_lossy(&out[..n as usize]).chars().last(),
            _ => None, // dead key or nothing
        }
    }
}

fn today(format: &str) -> String {
    // SAFETY: no arguments.
    let t = unsafe { GetLocalTime() };
    snippets::format_date(format, t.wYear, t.wMonth, t.wDay)
}

fn now_hm() -> String {
    // SAFETY: no arguments.
    let t = unsafe { GetLocalTime() };
    format!("{:02}:{:02}", t.wHour, t.wMinute)
}

/// Text on the clipboard, unless the app that owns it takes too long to hand
/// it over: the keyboard waits for this thread.
fn clipboard_soon() -> String {
    let (tx, rx) = std::sync::mpsc::channel();
    let read = std::thread::Builder::new()
        .name("keywright-clip".into())
        .spawn(move || {
            let _ = tx.send(clipboard_text());
        });
    match read {
        Ok(_) => rx
            .recv_timeout(Duration::from_millis(200))
            .unwrap_or_default(),
        Err(_) => String::new(),
    }
}

/// Text on the clipboard, if any.
pub fn clipboard_text() -> String {
    // SAFETY: clipboard opened and closed here; the global memory is locked
    // only while copied.
    unsafe {
        if OpenClipboard(Some(HWND::default())).is_err() {
            return String::new();
        }
        let mut out = String::new();
        if let Ok(h) = GetClipboardData(u32::from(CF_UNICODETEXT.0)) {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g) as *const u16;
            if !p.is_null() {
                let mut len = 0;
                while *p.add(len) != 0 && len < 1 << 20 {
                    len += 1;
                }
                out = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
                let _ = GlobalUnlock(g);
            }
        }
        let _ = CloseClipboard();
        let _ = HANDLE::default();
        out
    }
}
