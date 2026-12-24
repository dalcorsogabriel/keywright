//! Timers of the input thread.
//!
//! Without a window, `SetTimer` ignores the id it is given and makes up its
//! own; only that one arrives in `WM_TIMER` and only that one can be killed.
//! Keywright once waited for ids of its own choosing: nothing timed ever
//! fired (holding Hyper for the sheet, holding a button for the ring, the
//! limit of a recording) and every abandoned timer kept ticking until the
//! app closed. This type keeps the id Windows hands out.

use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

/// One timer on the thread that sets it. Repeats until stopped.
#[derive(Default)]
pub struct Timer {
    id: usize,
}

impl Timer {
    /// Starts the timer, or restarts it with a new interval.
    pub fn set(&mut self, ms: u32) {
        // SAFETY: a thread timer on the current thread; passing the id of a
        // running one replaces it.
        self.id = unsafe { SetTimer(None, self.id, ms.max(1), None) };
    }

    pub fn stop(&mut self) {
        if self.id != 0 {
            // SAFETY: the id came from `SetTimer` on this thread.
            unsafe {
                let _ = KillTimer(None, self.id);
            }
            self.id = 0;
        }
    }

    /// The `WM_TIMER` message with this id belongs to this timer.
    pub fn is(&self, id: usize) -> bool {
        self.id != 0 && self.id == id
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows::Win32::UI::WindowsAndMessaging::{MSG, PM_REMOVE, PeekMessageW, WM_TIMER};

    use super::*;

    /// Ids of the timer messages this thread gets within `ms`.
    fn fired(ms: u64) -> Vec<usize> {
        let begun = Instant::now();
        let mut ids = Vec::new();
        while begun.elapsed() < Duration::from_millis(ms) {
            let mut msg = MSG::default();
            // SAFETY: reads this thread's own queue.
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                if msg.message == WM_TIMER {
                    ids.push(msg.wParam.0);
                }
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        ids
    }

    #[test]
    fn a_timer_is_recognized_replaced_and_stopped() {
        let (mut a, mut b) = (Timer::default(), Timer::default());
        assert!(!a.is(0));
        a.set(20);
        b.set(5000);
        assert!(fired(200).iter().any(|id| a.is(*id) && !b.is(*id)));
        // Set again: still one timer, now slower.
        for _ in 0..50 {
            a.set(5000);
        }
        assert_eq!(fired(100), Vec::<usize>::new());
        a.set(20);
        assert!(fired(200).iter().all(|id| a.is(*id)));
        a.stop();
        b.stop();
        fired(30); // one may already have been queued
        assert_eq!(fired(100), Vec::<usize>::new());
    }
}
