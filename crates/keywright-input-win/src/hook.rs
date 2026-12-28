//! The input thread: low-level keyboard and mouse hooks and their pipeline.

use std::cell::{Cell, RefCell};
use std::sync::mpsc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender, unbounded};
use keywright_core::accents::{self, AccentKey, Cycle};
use keywright_core::macros::Button;
use keywright_input::{Binding, Engine, Hold, Key, KeyEvent, Keymap, Step};
use windows::Win32::Foundation::{HINSTANCE, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL,
};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, EVENT_SYSTEM_FOREGROUND, GetMessageW, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_UP, LLMHF_INJECTED, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE,
    PeekMessageW, PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT, WM_APP, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_TIMER, WM_USER, WM_XBUTTONDOWN, WM_XBUTTONUP,
};
use windows::core::PCWSTR;

use crate::drag::{Decision, Drag};
use crate::expand::{Expander, LastExpansion, Mods, Pending};
use crate::glow::Glow;
use crate::record::{Player, Recorder};
use crate::ring::Ring;
use crate::timer::Timer;
use crate::{ExpansionOptions, INJECTED_SIGNATURE, Notice, Request, WindowOptions, send, winutil};

const WM_REQUEST: u32 = WM_APP + 1;
const WM_DEFERRED: u32 = WM_APP + 2;
/// How long Hyper must be held alone before the shortcut sheet shows.
const SHEET_DELAY_MS: u32 = 550;

const SC_ESC: u16 = 0x01;
const SC_BACK: u16 = 0x0E;
const SC_LALT: u16 = 0x38;
const SC_RALT: u16 = 0xE038;
const SC_LWIN: u16 = 0xE05B;
const SC_RWIN: u16 = 0xE05C;

/// Handle to the running input thread.
pub struct InputThread {
    thread_id: u32,
    requests: Sender<Request>,
    handle: Option<JoinHandle<()>>,
}

impl InputThread {
    /// Starts the input thread and waits until the hooks are installed.
    pub fn spawn(keymap: Keymap, notices: Sender<Notice>) -> std::io::Result<InputThread> {
        let (req_tx, req_rx) = unbounded();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let handle = std::thread::Builder::new()
            .name("keywright-input".into())
            .spawn(move || run(keymap, notices, req_rx, ready_tx))?;
        match ready_rx.recv() {
            Ok(Ok(thread_id)) => Ok(InputThread {
                thread_id,
                requests: req_tx,
                handle: Some(handle),
            }),
            Ok(Err(e)) => Err(std::io::Error::other(e)),
            Err(_) => Err(std::io::Error::other("input thread exited during startup")),
        }
    }

    pub fn send(&self, request: Request) {
        if self.requests.send(request).is_ok() {
            post(self.thread_id, WM_REQUEST);
        }
    }

    /// Stops the thread, releasing any key Keywright holds down, and waits.
    pub fn stop(mut self) {
        self.shutdown();
    }

    fn shutdown(&mut self) {
        if let Some(h) = self.handle.take() {
            self.send(Request::Stop);
            let _ = h.join();
        }
    }
}

impl Drop for InputThread {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn post(thread: u32, msg: u32) {
    // SAFETY: plain Win32 call with a thread id we own.
    unsafe {
        let _ = PostThreadMessageW(thread, msg, WPARAM(0), LPARAM(0));
    }
}

/// Work the hook decided on but must not do inside the callback.
enum Deferred {
    Expand(Pending),
    Undo(LastExpansion),
}

#[derive(Default)]
struct Physical {
    lshift: bool,
    rshift: bool,
    lctrl: bool,
    rctrl: bool,
    lalt: bool,
    ralt: bool,
    lwin: bool,
    rwin: bool,
}

impl Physical {
    fn update(&mut self, sc: u16, down: bool) {
        match sc {
            0x2A => self.lshift = down,
            0x36 | 0xE036 => self.rshift = down,
            0x1D => self.lctrl = down,
            0xE01D => self.rctrl = down,
            SC_LALT => self.lalt = down,
            SC_RALT => self.ralt = down,
            SC_LWIN => self.lwin = down,
            SC_RWIN => self.rwin = down,
            _ => {}
        }
    }
    fn held(&self, sc: u16) -> bool {
        match sc {
            0x2A => self.lshift,
            0x36 => self.rshift,
            0x1D => self.lctrl,
            0xE01D => self.rctrl,
            SC_LALT => self.lalt,
            SC_RALT => self.ralt,
            SC_LWIN => self.lwin,
            SC_RWIN => self.rwin,
            _ => false,
        }
    }
    fn shift(&self) -> bool {
        self.lshift || self.rshift
    }
    fn ctrl(&self) -> bool {
        self.lctrl || self.rctrl
    }
    fn win(&self) -> bool {
        self.lwin || self.rwin
    }
    fn mods(&self) -> Mods {
        Mods {
            shift: self.shift(),
            ctrl: self.lctrl || self.rctrl,
            alt: self.lalt,
            altgr: self.ralt,
            win: self.win(),
        }
    }
}

struct State {
    thread_id: u32,
    engine: Engine,
    drag: Drag,
    expander: Expander,
    recorder: Option<Recorder>,
    player: Option<Player>,
    esc_presses: Vec<Instant>,
    phys: Physical,
    deferred: Vec<Deferred>,
    notices: Sender<Notice>,
    start: Instant,
    kb_hook: Option<HHOOK>,
    mouse_hook: Option<HHOOK>,
    engine_timer: Timer,
    record_timer: Timer,
    sheet_timer: Timer,
    /// Take synthetic input for real (`KEYWRIGHT_TEST_INPUT`, for CI).
    test_input: bool,
    max_us: u64,
    events: u64,
    /// The settings window is recording a shortcut.
    capture: bool,
    /// While recording: a modifier that went down alone, and the last lone
    /// tap, to record double taps (`double+shift`).
    cap_tap: Option<(u16, Instant)>,
    cap_last: Option<(u16, Instant)>,
    /// Keys kept from the app (captured keys, an Esc that closed something):
    /// their repeats and their release are kept back too.
    kept: Kept,
    /// Looks now and then whether Windows still calls the hooks.
    pulse_timer: Timer,
    cheat_sheet: bool,
    sheet: Sheet,
    fg_hook: Option<HWINEVENTHOOK>,
    app: Option<String>,
    esc_popups: Vec<isize>,
    esc_shelf: Option<isize>,
    accents: Vec<AccentKey>,
    accent: Cycle,
    ring: Ring,
    /// The light on the edges of the screen, when the user wants it.
    glow: Option<Glow>,
}

/// Keys whose press did not reach the app.
#[derive(Default)]
struct Kept(Vec<(u16, Instant)>);

impl Kept {
    /// Longest wait before a held key repeats (the slowest setting of
    /// Windows), with room to spare. A press later than this is a new one:
    /// the release was lost.
    const REPEATS: Duration = Duration::from_millis(1300);

    fn add(&mut self, sc: u16) {
        self.0.retain(|(k, _)| *k != sc);
        self.0.push((sc, Instant::now()));
    }

    /// Whether this event belongs to a key kept back.
    fn takes(&mut self, sc: u16, down: bool) -> bool {
        let Some(i) = self.0.iter().position(|(k, _)| *k == sc) else {
            return false;
        };
        let repeats = self.0[i].1.elapsed() < Self::REPEATS;
        if down && repeats {
            self.0[i].1 = Instant::now();
            return true;
        }
        self.0.remove(i);
        !down
    }
}

/// Hyper held alone shows the shortcut sheet.
#[derive(Default)]
struct Sheet {
    armed: bool,
    shown: bool,
    /// Another key went down while Hyper was held.
    used: bool,
}

thread_local! {
    // Hook procedures run on the thread that installed them, so the state
    // lives in a thread-local and needs no locking.
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
    /// When Windows last called one of the hooks.
    static SEEN: Cell<u32> = const { Cell::new(0) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|cell| {
        cell.try_borrow_mut()
            .ok()
            .and_then(|mut s| s.as_mut().map(f))
    })
}

fn run(
    keymap: Keymap,
    notices: Sender<Notice>,
    requests: Receiver<Request>,
    ready: mpsc::Sender<Result<u32, String>>,
) {
    // SAFETY: Win32 calls on the current thread; MSG is plain data.
    let thread_id = unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let mut msg = MSG::default();
        // Creates this thread's message queue before anyone posts to it.
        let _ = PeekMessageW(&mut msg, None, WM_USER, WM_USER, PM_NOREMOVE);
        GetCurrentThreadId()
    };
    STATE.with_borrow_mut(|s| {
        *s = Some(State {
            thread_id,
            engine: Engine::new(keymap),
            drag: Drag::new(WindowOptions::default()),
            expander: Expander::new(ExpansionOptions::default()),
            recorder: None,
            player: None,
            esc_presses: Vec::new(),
            phys: Physical::default(),
            deferred: Vec::new(),
            notices: notices.clone(),
            start: Instant::now(),
            kb_hook: None,
            mouse_hook: None,
            engine_timer: Timer::default(),
            record_timer: Timer::default(),
            sheet_timer: Timer::default(),
            test_input: std::env::var_os("KEYWRIGHT_TEST_INPUT").is_some_and(|v| v == "1"),
            max_us: 0,
            events: 0,
            capture: false,
            cap_tap: None,
            cap_last: None,
            kept: Kept::default(),
            pulse_timer: Timer::default(),
            cheat_sheet: true,
            sheet: Sheet::default(),
            fg_hook: None,
            app: None,
            esc_popups: Vec::new(),
            esc_shelf: None,
            accents: Vec::new(),
            accent: Cycle::default(),
            ring: Ring::new(),
            glow: None,
        })
    });
    if let Err(e) = install_hooks() {
        let _ = ready.send(Err(e));
        STATE.with_borrow_mut(|s| *s = None);
        return;
    }
    let _ = ready.send(Ok(thread_id));
    let _ = notices.send(Notice::Ready);
    watch_foreground();
    // SAFETY: no arguments.
    SEEN.set(unsafe { GetTickCount() });
    with_state(|s| s.pulse_timer.set(PULSE_MS));

    let mut msg = MSG::default();
    // SAFETY: standard message loop on this thread.
    while unsafe { GetMessageW(&mut msg, None, 0, 0) }.as_bool() {
        match msg.message {
            WM_TIMER => on_timer(msg.wParam.0),
            WM_DEFERRED => run_deferred(),
            WM_REQUEST => {
                let mut stop = false;
                while let Ok(req) = requests.try_recv() {
                    stop |= on_request(req);
                }
                if stop {
                    break;
                }
            }
            // SAFETY: dispatching to the overlay window's procedure.
            _ => unsafe {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            },
        }
    }
    // First of all: what the player sends would wait for hooks nobody
    // answers any more.
    uninstall_hooks();
    with_state(|s| {
        if let Some(mut p) = s.player.take() {
            p.abort();
        }
        let step = s.engine.release_all();
        send::keys(&step.keys);
        s.drag.clear_cache();
        if let Some(h) = s.fg_hook.take() {
            // SAFETY: the handle came from SetWinEventHook on this thread.
            unsafe {
                let _ = UnhookWinEvent(h);
            }
        }
    });
    STATE.with_borrow_mut(|s| *s = None);
}

/// Follows the focused app (per-app remaps and snippets) without polling.
fn watch_foreground() {
    // SAFETY: out-of-context hook; the callback runs on this thread while it
    // waits in GetMessage.
    let h = unsafe {
        SetWinEventHook(
            EVENT_SYSTEM_FOREGROUND,
            EVENT_SYSTEM_FOREGROUND,
            None,
            Some(foreground_proc),
            0,
            0,
            WINEVENT_OUTOFCONTEXT,
        )
    };
    with_state(|s| {
        if !h.is_invalid() {
            s.fg_hook = Some(h);
        }
    });
    if let Some(fg) = winutil::foreground() {
        set_app(winutil::exe_of(fg));
    }
}

unsafe extern "system" fn foreground_proc(
    _hook: HWINEVENTHOOK,
    _event: u32,
    hwnd: windows::Win32::Foundation::HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd.0.is_null() {
        return;
    }
    set_app(winutil::exe_of(hwnd));
    if !winutil::can_control(hwnd) {
        with_state(leave);
    }
}

/// What Esc should close, if one of our windows needs it handled here.
fn esc_target(s: &mut State) -> Option<&'static str> {
    let fg = winutil::foreground().map(|h| winutil::to_raw(winutil::root(h)));
    if !s.esc_popups.is_empty() && !fg.is_some_and(|f| s.esc_popups.contains(&f)) {
        s.esc_popups.clear();
        return Some("popup.close");
    }
    let shelf = s.esc_shelf?;
    if fg == Some(shelf) {
        return None; // it has the focus and handles Esc itself
    }
    let over = winutil::cursor_pos()
        .and_then(|(x, y)| winutil::root_at(x, y))
        .is_some_and(|h| winutil::to_raw(h) == shelf);
    if over {
        s.esc_shelf = None;
        return Some("shelf.close");
    }
    None
}

/// The modifiers: scan code and virtual key.
const MODIFIERS: [(u16, i32); 8] = [
    (0x2A, 0xA0),
    (0x36, 0xA1),
    (0x1D, 0xA2),
    (0xE01D, 0xA3),
    (SC_LALT, 0xA4),
    (SC_RALT, 0xA5),
    (SC_LWIN, 0x5B),
    (SC_RWIN, 0x5C),
];

/// A modifier released where the hooks do not reach (a window of an
/// administrator, the Ctrl+Alt+Del screen) would stay held for us, and the
/// next click would start moving a window. Windows knows better. Costs
/// nothing while no modifier is held.
fn sync_modifiers(s: &mut State) {
    if !(s.phys.shift() || s.phys.ctrl() || s.phys.win() || s.phys.lalt || s.phys.ralt) {
        return;
    }
    for (sc, vk) in MODIFIERS {
        // What the engine turned into something else is not down for Windows.
        // SAFETY: plain query.
        if s.phys.held(sc)
            && s.engine.reached(Key(sc))
            && unsafe { GetAsyncKeyState(vk) } as u16 & 0x8000 == 0
        {
            s.phys.update(sc, false);
            s.engine.lost(Key(sc));
        }
    }
}

/// From here on the keys go where the hooks do not reach.
fn leave(s: &mut State) {
    let step = s.engine.leave();
    send::keys(&step.keys);
    s.phys = Physical::default();
    s.kept = Kept::default();
    s.ring.reset(&s.notices);
    s.drag.cancel();
    s.expander.reset();
    s.accent.reset();
    let now = s.start.elapsed().as_millis() as u64;
    rearm_timer(s, now);
    update_sheet(s);
}

/// How often the hooks are looked after.
const PULSE_MS: u32 = 20_000;

/// Windows had input after `seen`, the last time it called a hook of ours.
/// Both are ticks, which start again from zero after 49 days.
fn missed(input: u32, seen: u32) -> bool {
    let after = input.wrapping_sub(seen);
    after > 1_000 && after < u32::MAX / 2
}

/// Windows drops a hook without a word when it once answered too slowly
/// (the PC was out of breath, say). Input that never came through here means
/// that happened, or that it went to a window of an administrator; the
/// hooks are put in again in both cases, which costs nothing.
fn look_after_hooks() {
    let mut last = LASTINPUTINFO {
        cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
        dwTime: 0,
    };
    // SAFETY: struct with its size set.
    if !unsafe { GetLastInputInfo(&mut last) }.as_bool() || !missed(last.dwTime, SEEN.get()) {
        return;
    }
    // SAFETY: no arguments.
    SEEN.set(unsafe { GetTickCount() });
    uninstall_hooks();
    let failed = install_hooks().err();
    with_state(|s| {
        leave(s);
        if let Some(e) = failed {
            let _ = s.notices.send(Notice::Error(e));
        } else if winutil::foreground().is_some_and(winutil::can_control) {
            let _ = s.notices.send(Notice::Revived);
        }
    });
}

fn set_app(exe: Option<String>) {
    with_state(|s| {
        if s.app != exe {
            s.engine.set_app(exe.as_deref());
            s.app = exe.clone();
            let _ = s.notices.send(Notice::Foreground(exe));
        }
    });
}

fn install_hooks() -> Result<(), String> {
    // SAFETY: the hook procedures are valid `extern "system"` fns for the
    // lifetime of the program; the module handle is this executable.
    let (kb, mouse) = unsafe {
        let module = GetModuleHandleW(PCWSTR::null()).map_err(|e| e.to_string())?;
        let inst = Some(HINSTANCE(module.0));
        let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), inst, 0)
            .map_err(|e| format!("keyboard hook failed: {e}"))?;
        let mouse = match SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), inst, 0) {
            Ok(h) => h,
            Err(e) => {
                let _ = UnhookWindowsHookEx(kb);
                return Err(format!("mouse hook failed: {e}"));
            }
        };
        (kb, mouse)
    };
    with_state(|s| {
        s.kb_hook = Some(kb);
        s.mouse_hook = Some(mouse);
    });
    Ok(())
}

fn uninstall_hooks() {
    let hooks = with_state(|s| (s.kb_hook.take(), s.mouse_hook.take()));
    if let Some((kb, mouse)) = hooks {
        // SAFETY: the handles came from SetWindowsHookExW on this thread.
        unsafe {
            if let Some(h) = kb {
                let _ = UnhookWindowsHookEx(h);
            }
            if let Some(h) = mouse {
                let _ = UnhookWindowsHookEx(h);
            }
        }
    }
}

/// Returns true when the loop must stop.
fn on_request(req: Request) -> bool {
    match req {
        Request::SetKeymap(km) => {
            with_state(|s| {
                let step = s.engine.set_keymap(km);
                send::keys(&step.keys);
                update_sheet(s);
            });
        }
        Request::SetPaused(p) => {
            with_state(|s| {
                s.engine.set_paused(p);
                s.ring.reset(&s.notices);
                s.drag.clear_cache();
                s.expander.reset();
                let _ = s.notices.send(Notice::Paused(p));
            });
        }
        Request::SetWindows(o) => {
            with_state(|s| s.drag.set_options(o));
        }
        Request::SetExpansion(o) => {
            with_state(|s| {
                s.expander.opts = o;
                s.expander.reset();
            });
        }
        Request::Reinstall => {
            uninstall_hooks();
            with_state(|s| {
                let step = s.engine.release_all();
                send::keys(&step.keys);
                s.ring.reset(&s.notices);
                s.drag.clear_cache();
                s.expander.reset();
                s.phys = Physical::default();
                s.kept = Kept::default();
                update_sheet(s);
            });
            if let Err(e) = install_hooks() {
                with_state(|s| {
                    let _ = s.notices.send(Notice::Error(e));
                });
            }
        }
        Request::ReportLatency => {
            with_state(|s| {
                let _ = s.notices.send(Notice::HookLatency {
                    max_us: s.max_us,
                    events: s.events,
                });
                s.max_us = 0;
                s.events = 0;
            });
        }
        Request::StartRecording {
            record_moves,
            max_seconds,
        } => {
            with_state(|s| {
                if s.recorder.is_none() {
                    s.recorder = Some(Recorder::new(record_moves, max_seconds));
                    s.expander.reset();
                    s.record_timer.set(1000);
                    let _ = s.notices.send(Notice::Recording(true));
                }
            });
        }
        Request::StopRecording => stop_recording(),
        Request::Play(m) => {
            with_state(|s| {
                if s.recorder.is_some() || s.player.as_ref().is_some_and(Player::running) {
                    let _ = s.notices.send(Notice::Error(
                        "a macro is already recording or playing".into(),
                    ));
                    return;
                }
                s.esc_presses.clear();
                s.player = Some(Player::start(m, s.notices.clone()));
            });
        }
        Request::AbortPlayback => {
            with_state(|s| {
                // Not waited for: it may be in the middle of sending a key,
                // which passes through the hooks of this thread.
                if let Some(p) = &s.player {
                    p.abort_async();
                }
            });
        }
        Request::Capture(on) => {
            with_state(|s| {
                s.capture = on;
                s.cap_tap = None;
                s.cap_last = None;
                s.expander.reset();
            });
        }
        Request::SetCheatSheet(on) => {
            with_state(|s| {
                s.cheat_sheet = on;
                if !on {
                    hide_sheet(s);
                }
            });
        }
        Request::SetAccents(map) => {
            with_state(|s| {
                s.accents = map;
                s.accent.reset();
            });
        }
        Request::SetRing(o) => {
            with_state(|s| s.ring.set_options(o, &s.notices));
        }
        Request::SetGlow(colours) => {
            with_state(|s| match (colours, &s.glow) {
                (Some((a, b)), Some(g)) => g.colours(a, b),
                (Some((a, b)), None) => s.glow = Glow::start(a, b),
                (None, _) => s.glow = None,
            });
        }
        Request::EscTargets { popups, shelf } => {
            with_state(|s| {
                s.esc_popups = popups;
                s.esc_shelf = shelf;
            });
        }
        Request::Stop => return true,
    }
    false
}

/// The key that holds the Hyper layer (from the keymap).
fn hyper_key(engine: &Engine) -> Option<Key> {
    let km = engine.keymap();
    let id = km.layers.iter().position(|l| l.name == "hyper")?;
    km.base.iter().find_map(|(k, b)| match b {
        Binding::DualRole(d) if d.hold == Hold::Layer(id) => Some(*k),
        Binding::Momentary(l) if *l == id => Some(*k),
        _ => None,
    })
}

/// While recording a shortcut: two quick lone taps of Shift, Ctrl or Alt
/// record a double tap. The taps themselves reach Windows unchanged.
fn capture_double(s: &mut State, sc: u16, down: bool, before: Mods) {
    const TAP: u128 = 300;
    let name = match sc {
        0x2A | 0x36 => "shift",
        0x1D | 0xE01D => "ctrl",
        SC_LALT => "alt",
        SC_RALT => "ralt",
        _ => "",
    };
    let nothing_held = !(before.shift || before.ctrl || before.alt || before.altgr || before.win);
    if down {
        if !name.is_empty() && nothing_held {
            if s.cap_last.is_some_and(|(k, _)| k != sc) {
                s.cap_last = None;
            }
            s.cap_tap = Some((sc, Instant::now()));
        } else {
            s.cap_tap = None;
            s.cap_last = None;
        }
        return;
    }
    let Some((k, at)) = s.cap_tap else { return };
    if k != sc {
        return;
    }
    s.cap_tap = None;
    if at.elapsed().as_millis() > TAP {
        s.cap_last = None;
        return;
    }
    match s.cap_last {
        Some((k, up)) if k == sc && up.elapsed().as_millis() <= TAP + at.elapsed().as_millis() => {
            s.cap_last = None;
            let _ = s.notices.send(Notice::Captured(format!("double+{name}")));
        }
        _ => s.cap_last = Some((sc, Instant::now())),
    }
}

/// Turns the key going down into a shortcut name for the settings window.
fn capture_key(s: &mut State, sc: u16) {
    let hyper = s.engine.layer_engaged("hyper");
    let hk = hyper_key(&s.engine).map(|k| k.0);
    let held = |code: u16, down: bool| down && !(hyper && hk == Some(code));
    let p = &s.phys;
    let ctrl = held(0x1D, p.lctrl) || held(0xE01D, p.rctrl);
    let alt = held(SC_LALT, p.lalt) || held(SC_RALT, p.ralt);
    let shift = held(0x2A, p.lshift) || held(0x36, p.rshift);
    let win = held(SC_LWIN, p.lwin) || held(SC_RWIN, p.rwin);
    let name = Key(sc)
        .name()
        .map(str::to_string)
        .unwrap_or(format!("sc:{sc:#06X}"));
    let mut parts: Vec<&str> = Vec::new();
    if hyper {
        parts.push("hyper");
    }
    if ctrl {
        parts.push("ctrl");
    }
    if alt {
        parts.push("alt");
    }
    if shift {
        parts.push("shift");
    }
    if win {
        parts.push("win");
    }
    parts.push(&name);
    let chord = parts.join("+");
    if hyper {
        s.engine.abandon_pending();
    }
    if alt || win {
        s.drag.mask_pending = true; // no menu bar or Start on release
    }
    s.kept.add(sc);
    let _ = s.notices.send(Notice::Captured(chord));
}

fn update_sheet(s: &mut State) {
    if let Some(g) = &mut s.glow {
        g.set(!s.capture && s.engine.layer_active("hyper"));
    }
    let active = s.cheat_sheet && !s.capture && s.engine.layer_active("hyper");
    if !active {
        hide_sheet(s);
        s.sheet.used = false;
        return;
    }
    if !s.sheet.armed && !s.sheet.shown && !s.sheet.used {
        s.sheet.armed = true;
        s.sheet_timer.set(SHEET_DELAY_MS);
    }
}

fn hide_sheet(s: &mut State) {
    if s.sheet.armed {
        s.sheet.armed = false;
        s.sheet_timer.stop();
    }
    if s.sheet.shown {
        s.sheet.shown = false;
        let _ = s.notices.send(Notice::HyperHeld(false));
    }
}

fn sheet_due() {
    with_state(|s| {
        s.sheet.armed = false;
        s.sheet_timer.stop();
        if s.cheat_sheet && !s.sheet.used && s.engine.layer_active("hyper") {
            s.sheet.shown = true;
            let _ = s.notices.send(Notice::HyperHeld(true));
        }
    });
}

/// The point is over one of Keywright's own windows (the recording
/// indicator's Stop button, say). Clicks there are not part of the macro:
/// replayed, they would click whatever is at that spot later.
fn on_our_window(x: i32, y: i32) -> bool {
    winutil::root_at(x, y).is_some_and(|h| winutil::pid(h) == std::process::id())
}

fn stop_recording() {
    with_state(|s| {
        if let Some(r) = s.recorder.take() {
            s.record_timer.stop();
            let _ = s.notices.send(Notice::Recording(false));
            let _ = s.notices.send(Notice::Recorded(r.finish()));
        }
    });
}

fn check_recording() {
    if with_state(|s| s.recorder.as_ref().is_some_and(Recorder::expired)) == Some(true) {
        stop_recording();
    }
}

fn run_deferred() {
    let work = with_state(|s| std::mem::take(&mut s.deferred)).unwrap_or_default();
    for d in work {
        with_state(|s| match d {
            Deferred::Expand(p) => {
                let shift: Vec<u16> = [0x2A, 0x36]
                    .into_iter()
                    .filter(|sc| s.phys.held(*sc))
                    .collect();
                s.expander.perform(p, &shift, &s.notices);
            }
            Deferred::Undo(l) => s.expander.undo(l),
        });
    }
}

fn on_timer(id: usize) {
    enum Due {
        Engine,
        Record,
        Sheet,
        Ring,
        Pulse,
    }
    let due = with_state(|s| {
        if s.engine_timer.is(id) {
            Some(Due::Engine)
        } else if s.record_timer.is(id) {
            Some(Due::Record)
        } else if s.sheet_timer.is(id) {
            Some(Due::Sheet)
        } else if s.ring.timer.is(id) {
            Some(Due::Ring)
        } else if s.pulse_timer.is(id) {
            Some(Due::Pulse)
        } else {
            None // already stopped, but its message was on the way
        }
    });
    match due.flatten() {
        Some(Due::Engine) => engine_due(),
        Some(Due::Record) => check_recording(),
        Some(Due::Sheet) => sheet_due(),
        Some(Due::Pulse) => look_after_hooks(),
        Some(Due::Ring) => {
            with_state(|s| s.ring.due(&s.notices));
        }
        None => {}
    }
}

fn engine_due() {
    with_state(|s| {
        let now = s.start.elapsed().as_millis() as u64;
        let step = s.engine.tick(now);
        apply_step(s, &step);
        rearm_timer(s, now);
        update_sheet(s);
    });
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: no arguments.
        SEEN.set(unsafe { GetTickCount() });
        // SAFETY: for WH_KEYBOARD_LL with code >= 0, lparam points to a
        // KBDLLHOOKSTRUCT valid for the duration of the call.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        if handle_key(info) == Some(true) {
            return LRESULT(1);
        }
    }
    // SAFETY: forwarding the unchanged arguments to the next hook.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn test_input() -> bool {
    with_state(|s| s.test_input).unwrap_or(false)
}

/// Returns `Some(true)` to swallow the event.
fn handle_key(info: &KBDLLHOOKSTRUCT) -> Option<bool> {
    let synthetic = info.flags.0 & LLKHF_INJECTED.0 != 0;
    if info.dwExtraInfo == INJECTED_SIGNATURE || (synthetic && !test_input()) {
        // Our own output, or another program's synthetic input: never remap
        // it (prevents feedback loops with AutoHotkey, Espanso, etc.).
        return None;
    }
    if info.scanCode == 0 || info.scanCode > 0xFF {
        return None; // no usable scancode (some media keys, AltGr's fake Ctrl)
    }
    let mut sc = info.scanCode as u16;
    if info.flags.0 & LLKHF_EXTENDED.0 != 0 {
        sc |= 0xE000;
    }
    let down = info.flags.0 & LLKHF_UP.0 == 0;

    with_state(|s| {
        let started = Instant::now();
        let now = s.start.elapsed().as_millis() as u64;
        if down {
            sync_modifiers(s);
        }
        let was_held = s.phys.mods();
        let repeat = down && s.engine.is_down(Key(sc));
        s.phys.update(sc, down);

        if s.capture && !repeat {
            capture_double(s, sc, down, was_held);
        }

        if s.kept.takes(sc, down) {
            return true;
        }

        // Esc closes our popup even when Windows did not give it the focus
        // (or the focus went to another Keywright window).
        if down
            && !repeat
            && sc == SC_ESC
            && let Some(cmd) = esc_target(s)
        {
            s.kept.add(sc);
            let _ = s.notices.send(Notice::Command(cmd.into()));
            return true;
        }

        // Esc closes the mouse ring opened by holding a button.
        if down && !repeat && sc == SC_ESC && s.ring.cancel(&s.notices) {
            s.kept.add(sc);
            return true;
        }

        // Esc during a window drag puts the window back.
        if down && sc == SC_ESC && s.drag.active() && s.drag.abort() {
            s.kept.add(sc);
            return true;
        }

        if down && !repeat && !Key(sc).is_modifier() {
            let is_hyper = hyper_key(&s.engine) == Some(Key(sc));
            if !is_hyper {
                s.sheet.used = true;
                hide_sheet(s);
                if s.capture {
                    capture_key(s, sc);
                    return true;
                }
            }
        }

        // Esc three times within 1.5 s stops a playing macro.
        if down && sc == SC_ESC && s.player.as_ref().is_some_and(Player::running) {
            s.esc_presses.retain(|t| t.elapsed().as_millis() < 1500);
            s.esc_presses.push(Instant::now());
            if s.esc_presses.len() >= 3 {
                s.esc_presses.clear();
                if let Some(p) = s.player.as_mut() {
                    // Sets the flag; the player thread notices within 15 ms.
                    p.abort_async();
                }
            }
        }

        let is_mod_key = matches!(sc, SC_LALT | SC_RALT | SC_LWIN | SC_RWIN);
        if is_mod_key && down && !(was_held.alt || was_held.win) {
            s.drag.mask_pending = false;
        }
        if is_mod_key
            && !down
            && s.drag.active()
            && !s.drag.modifier_held(s.phys.lalt, s.phys.win())
        {
            s.drag.cancel();
        }

        let step = s.engine.process(KeyEvent {
            key: Key(sc),
            down,
            time: now,
        });
        let mut swallow = !step.pass;

        if let Some(r) = s.recorder.as_mut() {
            if step.pass {
                r.key(sc, down);
            }
            for &(k, d) in &step.keys {
                r.key(k.0, d);
            }
        }

        // After a window gesture, releasing Alt/Win alone would open the
        // menu bar or Start: slip an unassigned key in before the release.
        if is_mod_key && !down && step.pass && s.drag.mask_pending && !s.engine.is_paused() {
            s.drag.mask_pending = false;
            send::menu_mask();
            send::key(sc, false);
            swallow = true;
        }

        // The next accent replaces the last one only while Hyper and Alt stay
        // down and nothing else was typed.
        let typed = down && !Key(sc).is_modifier();
        let let_go = !down && (sc == SC_LALT || hyper_key(&s.engine) == Some(Key(sc)));
        if let_go || (typed && !step.commands.iter().any(|c| accent_key(c).is_some())) {
            s.accent.reset();
        }

        apply_step(s, &step);
        rearm_timer(s, now);
        update_sheet(s);

        // Text expansion sees only keys that reached the app.
        if step.pass && down && !s.engine.is_paused() && s.recorder.is_none() && !s.capture {
            if sc == SC_BACK {
                if let Some(undo) = s.expander.backspace_undo() {
                    s.deferred.push(Deferred::Undo(undo));
                    post(s.thread_id, WM_DEFERRED);
                    swallow = true;
                } else {
                    s.expander.key_down(sc, was_held);
                }
            } else if let Some(p) = s.expander.key_down(sc, s.phys.mods()) {
                s.deferred.push(Deferred::Expand(p));
                post(s.thread_id, WM_DEFERRED);
            }
        }

        let us = started.elapsed().as_micros() as u64;
        s.max_us = s.max_us.max(us);
        s.events += 1;
        swallow
    })
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 {
        // SAFETY: no arguments.
        SEEN.set(unsafe { GetTickCount() });
        // SAFETY: for WH_MOUSE_LL with code >= 0, lparam points to a
        // MSLLHOOKSTRUCT valid for the duration of the call.
        let info = unsafe { &*(lparam.0 as *const MSLLHOOKSTRUCT) };
        if handle_mouse(wparam.0 as u32, info) == Some(true) {
            return LRESULT(1);
        }
    }
    // SAFETY: forwarding the unchanged arguments to the next hook.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

fn handle_mouse(msg: u32, info: &MSLLHOOKSTRUCT) -> Option<bool> {
    let synthetic = info.flags & LLMHF_INJECTED != 0;
    if info.dwExtraInfo == INJECTED_SIGNATURE || (synthetic && !test_input()) {
        return None;
    }
    let (x, y) = (info.pt.x, info.pt.y);
    let hi = (info.mouseData >> 16) as u16;
    with_state(|s| {
        let started = Instant::now();
        if msg != WM_MOUSEMOVE {
            sync_modifiers(s);
        }
        let paused = s.engine.is_paused();
        let held = !paused && s.drag.modifier_held(s.phys.lalt, s.phys.win());
        let button = |m: u32| match m {
            WM_LBUTTONDOWN | WM_LBUTTONUP => Some(Button::Left),
            WM_RBUTTONDOWN | WM_RBUTTONUP => Some(Button::Right),
            WM_MBUTTONDOWN | WM_MBUTTONUP => Some(Button::Middle),
            WM_XBUTTONDOWN | WM_XBUTTONUP => Some(if hi == 2 { Button::X2 } else { Button::X1 }),
            _ => None,
        };
        let decision = match msg {
            WM_MOUSEMOVE => {
                s.ring.moved(x, y, &s.notices);
                if s.drag.active() {
                    s.drag.moved(x, y, s.phys.shift(), s.phys.ctrl());
                } else if let Some(r) = s.recorder.as_mut() {
                    r.mouse_move(x, y);
                }
                Decision::Pass
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                s.expander.reset();
                s.accent.reset();
                let b = button(msg)?;
                let free = !paused
                    && !held
                    && !s.capture
                    && !s.drag.active()
                    && s.recorder.is_none()
                    && !s.player.as_ref().is_some_and(Player::running);
                if s.ring.down(b, x, y, free, &s.notices) {
                    return Some(true);
                }
                let d = s.drag.button_down(b, x, y, held, &s.notices);
                if matches!(d, Decision::Pass)
                    && s.recorder.is_some()
                    && !on_our_window(x, y)
                    && let Some(r) = s.recorder.as_mut()
                {
                    r.button(b, true, x, y);
                }
                d
            }
            WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_XBUTTONUP => {
                let b = button(msg)?;
                if s.ring.up(b, x, y, &s.notices) {
                    return Some(true);
                }
                let d = s.drag.button_up(b, x, y);
                if matches!(d, Decision::Pass)
                    && s.recorder.is_some()
                    && !on_our_window(x, y)
                    && let Some(r) = s.recorder.as_mut()
                {
                    r.button(b, false, x, y);
                }
                d
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                let delta = i32::from(hi as i16);
                let horizontal = msg == WM_MOUSEHWHEEL;
                let d = if horizontal {
                    Decision::Pass
                } else {
                    s.drag.wheel(delta, x, y, held, &s.notices)
                };
                if matches!(d, Decision::Pass)
                    && let Some(r) = s.recorder.as_mut()
                {
                    r.wheel(delta, horizontal);
                }
                d
            }
            _ => Decision::Pass,
        };
        let us = started.elapsed().as_micros() as u64;
        s.max_us = s.max_us.max(us);
        s.events += 1;
        Some(matches!(decision, Decision::Swallow))
    })
    .flatten()
}

/// The key of an accent command: `accent.type:shift+a` → `shift+a`.
fn accent_key(cmd: &str) -> Option<&str> {
    cmd.strip_prefix(accents::COMMAND)?.strip_prefix(':')
}

/// Types an accented character, or swaps the one just typed for the next.
fn type_accent(s: &mut State, key: &str) {
    let (key, upper) = match key.strip_prefix("shift+") {
        Some(k) => (k, true),
        None => (key, false),
    };
    let Some(t) = s.accent.press(&s.accents, key, upper) else {
        return;
    };
    if t.replace {
        send::tap_vk(send::VK_BACK, 1);
    }
    let text = t.ch.to_string();
    send::text(&text);
    s.expander.reset();
    if let Some(r) = s.recorder.as_mut() {
        if t.replace {
            r.key(SC_BACK, true);
            r.key(SC_BACK, false);
        }
        r.text(text);
    }
}

fn apply_step(s: &mut State, step: &Step) {
    send::keys(&step.keys);
    for cmd in &step.commands {
        if s.capture && cmd != keywright_input::engine::PAUSE_COMMAND {
            continue; // recording a shortcut: keys are being named, not used
        }
        if let Some(key) = accent_key(cmd) {
            type_accent(s, key);
            continue;
        }
        if cmd == keywright_input::engine::PAUSE_COMMAND {
            let paused = s.engine.is_paused();
            if paused {
                s.drag.clear_cache();
                s.expander.reset();
            }
            let _ = s.notices.send(Notice::Paused(paused));
        }
        let _ = s.notices.send(Notice::Command(cmd.clone()));
    }
}

fn rearm_timer(s: &mut State, now: u64) {
    match s.engine.next_deadline() {
        Some(deadline) => s
            .engine_timer
            .set(deadline.saturating_sub(now).clamp(1, 60_000) as u32),
        None => s.engine_timer.stop(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hook_that_went_silent_is_noticed() {
        assert!(!missed(5_000, 5_000));
        assert!(!missed(5_400, 5_000)); // the same key, a moment apart
        assert!(missed(9_000, 5_000));
        assert!(!missed(5_000, 9_000)); // we saw something after it
        // The ticks began again from zero in between.
        assert!(missed(3_000, u32::MAX - 500));
        assert!(!missed(u32::MAX - 500, 3_000));
    }

    #[test]
    fn a_key_kept_back_takes_its_repeats_and_release_along() {
        let mut k = Kept::default();
        assert!(!k.takes(1, true));
        k.add(1);
        assert!(k.takes(1, true));
        assert!(!k.takes(2, true));
        assert!(k.takes(1, false));
        assert!(!k.takes(1, true) && !k.takes(1, false));
        // The release was lost: the next press is a new one, and whole.
        k.add(1);
        k.0[0].1 -= Kept::REPEATS;
        assert!(!k.takes(1, true) && !k.takes(1, false));
        // A release is taken however long the key was held.
        k.add(1);
        k.0[0].1 -= Kept::REPEATS;
        assert!(k.takes(1, false));
    }
}
