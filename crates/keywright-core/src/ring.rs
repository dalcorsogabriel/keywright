//! The mouse ring: hold a button, move towards an action, release.

/// Most actions the ring can hold.
pub const MAX_ITEMS: usize = 8;

/// The slice the pointer is in, counted clockwise from the top, or `None`
/// inside the dead zone in the middle (releasing there cancels).
pub fn slice(dx: i32, dy: i32, items: usize, dead_zone: i32) -> Option<usize> {
    if items == 0 || i64::from(dx).pow(2) + i64::from(dy).pow(2) < i64::from(dead_zone).pow(2) {
        return None;
    }
    let step = std::f64::consts::TAU / items as f64;
    // 0 at the top, growing clockwise (screen y points down).
    let angle = f64::from(dx).atan2(f64::from(-dy));
    let turned = (angle + step / 2.0).rem_euclid(std::f64::consts::TAU);
    Some(((turned / step) as usize).min(items - 1))
}

/// Centre of slice `i` on a circle of radius `r`, relative to the middle.
pub fn position(i: usize, items: usize, r: f32) -> (f32, f32) {
    let a = std::f32::consts::TAU * i as f32 / items.max(1) as f32;
    (r * a.sin(), -r * a.cos())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slices_start_at_the_top_and_go_clockwise() {
        assert_eq!(slice(0, -100, 4, 30), Some(0));
        assert_eq!(slice(100, 0, 4, 30), Some(1));
        assert_eq!(slice(0, 100, 4, 30), Some(2));
        assert_eq!(slice(-100, 0, 4, 30), Some(3));
        // Just left of the top still belongs to the first slice.
        assert_eq!(slice(-20, -100, 8, 30), Some(0));
        assert_eq!(slice(-90, -100, 8, 30), Some(7));
    }

    #[test]
    fn the_middle_cancels() {
        assert_eq!(slice(5, 5, 8, 30), None);
        assert_eq!(slice(100, 0, 0, 30), None);
    }

    #[test]
    fn drawn_positions_are_inside_their_slice() {
        for n in 1..=MAX_ITEMS {
            for i in 0..n {
                let (x, y) = position(i, n, 120.0);
                assert_eq!(slice(x.round() as i32, y.round() as i32, n, 30), Some(i));
            }
        }
    }
}
