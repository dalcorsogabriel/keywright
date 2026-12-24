//! Module 2: macro recorder and player.
//!
//! Recording only runs between a StartRecording and a StopRecording the user
//! asked for (D-017): there is no background capture. The app shows a
//! recording pill the whole time. Steps stay in memory until the app saves
//! them, encrypted, into the macro vault.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crossbeam_channel::Sender;
use keywright_core::macros::{self, Action, Button, Macro, Step, WaitWindow};

use crate::{Notice, send, winutil};

pub struct Recorder {
    steps: Vec<Step>,
    last: Instant,
    started: Instant,
    pub record_moves: bool,
    max: Duration,
}

impl Recorder {
    pub fn new(record_moves: bool, max_seconds: u32) -> Recorder {
        let now = Instant::now();
        Recorder {
            steps: Vec::new(),
            last: now,
            started: now,
            record_moves,
            max: Duration::from_secs(u64::from(max_seconds.max(1))),
        }
    }

    pub fn expired(&self) -> bool {
        self.started.elapsed() >= self.max || self.steps.len() >= 100_000
    }

    fn push(&mut self, action: Action) {
        let now = Instant::now();
        let delay_ms = now
            .duration_since(self.last)
            .as_millis()
            .min(u128::from(u32::MAX)) as u32;
        self.last = now;
        self.steps.push(Step { delay_ms, action });
    }

    pub fn key(&mut self, sc: u16, down: bool) {
        self.push(Action::Key { sc, down });
    }

    pub fn text(&mut self, text: String) {
        self.push(Action::Text(text));
    }

    pub fn mouse_move(&mut self, x: i32, y: i32) {
        if self.record_moves {
            self.push(Action::Move { x, y });
        }
    }

    pub fn button(&mut self, button: Button, down: bool, x: i32, y: i32) {
        let rel = winutil::root_at(x, y).and_then(|h| {
            let r = winutil::visible_rect(h);
            if r.w <= 0 || r.h <= 0 {
                return None;
            }
            let exe = winutil::exe_of(h)?;
            Some((
                (x - r.x) as f32 / r.w as f32,
                (y - r.y) as f32 / r.h as f32,
                exe,
            ))
        });
        self.push(Action::Button {
            button,
            down,
            x,
            y,
            rel,
        });
    }

    pub fn wheel(&mut self, delta: i32, horizontal: bool) {
        self.push(Action::Wheel { delta, horizontal });
    }

    /// Ends the recording. Drops the key-ups of the chord that started it
    /// and the key-downs of the chord that stopped it, then simplifies moves.
    pub fn finish(self) -> Vec<Step> {
        let mut steps = self.steps;
        // Leading ups without a down (start chord being released).
        let mut seen_down: Vec<u16> = Vec::new();
        steps.retain(|s| match s.action {
            Action::Key { sc, down: true } => {
                seen_down.push(sc);
                true
            }
            Action::Key { sc, down: false } => seen_down.contains(&sc),
            _ => true,
        });
        // Trailing downs never released (stop chord being held).
        let held = macros::held_at_end(&steps);
        if !held.is_empty() {
            let mut to_drop = held.clone();
            let mut i = steps.len();
            while i > 0 && !to_drop.is_empty() {
                i -= 1;
                if let Action::Key { sc, down: true } = steps[i].action
                    && let Some(p) = to_drop.iter().position(|k| *k == sc)
                {
                    to_drop.remove(p);
                    steps.remove(i);
                }
            }
        }
        macros::simplify(steps, 3)
    }
}

/// A macro playing on its own thread.
pub struct Player {
    abort: Arc<AtomicBool>,
    done: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Player {
    pub fn start(m: Macro, notices: Sender<Notice>) -> Player {
        let abort = Arc::new(AtomicBool::new(false));
        let done = Arc::new(AtomicBool::new(false));
        let (a, d) = (abort.clone(), done.clone());
        let handle = std::thread::Builder::new()
            .name("keywright-player".into())
            .spawn(move || {
                let aborted = play(&m, &a, &notices);
                d.store(true, Ordering::SeqCst);
                let _ = notices.send(Notice::PlaybackDone { aborted });
            })
            .ok();
        Player {
            abort,
            done,
            handle,
        }
    }

    pub fn running(&self) -> bool {
        !self.done.load(Ordering::SeqCst)
    }

    /// Asks the player to stop without waiting (safe inside a hook).
    pub fn abort_async(&self) {
        self.abort.store(true, Ordering::SeqCst);
    }

    pub fn abort(&mut self) {
        self.abort.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.abort();
    }
}

fn wait(ms: u32, abort: &AtomicBool) -> bool {
    let end = Instant::now() + Duration::from_millis(u64::from(ms));
    loop {
        if abort.load(Ordering::SeqCst) {
            return false;
        }
        let now = Instant::now();
        if now >= end {
            return true;
        }
        std::thread::sleep((end - now).min(Duration::from_millis(15)));
    }
}

/// Holds the macro until a matching window is in front and ready for input.
/// `None` when aborted, `Some(false)` when it never came.
fn wait_window(w: &WaitWindow, abort: &AtomicBool) -> Option<bool> {
    let end = Instant::now() + Duration::from_secs(u64::from(w.timeout_s.max(1)));
    loop {
        let here = winutil::foreground().is_some_and(|h| {
            winutil::is_usable(h)
                && w.matches(&winutil::exe_of(h).unwrap_or_default(), &winutil::title(h))
        });
        if here {
            // A window that just appeared needs a moment to take keys.
            return wait(150, abort).then_some(true);
        }
        if Instant::now() >= end {
            return Some(false);
        }
        if !wait(60, abort) {
            return None;
        }
    }
}

/// Plays all repetitions. Returns true when aborted.
fn play(m: &Macro, abort: &AtomicBool, notices: &Sender<Notice>) -> bool {
    let repeat = m.repeat.clamp(1, 10_000);
    let mut held: Vec<u16> = Vec::new();
    let mut buttons: Vec<Button> = Vec::new();
    let mut aborted = false;
    'outer: for _ in 0..repeat {
        for s in &m.steps {
            if !wait(macros::scaled_delay(s.delay_ms, m.speed), abort) {
                aborted = true;
                break 'outer;
            }
            match &s.action {
                Action::Key { sc, down } => {
                    send::key(*sc, *down);
                    held.retain(|k| k != sc);
                    if *down {
                        held.push(*sc);
                    }
                }
                Action::Button {
                    button,
                    down,
                    x,
                    y,
                    rel,
                } => {
                    let (px, py) = place(*x, *y, rel.as_ref());
                    send::button(*button, *down, px, py);
                    buttons.retain(|b| b != button);
                    if *down {
                        buttons.push(*button);
                    }
                }
                Action::Move { x, y } => send::move_to(*x, *y),
                Action::Wheel { delta, horizontal } => send::wheel(*delta, *horizontal, 0, 0),
                Action::Text(t) => send::text(t),
                // Another Keywright action (open an app, snap a window...).
                Action::Run(cmd) => {
                    let _ = notices.send(Notice::Command(cmd.clone()));
                }
                Action::WaitWindow(w) => match wait_window(w, abort) {
                    Some(true) => {}
                    Some(false) => {
                        let _ = notices.send(Notice::WaitExpired(w.target()));
                        aborted = true;
                        break 'outer;
                    }
                    None => {
                        aborted = true;
                        break 'outer;
                    }
                },
            }
        }
    }
    // Never leave a key or button stuck down.
    for sc in held.into_iter().rev() {
        send::key(sc, false);
    }
    for b in buttons {
        send::button_here(b, false);
    }
    aborted
}

/// Where to click: the recorded spot, or the same relative spot of the
/// window when it moved (same program in the foreground).
fn place(x: i32, y: i32, rel: Option<&(f32, f32, String)>) -> (i32, i32) {
    let Some((fx, fy, exe)) = rel else {
        return (x, y);
    };
    if let Some(h) = winutil::root_at(x, y)
        && winutil::exe_of(h).as_deref() == Some(exe.as_str())
    {
        return (x, y);
    }
    if let Some(h) = winutil::foreground()
        && winutil::exe_of(h).as_deref() == Some(exe.as_str())
    {
        let r = winutil::visible_rect(h);
        return (
            r.x + (fx * r.w as f32) as i32,
            r.y + (fy * r.h as f32) as i32,
        );
    }
    (x, y)
}
