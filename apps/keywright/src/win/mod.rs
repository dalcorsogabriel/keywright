//! Windows shell around the core: app state, tray, hidden window, local
//! API, clipboard, audio, Everything, autostart.

pub mod app;
pub mod audio;
pub mod autostart;
pub mod clip;
pub mod console;
pub mod crash;
pub mod desk;
pub mod diag;
pub mod dpapi;
pub mod dragout;
pub mod everything;
pub mod hidden;
pub mod hotkeys;
pub mod http;
pub mod launch;
pub mod live;
pub mod net;
pub mod ocr;
pub mod pipe;
pub mod power;
pub mod probe;
pub mod pulse;
pub mod setup;
pub mod shell;
pub mod store;
pub mod system;
pub mod tasks;
pub mod tray;
pub mod update;
pub mod watching;

/// UTF-16, NUL-terminated.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Copies `s` into a fixed UTF-16 buffer, truncating and NUL-terminating.
pub fn fill(buf: &mut [u16], s: &str) {
    let n = buf.len().saturating_sub(1);
    let mut i = 0;
    for u in s.encode_utf16().take(n) {
        buf[i] = u;
        i += 1;
    }
    buf[i] = 0;
}
