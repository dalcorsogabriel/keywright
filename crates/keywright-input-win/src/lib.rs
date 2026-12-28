//! Windows layer of Keywright's input (DECISIONS.md D-004).
//!
//! One dedicated thread installs `WH_KEYBOARD_LL` and `WH_MOUSE_LL`, runs
//! its own message loop and routes every physical event through:
//! macro player abort → keyboard engine (module 1) → macro recorder
//! (module 2, only while a recording the user started is running) → window
//! gestures (module 3) → text expansion (module 5).
//! Hook callbacks do O(1) work; slow work is posted back to the same
//! thread's loop or to the app over a channel.
//!
//! On other platforms this is a stub so the workspace builds on Linux CI.

#[cfg(not(windows))]
use crossbeam_channel::Sender;
use keywright_core::accents::AccentKey;
use keywright_core::macros::{Button, Macro, Step};
use keywright_core::snippets::Snippet;
use keywright_input::Keymap;

/// Marker stored in `dwExtraInfo` of every event Keywright injects, so the hook
/// recognizes and ignores its own output ("KWRT" in ASCII).
pub const INJECTED_SIGNATURE: usize = 0x4B57_5254;

/// Messages from the input thread to the app.
#[derive(Debug, Clone, PartialEq)]
pub enum Notice {
    /// The hooks are installed and the engine is running.
    Ready,
    /// A binding asked for an action (e.g. `"palette.open"`).
    Command(String),
    /// Windows had stopped calling the hooks; they are in again.
    Revived,
    /// The pause state changed.
    Paused(bool),
    /// Slowest hook callback since the previous report, in microseconds.
    HookLatency { max_us: u64, events: u64 },
    /// Something failed; the text is meant for the log.
    Error(String),
    /// A recording started (true) or stopped (false).
    Recording(bool),
    /// A finished recording, already simplified.
    Recorded(Vec<Step>),
    /// Playback ended; `aborted` when stopped with Esc×3.
    PlaybackDone { aborted: bool },
    /// A window gesture was refused (elevated window, D-005). Text: exe name.
    WindowDenied(String),
    /// A snippet expanded (trigger only; never the typed text).
    Expanded(String),
    /// A shortcut pressed while the settings window was recording one,
    /// e.g. `"hyper+shift+v"` or `"ctrl+alt+k"`. `"esc"` alone cancels.
    Captured(String),
    /// Hyper has been held alone for a moment (true) or was released (false):
    /// show or hide the shortcut sheet.
    HyperHeld(bool),
    /// The focused app changed (lower-case exe name).
    Foreground(Option<String>),
    /// Modifier + wheel asked to change the volume by this many notches.
    Volume(i32),
    /// The ring button was held: show the mouse ring around this point.
    RingOpen { x: i32, y: i32 },
    /// The pointer moved into another slice of the ring.
    RingHover(Option<usize>),
    /// The ring button was released over a slice (`None` = cancelled).
    RingPick(Option<usize>),
    /// A macro stopped because this window never appeared.
    WaitExpired(String),
}

/// Options for the mouse ring.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RingOptions {
    /// The button to hold; `None` = off.
    pub button: Option<Button>,
    pub hold_ms: u32,
    /// How many actions the ring has.
    pub items: usize,
    /// Radius of the middle that cancels, in screen pixels.
    pub dead_zone: i32,
}

/// Options for window gestures, built from `settings.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct WindowOptions {
    pub enabled: bool,
    pub use_alt: bool,
    pub use_win: bool,
    pub click_through: bool,
    pub edge_snap: bool,
    pub snap_distance: i32,
    pub magnet: bool,
    pub magnet_windows: bool,
    pub magnet_distance: i32,
    pub zones: String,
    pub zone_gap: i32,
    pub transparency_step: u8,
    /// "topmost", "maximize", "minimize", "lower", "close", "center", "none".
    pub middle_action: String,
    /// "opacity", "volume", "none".
    pub wheel_action: String,
    pub double_click_maximize: bool,
    pub skip_fullscreen: bool,
    pub topmost_border: bool,
    pub exclude: Vec<String>,
    /// Overlay colour, 0xRRGGBB.
    pub accent: u32,
}

impl Default for WindowOptions {
    fn default() -> Self {
        WindowOptions {
            enabled: true,
            use_alt: true,
            use_win: false,
            click_through: true,
            edge_snap: true,
            snap_distance: 24,
            magnet: true,
            magnet_windows: true,
            magnet_distance: 18,
            zones: "halves".into(),
            zone_gap: 0,
            transparency_step: 8,
            middle_action: "topmost".into(),
            wheel_action: "opacity".into(),
            double_click_maximize: true,
            skip_fullscreen: true,
            topmost_border: true,
            exclude: Vec::new(),
            accent: 0x2B5FE3,
        }
    }
}

/// Options for text expansion.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExpansionOptions {
    pub enabled: bool,
    pub snippets: Vec<Snippet>,
    pub ignore_apps: Vec<String>,
    pub undo_with_backspace: bool,
    pub date_format: String,
}

/// Requests from the app to the input thread.
#[derive(Debug)]
pub enum Request {
    SetKeymap(Keymap),
    SetPaused(bool),
    SetWindows(WindowOptions),
    SetExpansion(ExpansionOptions),
    /// Re-install the hooks and release held keys (after sleep, unlock...).
    Reinstall,
    /// Report and reset the latency counters.
    ReportLatency,
    StartRecording {
        record_moves: bool,
        max_seconds: u32,
    },
    StopRecording,
    Play(Macro),
    AbortPlayback,
    /// Start (true) or stop recording one shortcut for the settings window.
    Capture(bool),
    /// Show the shortcut sheet when Hyper is held alone.
    SetCheatSheet(bool),
    /// Characters of the Hyper + Alt accent layer.
    SetAccents(Vec<AccentKey>),
    SetRing(RingOptions),
    /// Light the edges of the screen while Hyper is held, from one colour
    /// to the other (0xRRGGBB); `None` = off.
    SetGlow(Option<(u32, u32)>),
    /// Keywright windows that Esc closes even when Windows did not give
    /// them the keyboard focus. `popups` (raw HWNDs of the palette,
    /// clipboard, mixer, search): Esc closes them unless one of them has the
    /// focus (it handles Esc itself) — sends `Notice::Command("popup.close")`.
    /// `shelf`: Esc closes it when the mouse is over it and it does not have
    /// the focus — sends `Notice::Command("shelf.close")`.
    EscTargets {
        popups: Vec<isize>,
        shelf: Option<isize>,
    },
    Stop,
}

#[cfg(windows)]
mod drag;
#[cfg(windows)]
mod expand;
#[cfg(windows)]
mod glow;
#[cfg(windows)]
mod hook;
#[cfg(windows)]
mod mover;
#[cfg(windows)]
mod overlay;
#[cfg(windows)]
mod record;
#[cfg(windows)]
mod ring;
#[cfg(windows)]
pub mod send;
#[cfg(windows)]
mod timer;
#[cfg(windows)]
pub mod winutil;

#[cfg(windows)]
pub use hook::InputThread;

/// Stub so the app compiles on non-Windows platforms.
#[cfg(not(windows))]
pub struct InputThread;

#[cfg(not(windows))]
impl InputThread {
    pub fn spawn(_keymap: Keymap, notices: Sender<Notice>) -> std::io::Result<InputThread> {
        let _ = notices.send(Notice::Error(
            "the input engine only runs on Windows".into(),
        ));
        Err(std::io::Error::other(
            "the input engine only runs on Windows",
        ))
    }
    pub fn send(&self, _request: Request) {}
    pub fn stop(self) {}
}
