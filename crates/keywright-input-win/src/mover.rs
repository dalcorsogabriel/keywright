//! Moves the window being dragged at the pace its app can follow (D-045).
//!
//! A mouse reports up to 1000 positions a second, and some apps (Chromium
//! ones above all) need several milliseconds for each. Sent one by one they
//! pile up in the app's queue and the window trails behind the pointer,
//! replaying the whole path. Here only the newest position waits: a worker
//! thread hands it over, waits until the app has taken it and the screen has
//! been drawn, and then looks at where the pointer is by now.
//!
//! The hook thread only writes to a slot and never waits. Each drag has its
//! own worker, so an app that stops answering holds up nobody else.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use keywright_core::zones::Rect;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::DwmFlush;

use crate::winutil;

/// How a drag ends.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum End {
    /// Stay at the last position.
    Stay,
    Maximize,
    /// Go to this rectangle (window coordinates) instead.
    Place(Rect),
    /// Forget the last position and maximize where it was.
    BackToMaximized,
}

#[derive(Default)]
struct Slot {
    /// Newest position, and whether the size matters too.
    next: Option<(Rect, bool)>,
    end: Option<End>,
}

impl Slot {
    fn put(&mut self, r: Rect, size: bool) {
        // A size not applied yet must survive a later plain move.
        let size = size || self.next.is_some_and(|(_, s)| s);
        self.next = Some((r, size));
    }
}

type Shared = Arc<(Mutex<Slot>, Condvar)>;

fn lock(s: &Mutex<Slot>) -> MutexGuard<'_, Slot> {
    s.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct Mover {
    shared: Shared,
}

impl Mover {
    /// Starts the worker. `restore`: the window is maximized and must come
    /// back to its normal state first.
    pub fn start(h: HWND, restore: bool) -> Mover {
        let shared: Shared = Arc::default();
        let raw = winutil::to_raw(h);
        let theirs = shared.clone();
        // Without a thread the window stays put; the drag itself goes on.
        let _ = std::thread::Builder::new()
            .name("keywright-mover".into())
            .spawn(move || work(winutil::from_raw(raw), restore, &theirs));
        Mover { shared }
    }

    pub fn move_to(&self, r: Rect) {
        self.put(r, false);
    }

    pub fn move_and_size(&self, r: Rect) {
        self.put(r, true);
    }

    fn put(&self, r: Rect, size: bool) {
        lock(&self.shared.0).put(r, size);
        self.shared.1.notify_one();
    }

    pub fn finish(self, end: End) {
        lock(&self.shared.0).end = Some(end);
        // Dropping wakes the worker.
    }
}

impl Drop for Mover {
    fn drop(&mut self) {
        lock(&self.shared.0).end.get_or_insert(End::Stay);
        self.shared.1.notify_one();
    }
}

fn work(h: HWND, restore: bool, shared: &Shared) {
    if restore {
        winutil::restore(h);
        // Asynchronous: a position set before it is done would be lost.
        let begun = Instant::now();
        while winutil::is_maximized(h) && begun.elapsed() < Duration::from_millis(400) {
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    loop {
        let (next, end) = {
            let mut s = lock(&shared.0);
            while s.next.is_none() && s.end.is_none() {
                s = shared.1.wait(s).unwrap_or_else(PoisonError::into_inner);
            }
            (s.next.take(), s.end)
        };
        let next = match end {
            Some(End::Place(r)) => Some((r, true)),
            Some(End::BackToMaximized) => None,
            _ => next,
        };
        if let Some((r, size)) = next {
            winutil::place_and_wait(h, r, size);
        }
        match end {
            Some(End::Maximize | End::BackToMaximized) => winutil::maximize(h),
            Some(_) => {}
            None => {
                // More than one move per drawn frame is never seen.
                // SAFETY: no arguments; waits for the next composition.
                if unsafe { DwmFlush() }.is_err() {
                    std::thread::sleep(Duration::from_millis(8));
                }
                continue;
            }
        }
        return;
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::mpsc;

    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DefWindowProcW, DispatchMessageW, GetMessageW, MSG, PostMessageW,
        PostQuitMessage, RegisterClassW, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOSIZE,
        SWP_NOZORDER, SetWindowPos, WINDOW_EX_STYLE, WM_CLOSE, WM_WINDOWPOSCHANGED, WNDCLASSW,
        WS_POPUP,
    };
    use windows::core::w;

    use super::*;

    #[test]
    fn only_the_newest_position_waits_and_a_size_is_kept() {
        let mut s = Slot::default();
        s.put(Rect::new(0, 0, 10, 10), true);
        s.put(Rect::new(5, 5, 10, 10), false);
        assert_eq!(s.next, Some((Rect::new(5, 5, 10, 10), true)));
        s.next = None;
        s.put(Rect::new(6, 6, 10, 10), false);
        assert_eq!(s.next, Some((Rect::new(6, 6, 10, 10), false)));
    }

    static MOVES: AtomicU32 = AtomicU32::new(0);

    /// An app that needs 20 ms for every position it is given.
    unsafe extern "system" fn slow(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        match m {
            WM_WINDOWPOSCHANGED => {
                MOVES.fetch_add(1, Ordering::SeqCst);
                std::thread::sleep(Duration::from_millis(20));
                LRESULT(0)
            }
            WM_CLOSE => {
                // SAFETY: ends this thread's loop.
                unsafe { PostQuitMessage(0) };
                LRESULT(0)
            }
            // SAFETY: default handling with the same arguments.
            _ => unsafe { DefWindowProcW(h, m, w, l) },
        }
    }

    fn slow_window() -> HWND {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY: a window with its own loop on this thread.
            unsafe {
                let class = WNDCLASSW {
                    lpfnWndProc: Some(slow),
                    lpszClassName: w!("KeywrightSlowTest"),
                    ..Default::default()
                };
                RegisterClassW(&class);
                let h = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("KeywrightSlowTest"),
                    w!("slow"),
                    WS_POPUP,
                    0,
                    0,
                    200,
                    150,
                    None,
                    None,
                    None,
                    None,
                )
                .unwrap();
                tx.send(winutil::to_raw(h)).unwrap();
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    DispatchMessageW(&msg);
                }
            }
        });
        winutil::from_raw(rx.recv().unwrap())
    }

    /// Time until the window is at x, after the last position was given.
    fn arrives(h: HWND, x: i32) -> Duration {
        let begun = Instant::now();
        while winutil::window_rect(h).x != x && begun.elapsed() < Duration::from_secs(10) {
            std::thread::sleep(Duration::from_millis(1));
        }
        begun.elapsed()
    }

    #[test]
    fn a_slow_app_does_not_trail_behind_the_pointer() {
        let h = slow_window();
        // Every position on its own, as before D-045.
        for x in 1..=100 {
            let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
            // SAFETY: plain SetWindowPos on the test window.
            unsafe { SetWindowPos(h, None, x, 0, 0, 0, flags) }.unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
        let queued = arrives(h, 100);
        // The same drag through the mover.
        MOVES.store(0, Ordering::SeqCst);
        let m = Mover::start(h, false);
        for x in 101..=200 {
            m.move_to(Rect::new(x, 0, 200, 150));
            std::thread::sleep(Duration::from_millis(2));
        }
        m.finish(End::Stay);
        let paced = arrives(h, 200);
        let moves = MOVES.load(Ordering::SeqCst);
        let end_x = winutil::window_rect(h).x;
        // SAFETY: closes the test window.
        unsafe {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        println!("slow app: one by one {queued:?} behind, paced {paced:?} behind, {moves} moves");
        assert_eq!(end_x, 200);
        assert!(moves < 60, "{moves} moves reached the app");
        assert!(
            paced < Duration::from_millis(250),
            "still {paced:?} behind (one by one: {queued:?})"
        );
        assert!(queued > paced * 3, "one by one {queued:?}, paced {paced:?}");
    }
}
