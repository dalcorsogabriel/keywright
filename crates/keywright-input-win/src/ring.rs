//! Holding a mouse button for the ring. The button is kept back until it is
//! clear what the user wants: a quick click or a drag is handed to the app
//! as if nothing had happened; holding still opens the ring.

use crossbeam_channel::Sender;
use keywright_core::macros::Button;
use keywright_core::ring::slice;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

use crate::{Notice, RingOptions, send, winutil};

pub const TIMER_RING: usize = 0x7A_1D;
/// Moving further than this before the ring opens is a drag.
const DRAG_PX: i32 = 6;

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Idle,
    /// Button down and kept back, waiting for the hold time.
    Pressed(i32, i32),
    Open {
        x: i32,
        y: i32,
        slice: Option<usize>,
    },
    /// Closed with Esc: only the release is left to swallow.
    Cancelled,
}

pub struct Ring {
    opts: RingOptions,
    phase: Phase,
}

impl Ring {
    pub fn new() -> Ring {
        Ring {
            opts: RingOptions::default(),
            phase: Phase::Idle,
        }
    }

    pub fn set_options(&mut self, o: RingOptions, notices: &Sender<Notice>) {
        self.reset(notices);
        self.opts = o;
    }

    /// Back to idle, closing an open ring.
    pub fn reset(&mut self, notices: &Sender<Notice>) {
        if matches!(self.phase, Phase::Open { .. }) {
            let _ = notices.send(Notice::RingPick(None));
        }
        self.stop_timer();
        self.phase = Phase::Idle;
    }

    /// `free`: nothing else wants the button (no gesture, recording, pause).
    /// True swallows the event.
    pub fn down(
        &mut self,
        b: Button,
        x: i32,
        y: i32,
        free: bool,
        notices: &Sender<Notice>,
    ) -> bool {
        if self.opts.button != Some(b) {
            return false;
        }
        // A press while open means its release was lost (the lock screen).
        self.reset(notices);
        if !free
            || self.opts.items == 0
            || winutil::foreground().is_some_and(winutil::is_fullscreen)
        {
            return false;
        }
        self.phase = Phase::Pressed(x, y);
        // SAFETY: thread timer on the current thread.
        unsafe {
            SetTimer(None, TIMER_RING, self.opts.hold_ms, None);
        }
        true
    }

    pub fn moved(&mut self, x: i32, y: i32, notices: &Sender<Notice>) {
        match self.phase {
            Phase::Pressed(sx, sy) if (x - sx).abs() > DRAG_PX || (y - sy).abs() > DRAG_PX => {
                // A drag: the app gets the press now and the rest directly.
                self.stop_timer();
                self.phase = Phase::Idle;
                if let Some(b) = self.opts.button {
                    send::button_here(b, true);
                }
            }
            Phase::Open {
                x: cx,
                y: cy,
                slice: old,
            } => {
                let now = slice(x - cx, y - cy, self.opts.items, self.opts.dead_zone);
                if now != old {
                    self.phase = Phase::Open {
                        x: cx,
                        y: cy,
                        slice: now,
                    };
                    let _ = notices.send(Notice::RingHover(now));
                }
            }
            _ => {}
        }
    }

    /// True swallows the event.
    pub fn up(&mut self, b: Button, x: i32, y: i32, notices: &Sender<Notice>) -> bool {
        if self.opts.button != Some(b) {
            return false;
        }
        match std::mem::replace(&mut self.phase, Phase::Idle) {
            Phase::Idle => false,
            Phase::Pressed(..) => {
                // A plain click, handed over whole.
                self.stop_timer();
                send::button_here(b, true);
                send::button_here(b, false);
                true
            }
            Phase::Open { x: cx, y: cy, .. } => {
                let pick = slice(x - cx, y - cy, self.opts.items, self.opts.dead_zone);
                let _ = notices.send(Notice::RingPick(pick));
                true
            }
            Phase::Cancelled => true,
        }
    }

    /// The hold time passed.
    pub fn due(&mut self, notices: &Sender<Notice>) {
        self.stop_timer();
        if let Phase::Pressed(x, y) = self.phase {
            self.phase = Phase::Open { x, y, slice: None };
            let _ = notices.send(Notice::RingOpen { x, y });
        }
    }

    /// Esc: closes an open ring without running anything.
    pub fn cancel(&mut self, notices: &Sender<Notice>) -> bool {
        if !matches!(self.phase, Phase::Open { .. }) {
            return false;
        }
        self.phase = Phase::Cancelled;
        let _ = notices.send(Notice::RingPick(None));
        true
    }

    fn stop_timer(&self) {
        // SAFETY: thread timer on the current thread; killing a timer that
        // does not exist is harmless.
        unsafe {
            let _ = KillTimer(None, TIMER_RING);
        }
    }
}
