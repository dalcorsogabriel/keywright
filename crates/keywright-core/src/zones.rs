//! Window geometry for module 3 (pure, physical pixels): edge snapping,
//! zone layouts, 9-region resize and keyboard moves between zones.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Rect {
        Rect { x, y, w, h }
    }
    pub fn right(&self) -> i32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> i32 {
        self.y + self.h
    }
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    /// Shrinks every side by `by` pixels.
    pub fn inset(&self, by: i32) -> Rect {
        Rect::new(
            self.x + by,
            self.y + by,
            (self.w - 2 * by).max(1),
            (self.h - 2 * by).max(1),
        )
    }
    fn frac(work: &Rect, x0: f32, y0: f32, x1: f32, y1: f32) -> Rect {
        let fx = |f: f32| work.x + (work.w as f32 * f).round() as i32;
        let fy = |f: f32| work.y + (work.h as f32 * f).round() as i32;
        Rect::new(fx(x0), fy(y0), fx(x1) - fx(x0), fy(y1) - fy(y0))
    }
}

/// Zone layouts offered in settings.
pub const LAYOUTS: &[&str] = &[
    "halves",
    "thirds",
    "sixty-forty",
    "forty-sixty",
    "quarters",
    "focus",
    "grid:3x2",
    "grid:4x2",
    "rows",
];

/// Zones of `layout` inside a monitor's work area, with `gap` between them.
pub fn layout(name: &str, work: Rect, gap: i32) -> Vec<Rect> {
    let f = |x0, y0, x1, y1| Rect::frac(&work, x0, y0, x1, y1);
    let zones = match name {
        "thirds" => vec![
            f(0.0, 0.0, 1.0 / 3.0, 1.0),
            f(1.0 / 3.0, 0.0, 2.0 / 3.0, 1.0),
            f(2.0 / 3.0, 0.0, 1.0, 1.0),
        ],
        "sixty-forty" => vec![f(0.0, 0.0, 0.6, 1.0), f(0.6, 0.0, 1.0, 1.0)],
        "forty-sixty" => vec![f(0.0, 0.0, 0.4, 1.0), f(0.4, 0.0, 1.0, 1.0)],
        "quarters" => vec![
            f(0.0, 0.0, 0.5, 0.5),
            f(0.5, 0.0, 1.0, 0.5),
            f(0.0, 0.5, 0.5, 1.0),
            f(0.5, 0.5, 1.0, 1.0),
        ],
        "focus" => vec![
            f(0.0, 0.0, 0.25, 1.0),
            f(0.25, 0.0, 0.75, 1.0),
            f(0.75, 0.0, 1.0, 1.0),
        ],
        "rows" => vec![f(0.0, 0.0, 1.0, 0.5), f(0.0, 0.5, 1.0, 1.0)],
        g if g.starts_with("grid:") => {
            let (c, r) = parse_grid(g).unwrap_or((2, 2));
            let mut v = Vec::new();
            for row in 0..r {
                for col in 0..c {
                    v.push(f(
                        col as f32 / c as f32,
                        row as f32 / r as f32,
                        (col + 1) as f32 / c as f32,
                        (row + 1) as f32 / r as f32,
                    ));
                }
            }
            v
        }
        _ => vec![f(0.0, 0.0, 0.5, 1.0), f(0.5, 0.0, 1.0, 1.0)],
    };
    if gap <= 0 {
        return zones;
    }
    let half = gap / 2;
    zones
        .into_iter()
        .map(|z| {
            // Outer edges get a full gap, shared edges half from each side.
            let l = if z.x == work.x { gap } else { half };
            let t = if z.y == work.y { gap } else { half };
            let r = if z.right() == work.right() { gap } else { half };
            let b = if z.bottom() == work.bottom() {
                gap
            } else {
                half
            };
            Rect::new(z.x + l, z.y + t, (z.w - l - r).max(1), (z.h - t - b).max(1))
        })
        .collect()
}

/// "grid:3x2" → (3 columns, 2 rows), each 1..=6.
pub fn parse_grid(name: &str) -> Option<(u32, u32)> {
    let (c, r) = name.strip_prefix("grid:")?.split_once('x')?;
    let (c, r): (u32, u32) = (c.trim().parse().ok()?, r.trim().parse().ok()?);
    ((1..=6).contains(&c) && (1..=6).contains(&r)).then_some((c, r))
}

/// Index of the zone under the point, if any.
pub fn zone_at(zones: &[Rect], x: i32, y: i32) -> Option<usize> {
    zones.iter().position(|z| z.contains(x, y))
}

/// What dropping a window at the cursor does near a screen edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Snap {
    Maximize,
    Rect(Rect),
}

/// Edge snapping: corners → quarters, left/right → halves, top → maximize.
pub fn snap_target(work: Rect, x: i32, y: i32, distance: i32) -> Option<Snap> {
    let left = x <= work.x + distance;
    let right = x >= work.right() - 1 - distance;
    let top = y <= work.y + distance;
    let bottom = y >= work.bottom() - 1 - distance;
    let corner = distance * 4; // corners are easier to hit along the side edges
    let near_top = y <= work.y + corner;
    let near_bottom = y >= work.bottom() - 1 - corner;
    let f = |x0, y0, x1, y1| Snap::Rect(Rect::frac(&work, x0, y0, x1, y1));
    match (
        left,
        right,
        top || (near_top && (left || right)),
        bottom || (near_bottom && (left || right)),
    ) {
        (true, _, true, _) => Some(f(0.0, 0.0, 0.5, 0.5)),
        (true, _, _, true) => Some(f(0.0, 0.5, 0.5, 1.0)),
        (_, true, true, _) => Some(f(0.5, 0.0, 1.0, 0.5)),
        (_, true, _, true) => Some(f(0.5, 0.5, 1.0, 1.0)),
        (true, _, _, _) => Some(f(0.0, 0.0, 0.5, 1.0)),
        (_, true, _, _) => Some(f(0.5, 0.0, 1.0, 1.0)),
        (_, _, true, _) => Some(Snap::Maximize),
        _ => None,
    }
}

/// Which edges a resize moves: -1 = left/top, 1 = right/bottom, 0 = none.
/// The window is split into a 3×3 grid; the middle cell moves the nearest
/// corner (so a resize always does something).
pub fn resize_region(win: Rect, x: i32, y: i32) -> (i8, i8) {
    let third = |pos: i32, start: i32, len: i32| -> i8 {
        let rel = (pos - start) as f32 / len.max(1) as f32;
        if rel < 1.0 / 3.0 {
            -1
        } else if rel > 2.0 / 3.0 {
            1
        } else {
            0
        }
    };
    let (mut h, mut v) = (third(x, win.x, win.w), third(y, win.y, win.h));
    if h == 0 && v == 0 {
        let (cx, cy) = win.center();
        h = if x < cx { -1 } else { 1 };
        v = if y < cy { -1 } else { 1 };
    }
    (h, v)
}

/// Applies a resize drag of (dx, dy) to `start` for the given region.
pub fn resize(start: Rect, region: (i8, i8), dx: i32, dy: i32, min_w: i32, min_h: i32) -> Rect {
    let mut r = start;
    match region.0 {
        -1 => {
            let w = (start.w - dx).max(min_w);
            r.x = start.right() - w;
            r.w = w;
        }
        1 => r.w = (start.w + dx).max(min_w),
        _ => {}
    }
    match region.1 {
        -1 => {
            let h = (start.h - dy).max(min_h);
            r.y = start.bottom() - h;
            r.h = h;
        }
        1 => r.h = (start.h + dy).max(min_h),
        _ => {}
    }
    r
}

/// When a maximized or snapped window is dragged, it returns to `normal`
/// size, keeping the cursor at the same relative horizontal position.
pub fn unsnap_under_cursor(current: Rect, normal_w: i32, normal_h: i32, x: i32, y: i32) -> Rect {
    let rel = (x - current.x) as f32 / current.w.max(1) as f32;
    let nx = x - (normal_w as f32 * rel).round() as i32;
    let ny = y - ((y - current.y).min(normal_h / 2)).max(0);
    Rect::new(nx, ny, normal_w, normal_h)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    Left,
    Right,
    Up,
    Down,
}

/// Keyboard to zone: the zone in `dir` from the window's current place.
/// A window not in a zone goes to the zone nearest its centre first.
pub fn neighbor_zone(zones: &[Rect], current: Rect, dir: Dir) -> Option<usize> {
    if zones.is_empty() {
        return None;
    }
    let (cx, cy) = current.center();
    let here = zones.iter().position(|z| close(*z, current));
    let Some(i) = here else {
        return zones
            .iter()
            .enumerate()
            .min_by_key(|(_, z)| {
                let (zx, zy) = z.center();
                (zx - cx).pow(2) + (zy - cy).pow(2)
            })
            .map(|(i, _)| i);
    };
    let (hx, hy) = zones[i].center();
    zones
        .iter()
        .enumerate()
        .filter(|(j, _)| *j != i)
        .filter(|(_, z)| {
            let (zx, zy) = z.center();
            match dir {
                Dir::Left => zx < hx,
                Dir::Right => zx > hx,
                Dir::Up => zy < hy,
                Dir::Down => zy > hy,
            }
        })
        .min_by_key(|(_, z)| {
            let (zx, zy) = z.center();
            let (along, across) = match dir {
                Dir::Left | Dir::Right => ((zx - hx).abs(), (zy - hy).abs()),
                Dir::Up | Dir::Down => ((zy - hy).abs(), (zx - hx).abs()),
            };
            along + 2 * across
        })
        .map(|(i, _)| i)
}

/// Maximize within zone: the zone that contains the window's centre.
pub fn containing_zone(zones: &[Rect], current: Rect) -> Option<usize> {
    let (cx, cy) = current.center();
    zone_at(zones, cx, cy)
}

/// Magnetic edges (AltSnap-style): moves `r` so that any of its edges within
/// `dist` pixels of a target edge sticks to it. Targets are the work area
/// edges and, optionally, the edges of other windows (`others`): a window's
/// left edge sticks to another's right edge (side by side) or left edge
/// (aligned), only where they overlap on the other axis.
pub fn magnet(r: Rect, work: Rect, others: &[Rect], dist: i32) -> Rect {
    let mut xs: Vec<(i32, bool)> = vec![(work.x, true), (work.right(), false)];
    let mut ys: Vec<(i32, bool)> = vec![(work.y, true), (work.bottom(), false)];
    for o in others {
        let overlap_y = o.y < r.bottom() + dist && o.bottom() > r.y - dist;
        let overlap_x = o.x < r.right() + dist && o.right() > r.x - dist;
        if overlap_y {
            xs.push((o.right(), true)); // our left to their right
            xs.push((o.x, false)); // our right to their left
            xs.push((o.x, true)); // aligned left
            xs.push((o.right(), false)); // aligned right
        }
        if overlap_x {
            ys.push((o.bottom(), true));
            ys.push((o.y, false));
            ys.push((o.y, true));
            ys.push((o.bottom(), false));
        }
    }
    let best = |start: i32, end: i32, targets: &[(i32, bool)]| -> i32 {
        let mut shift = 0;
        let mut found = dist + 1;
        for &(t, is_start) in targets {
            let d = if is_start { t - start } else { t - end };
            if d.abs() < found {
                found = d.abs();
                shift = d;
            }
        }
        if found <= dist { shift } else { 0 }
    };
    Rect::new(
        r.x + best(r.x, r.right(), &xs),
        r.y + best(r.y, r.bottom(), &ys),
        r.w,
        r.h,
    )
}

/// Magnet for a resize: only the edges being dragged move.
pub fn magnet_resize(r: Rect, region: (i8, i8), work: Rect, others: &[Rect], dist: i32) -> Rect {
    let mut xs = vec![work.x, work.right()];
    let mut ys = vec![work.y, work.bottom()];
    for o in others {
        if o.y < r.bottom() && o.bottom() > r.y {
            xs.extend([o.x, o.right()]);
        }
        if o.x < r.right() && o.right() > r.x {
            ys.extend([o.y, o.bottom()]);
        }
    }
    let near = |v: i32, targets: &[i32]| -> i32 {
        targets
            .iter()
            .copied()
            .filter(|t| (t - v).abs() <= dist)
            .min_by_key(|t| (t - v).abs())
            .unwrap_or(v)
    };
    let mut out = r;
    match region.0 {
        -1 => {
            let x = near(r.x, &xs);
            out.w = r.right() - x;
            out.x = x;
        }
        1 => out.w = near(r.right(), &xs) - r.x,
        _ => {}
    }
    match region.1 {
        -1 => {
            let y = near(r.y, &ys);
            out.h = r.bottom() - y;
            out.y = y;
        }
        1 => out.h = near(r.bottom(), &ys) - r.y,
        _ => {}
    }
    out
}

/// The window centred in the work area, keeping its size (shrunk to fit).
pub fn centered(r: Rect, work: Rect) -> Rect {
    let w = r.w.min(work.w);
    let h = r.h.min(work.h);
    Rect::new(work.x + (work.w - w) / 2, work.y + (work.h - h) / 2, w, h)
}

/// "Almost maximized": the work area with a margin of 4% on each side.
pub fn almost_maximized(work: Rect) -> Rect {
    let mx = work.w / 25;
    let my = work.h / 25;
    Rect::new(work.x + mx, work.y + my, work.w - 2 * mx, work.h - 2 * my)
}

/// Moves a window to another monitor keeping its relative place and size
/// (scaled when the monitors differ).
pub fn to_monitor(r: Rect, from: Rect, to: Rect) -> Rect {
    let sx = to.w as f32 / from.w.max(1) as f32;
    let sy = to.h as f32 / from.h.max(1) as f32;
    let w = ((r.w as f32 * sx).round() as i32).min(to.w);
    let h = ((r.h as f32 * sy).round() as i32).min(to.h);
    let x = to.x + ((r.x - from.x) as f32 * sx).round() as i32;
    let y = to.y + ((r.y - from.y) as f32 * sy).round() as i32;
    Rect::new(
        x.clamp(to.x, to.right() - w),
        y.clamp(to.y, to.bottom() - h),
        w,
        h,
    )
}

fn close(a: Rect, b: Rect) -> bool {
    (a.x - b.x).abs() <= 8
        && (a.y - b.y).abs() <= 8
        && (a.w - b.w).abs() <= 16
        && (a.h - b.h).abs() <= 16
}

#[cfg(test)]
mod tests {
    use super::*;

    // A 1366×768 laptop with a 40 px taskbar.
    const WORK: Rect = Rect::new(0, 0, 1366, 728);

    #[test]
    fn layouts_tile_the_work_area_without_gaps_or_overlap() {
        for name in LAYOUTS {
            let zones = layout(name, WORK, 0);
            let area: i64 = zones.iter().map(|z| i64::from(z.w) * i64::from(z.h)).sum();
            assert_eq!(area, 1366 * 728, "{name}");
        }
    }

    #[test]
    fn gaps_are_even_between_and_around_zones() {
        let z = layout("halves", WORK, 8);
        assert_eq!(z[0].x, 8);
        assert_eq!(z[1].x - z[0].right(), 8);
        assert_eq!(WORK.right() - z[1].right(), 8);
    }

    #[test]
    fn edge_snapping() {
        assert_eq!(
            snap_target(WORK, 0, 400, 24),
            Some(Snap::Rect(Rect::new(0, 0, 683, 728)))
        );
        assert_eq!(
            snap_target(WORK, 1365, 400, 24),
            Some(Snap::Rect(Rect::new(683, 0, 683, 728)))
        );
        assert_eq!(snap_target(WORK, 600, 0, 24), Some(Snap::Maximize));
        assert_eq!(
            snap_target(WORK, 0, 0, 24),
            Some(Snap::Rect(Rect::new(0, 0, 683, 364)))
        );
        // Near the bottom of the left edge → bottom-left quarter.
        assert_eq!(
            snap_target(WORK, 2, 700, 24),
            Some(Snap::Rect(Rect::new(0, 364, 683, 364)))
        );
        assert_eq!(snap_target(WORK, 600, 400, 24), None);
    }

    #[test]
    fn nine_region_resize() {
        let w = Rect::new(100, 100, 300, 300);
        assert_eq!(resize_region(w, 110, 110), (-1, -1));
        assert_eq!(resize_region(w, 390, 250), (1, 0));
        assert_eq!(resize_region(w, 250, 390), (0, 1));
        assert_eq!(resize_region(w, 240, 240), (-1, -1)); // centre → nearest corner
        let r = resize(w, (-1, 0), -50, 0, 100, 100);
        assert_eq!(r, Rect::new(50, 100, 350, 300));
        let r = resize(w, (1, 1), -500, -500, 120, 90);
        assert_eq!((r.w, r.h), (120, 90));
        assert_eq!((r.x, r.y), (100, 100));
        let r = resize(w, (-1, -1), 500, 500, 120, 90);
        assert_eq!((r.right(), r.bottom()), (400, 400));
    }

    #[test]
    fn keyboard_moves_between_zones() {
        let zones = layout("thirds", WORK, 0);
        assert_eq!(neighbor_zone(&zones, zones[1], Dir::Left), Some(0));
        assert_eq!(neighbor_zone(&zones, zones[1], Dir::Right), Some(2));
        assert_eq!(neighbor_zone(&zones, zones[0], Dir::Left), None);
        // Floating window near the right goes to the right zone first.
        assert_eq!(
            neighbor_zone(&zones, Rect::new(1000, 100, 200, 200), Dir::Left),
            Some(2)
        );
        let q = layout("quarters", WORK, 0);
        assert_eq!(neighbor_zone(&q, q[0], Dir::Down), Some(2));
        assert_eq!(containing_zone(&q, Rect::new(700, 400, 100, 100)), Some(3));
    }

    #[test]
    fn grid_layouts() {
        assert_eq!(parse_grid("grid:3x2"), Some((3, 2)));
        assert_eq!(parse_grid("grid:9x2"), None);
        assert_eq!(layout("grid:3x2", WORK, 0).len(), 6);
    }

    #[test]
    fn magnet_sticks_to_screen_edges_and_neighbours() {
        // 10 px from the left edge → sticks.
        let r = magnet(Rect::new(10, 100, 400, 300), WORK, &[], 18);
        assert_eq!(r.x, 0);
        // 30 px away → free.
        let r = magnet(Rect::new(30, 100, 400, 300), WORK, &[], 18);
        assert_eq!(r.x, 30);
        // Right edge near the right of the screen.
        let r = magnet(Rect::new(960, 100, 400, 300), WORK, &[], 18);
        assert_eq!(r.right(), 1366);
        // Side by side with another window.
        let other = Rect::new(500, 80, 300, 400);
        let r = magnet(Rect::new(805, 120, 200, 200), WORK, &[other], 18);
        assert_eq!(r.x, 800);
        // Same window, far below (no vertical overlap) → no pull.
        let r = magnet(Rect::new(805, 600, 200, 100), WORK, &[other], 18);
        assert_eq!(r.x, 805);
    }

    #[test]
    fn magnet_on_resize_moves_only_dragged_edges() {
        let r = magnet_resize(Rect::new(100, 100, 1255, 300), (1, 0), WORK, &[], 18);
        assert_eq!(r.right(), 1366);
        assert_eq!(r.x, 100);
    }

    #[test]
    fn centre_almost_max_and_monitor_moves() {
        let c = centered(Rect::new(0, 0, 400, 300), WORK);
        assert_eq!((c.x, c.y), (483, 214));
        let a = almost_maximized(WORK);
        assert!(a.x > 0 && a.right() < 1366);
        let second = Rect::new(1366, 0, 1920, 1040);
        let m = to_monitor(Rect::new(0, 0, 683, 728), WORK, second);
        assert_eq!(m.x, 1366);
        assert!(m.w > 683);
    }

    #[test]
    fn unsnapping_keeps_the_grab_point() {
        let r = unsnap_under_cursor(Rect::new(0, 0, 1366, 728), 800, 600, 683, 10);
        assert_eq!(r.w, 800);
        assert_eq!(r.x, 683 - 400);
        assert_eq!(r.y, 0);
    }
}
