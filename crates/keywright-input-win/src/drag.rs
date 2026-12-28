//! Module 3: window gestures with a modifier held (Left Alt by default).
//!
//! * Modifier + left drag moves the window. Near a screen edge it snaps
//!   (halves, quarters, top = maximize); with Shift it drops into a zone.
//!   Its edges stick to the screen edges and to other windows ("magnet")
//!   when they come within a few pixels.
//! * Modifier + right drag resizes from the nearest of 9 regions; the
//!   moving edges stick the same way.
//! * Esc or the other mouse button during a drag puts the window back.
//! * Modifier + click without a drag reaches the app (click-through);
//!   a double click maximizes or restores.
//! * Modifier + middle click runs the configured action (always on top by
//!   default); modifier + wheel changes opacity or the volume.
//! * After a gesture, releasing Alt/Win would open a menu or Start; the
//!   hook masks that with an unassigned key.
//!
//! The hook thread never waits for another app: a drag hands its positions
//! to a worker (see [`crate::mover`]), other calls are asynchronous, and hung
//! or elevated windows are skipped, so a frozen app can never stall input.
//! No DLL is injected into other processes (D-004).

use std::collections::HashMap;
use std::time::{Duration, Instant};

use keywright_core::macros::Button;
use keywright_core::zones::{self, Rect, Snap};
use windows::Win32::Foundation::HWND;

use crate::mover::{End, Mover};
use crate::overlay::Overlay;
use crate::{Notice, WindowOptions, send, winutil};

const DRAG_THRESHOLD: i32 = 4;
const MIN_W: i32 = 160;
const MIN_H: i32 = 100;
const DOUBLE_CLICK: Duration = Duration::from_millis(450);
/// Other windows considered by the magnet (topmost first).
const MAGNET_WINDOWS: usize = 24;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Move,
    Resize((i8, i8)),
}

struct Gesture {
    button: Button,
    kind: Kind,
    hwnd: HWND,
    start: (i32, i32),
    /// Window rectangle (with invisible borders) when the gesture began.
    start_rect: Rect,
    /// Where the window was before anything happened (for Esc).
    original: Rect,
    was_maximized: bool,
    margins: (i32, i32, i32, i32),
    dragging: bool,
    /// Moves the window once the drag has begun.
    mover: Option<Mover>,
    target: Option<Snap>,
    /// Visible frames of the other windows the magnet can stick to.
    others: Vec<Rect>,
}

pub struct Drag {
    pub opts: WindowOptions,
    gesture: Option<Gesture>,
    overlay: Overlay,
    /// Size before we snapped a window, to restore it when dragged out.
    pre_snap: HashMap<isize, (i32, i32)>,
    /// Swallow the matching button-up of a swallowed button-down.
    swallow_up: Vec<Button>,
    /// A gesture happened while the modifier was held: mask its release.
    pub mask_pending: bool,
    last_click: Option<(isize, Instant)>,
    /// Windows we made topmost and coloured, to undo the colour.
    bordered: Vec<isize>,
}

/// What the mouse hook should do with the event.
pub enum Decision {
    Pass,
    Swallow,
}

fn to_visible(w: Rect, m: (i32, i32, i32, i32)) -> Rect {
    Rect::new(w.x + m.0, w.y + m.1, w.w - m.0 - m.2, w.h - m.1 - m.3)
}

fn to_window(v: Rect, m: (i32, i32, i32, i32)) -> Rect {
    Rect::new(v.x - m.0, v.y - m.1, v.w + m.0 + m.2, v.h + m.1 + m.3)
}

impl Drag {
    pub fn new(opts: WindowOptions) -> Drag {
        let accent = opts.accent;
        Drag {
            opts,
            gesture: None,
            overlay: Overlay::new(accent),
            pre_snap: HashMap::new(),
            swallow_up: Vec::new(),
            mask_pending: false,
            last_click: None,
            bordered: Vec::new(),
        }
    }

    pub fn set_options(&mut self, opts: WindowOptions) {
        self.overlay.set_accent(opts.accent);
        if !opts.topmost_border {
            for h in self.bordered.drain(..) {
                winutil::set_border_color(winutil::from_raw(h), None);
            }
        }
        self.opts = opts;
    }

    pub fn active(&self) -> bool {
        self.gesture.is_some()
    }

    /// True when the configured modifier is physically held.
    pub fn modifier_held(&self, alt: bool, win: bool) -> bool {
        self.opts.enabled
            && (self.opts.use_alt || self.opts.use_win)
            && (!self.opts.use_alt || alt)
            && (!self.opts.use_win || win)
    }

    fn target_window(
        &self,
        x: i32,
        y: i32,
        notices: &crossbeam_channel::Sender<Notice>,
    ) -> Option<HWND> {
        let h = winutil::root_at(x, y)?;
        if winutil::is_shell(h) || !winutil::is_usable(h) {
            return None;
        }
        let exe = winutil::exe_of(h).unwrap_or_default();
        // Keywright's own windows (settings, shelf, mixer…) move like any
        // other; the hook thread never waits on our own UI thread.
        if self.opts.exclude.contains(&exe) {
            return None;
        }
        if self.opts.skip_fullscreen && winutil::is_fullscreen(h) {
            return None; // games and full-screen video keep Alt+click
        }
        if !winutil::can_control(h) {
            let _ = notices.send(Notice::WindowDenied(exe));
            return None;
        }
        Some(h)
    }

    pub fn button_down(
        &mut self,
        button: Button,
        x: i32,
        y: i32,
        held: bool,
        notices: &crossbeam_channel::Sender<Notice>,
    ) -> Decision {
        // Its release was lost: this press is a new one.
        self.swallow_up.retain(|b| *b != button);
        // The other button during a drag: put the window back.
        if let Some(g) = self.gesture.as_ref()
            && g.button != button
        {
            self.abort();
            self.swallow_up.push(button);
            return Decision::Swallow;
        }
        if !held || self.gesture.is_some() {
            return Decision::Pass;
        }
        match button {
            Button::Middle => {
                if self.opts.middle_action == "none" {
                    return Decision::Pass;
                }
                let Some(h) = self.target_window(x, y, notices) else {
                    return Decision::Pass;
                };
                let action = self.opts.middle_action.clone();
                self.window_action(h, &action);
                self.swallow_up.push(Button::Middle);
                self.mask_pending = true;
                Decision::Swallow
            }
            Button::Left | Button::Right => {
                let Some(h) = self.target_window(x, y, notices) else {
                    return Decision::Pass;
                };
                let start_rect = winutil::window_rect(h);
                let kind = if button == Button::Left {
                    Kind::Move
                } else {
                    Kind::Resize(zones::resize_region(winutil::visible_rect(h), x, y))
                };
                self.gesture = Some(Gesture {
                    button,
                    kind,
                    hwnd: h,
                    start: (x, y),
                    start_rect,
                    original: start_rect,
                    was_maximized: winutil::is_maximized(h),
                    margins: winutil::frame_margins(h),
                    dragging: false,
                    mover: None,
                    target: None,
                    others: Vec::new(),
                });
                self.mask_pending = true;
                Decision::Swallow
            }
            _ => Decision::Pass,
        }
    }

    /// Runs a named window action (middle click, or a shortcut).
    pub fn window_action(&mut self, h: HWND, action: &str) {
        match action {
            "topmost" => {
                let on = winutil::toggle_topmost(h);
                if self.opts.topmost_border {
                    let raw = winutil::to_raw(h);
                    winutil::set_border_color(h, on.then_some(self.opts.accent));
                    self.bordered.retain(|b| *b != raw);
                    if on {
                        self.bordered.push(raw);
                    }
                }
            }
            "maximize" => {
                if winutil::is_maximized(h) {
                    winutil::restore(h);
                } else {
                    winutil::maximize(h);
                }
            }
            "minimize" => winutil::minimize(h),
            "lower" => winutil::lower(h),
            "close" => winutil::close(h),
            "center" => {
                if winutil::is_maximized(h) {
                    winutil::restore(h);
                }
                let m = winutil::frame_margins(h);
                let v = winutil::visible_rect(h);
                let c = zones::centered(v, winutil::work_area_of(h));
                winutil::place_visible(h, c, m, true);
            }
            _ => {}
        }
    }

    /// Shift drops into a zone; Ctrl turns the magnet off for free placement.
    pub fn moved(&mut self, x: i32, y: i32, shift: bool, free: bool) {
        let opts = &self.opts;
        let Some(g) = self.gesture.as_mut() else {
            return;
        };
        let (dx, dy) = (x - g.start.0, y - g.start.1);
        if !g.dragging {
            if dx.abs() < DRAG_THRESHOLD && dy.abs() < DRAG_THRESHOLD {
                return;
            }
            g.dragging = true;
            if opts.magnet && opts.magnet_windows {
                g.others = winutil::snap_targets(g.hwnd, MAGNET_WINDOWS);
            }
            let mover = Mover::start(g.hwnd, g.kind == Kind::Move && g.was_maximized);
            if g.kind == Kind::Move {
                let key = winutil::to_raw(g.hwnd);
                let remembered = self.pre_snap.remove(&key);
                if g.was_maximized || remembered.is_some() {
                    let (nw, nh) = remembered.unwrap_or_else(|| winutil::normal_size(g.hwnd));
                    let r = zones::unsnap_under_cursor(
                        winutil::window_rect(g.hwnd),
                        nw,
                        nh,
                        g.start.0,
                        g.start.1,
                    );
                    mover.move_and_size(r);
                    g.start_rect = r;
                }
            }
            g.mover = Some(mover);
        }
        let dist = if opts.magnet && !free {
            opts.magnet_distance.clamp(0, 64)
        } else {
            0
        };
        match g.kind {
            Kind::Move => {
                let work = winutil::work_area_at(x, y);
                let moved = Rect::new(
                    g.start_rect.x + dx,
                    g.start_rect.y + dy,
                    g.start_rect.w,
                    g.start_rect.h,
                );
                let placed = if dist > 0 {
                    let v = zones::magnet(to_visible(moved, g.margins), work, &g.others, dist);
                    to_window(v, g.margins)
                } else {
                    moved
                };
                if let Some(m) = &g.mover {
                    m.move_to(placed);
                }
                g.target = if shift {
                    let zs = zones::layout(&opts.zones, work, opts.zone_gap);
                    zones::zone_at(&zs, x, y).map(|i| Snap::Rect(zs[i]))
                } else if opts.edge_snap {
                    zones::snap_target(work, x, y, opts.snap_distance)
                } else {
                    None
                };
                match g.target {
                    Some(Snap::Rect(r)) => self.overlay.show(r),
                    Some(Snap::Maximize) => self.overlay.show(work),
                    None => self.overlay.hide(),
                }
            }
            Kind::Resize(region) => {
                let r = zones::resize(g.start_rect, region, dx, dy, MIN_W, MIN_H);
                let r = if dist > 0 {
                    let work = winutil::work_area_of(g.hwnd);
                    let v = zones::magnet_resize(
                        to_visible(r, g.margins),
                        region,
                        work,
                        &g.others,
                        dist,
                    );
                    let w = to_window(v, g.margins);
                    if w.w >= MIN_W && w.h >= MIN_H { w } else { r }
                } else {
                    r
                };
                if let Some(m) = &g.mover {
                    m.move_and_size(r);
                }
            }
        }
    }

    pub fn button_up(&mut self, button: Button, x: i32, y: i32) -> Decision {
        if let Some(i) = self.swallow_up.iter().position(|b| *b == button) {
            self.swallow_up.remove(i);
            return Decision::Swallow;
        }
        let Some(g) = self.gesture.take_if(|g| g.button == button) else {
            return Decision::Pass;
        };
        self.overlay.hide();
        if !g.dragging {
            let raw = winutil::to_raw(g.hwnd);
            if button == Button::Left && self.opts.double_click_maximize {
                let double = self
                    .last_click
                    .take()
                    .is_some_and(|(h, t)| h == raw && t.elapsed() < DOUBLE_CLICK);
                if double {
                    self.window_action(g.hwnd, "maximize");
                    return Decision::Swallow;
                }
                self.last_click = Some((raw, Instant::now()));
            }
            // Click-through: the app gets the click we held back.
            if self.opts.click_through {
                send::button(button, true, x, y);
                send::button(button, false, x, y);
            }
            return Decision::Swallow;
        }
        self.last_click = None;
        if g.target.is_some() {
            self.pre_snap
                .retain(|h, _| winutil::exists(winutil::from_raw(*h)));
        }
        let end = match g.target {
            Some(Snap::Maximize) => {
                self.pre_snap
                    .insert(winutil::to_raw(g.hwnd), (g.start_rect.w, g.start_rect.h));
                End::Maximize
            }
            Some(Snap::Rect(r)) => {
                self.pre_snap
                    .insert(winutil::to_raw(g.hwnd), (g.start_rect.w, g.start_rect.h));
                End::Place(to_window(r, g.margins))
            }
            None => End::Stay,
        };
        if let Some(m) = g.mover {
            m.finish(end);
        }
        Decision::Swallow
    }

    /// Modifier + wheel over a window: opacity, or the volume.
    pub fn wheel(
        &mut self,
        delta: i32,
        x: i32,
        y: i32,
        held: bool,
        notices: &crossbeam_channel::Sender<Notice>,
    ) -> Decision {
        if !held || self.gesture.is_some() {
            return Decision::Pass;
        }
        let up = delta > 0;
        match self.opts.wheel_action.as_str() {
            "volume" => {
                let _ = notices.send(Notice::Volume(if up { 1 } else { -1 }));
                self.mask_pending = true;
                Decision::Swallow
            }
            "opacity" => match self.target_window(x, y, notices) {
                Some(h) => {
                    let step = i32::from(self.opts.transparency_step);
                    winutil::adjust_opacity(h, if up { step } else { -step });
                    self.mask_pending = true;
                    Decision::Swallow
                }
                None => Decision::Pass,
            },
            _ => Decision::Pass,
        }
    }

    /// The modifier was released mid-gesture: leave the window where it is.
    /// The app never saw the button go down, so it must not see it come up
    /// (a right button would open a menu).
    pub fn cancel(&mut self) {
        if let Some(g) = self.gesture.take() {
            self.overlay.hide();
            self.swallow_up.push(g.button);
        }
    }

    /// Esc or the other button: put the window back where it started.
    /// Returns true when a gesture was aborted.
    pub fn abort(&mut self) -> bool {
        let Some(g) = self.gesture.take() else {
            return false;
        };
        self.overlay.hide();
        if let Some(m) = g.mover {
            m.finish(if g.was_maximized {
                End::BackToMaximized
            } else {
                End::Place(g.original)
            });
        }
        if !self.swallow_up.contains(&g.button) {
            self.swallow_up.push(g.button);
        }
        true
    }

    pub fn clear_cache(&mut self) {
        self.pre_snap.clear();
        self.overlay.hide();
        self.gesture = None;
        self.swallow_up.clear();
        self.last_click = None;
        winutil::forget_processes();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn visible_window_round_trip() {
        let m = (7, 0, 7, 7);
        let w = Rect::new(100, 50, 814, 607);
        let v = to_visible(w, m);
        assert_eq!(v, Rect::new(107, 50, 800, 600));
        assert_eq!(to_window(v, m), w);
    }
}
