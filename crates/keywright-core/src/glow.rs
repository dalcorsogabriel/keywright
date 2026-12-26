//! The light along the edges of the screen while Hyper is held: where it
//! goes and the colour of each pixel. Drawn by the Windows layer.

use crate::zones::Rect;

/// Four pieces that cover the edges of `screen`, `depth` pixels deep,
/// without overlapping: top, bottom, left, right.
pub fn pieces(screen: Rect, depth: i32) -> [Rect; 4] {
    let d = depth.clamp(1, (screen.h.min(screen.w) / 2).max(1));
    let sides = (screen.h - 2 * d).max(0);
    [
        Rect::new(screen.x, screen.y, screen.w, d),
        Rect::new(screen.x, screen.bottom() - d, screen.w, d),
        Rect::new(screen.x, screen.y + d, d, sides),
        Rect::new(screen.right() - d, screen.y + d, d, sides),
    ]
}

/// The pixels of one piece, as premultiplied 0xAARRGGBB. The light is
/// strongest at the edge and goes from colour `a` at the top left to `b` at
/// the bottom right.
pub fn pixels(screen: Rect, piece: Rect, depth: i32, a: u32, b: u32) -> Vec<u32> {
    const STRONGEST: f32 = 0.80;
    let part = |c: u32, shift: u32| ((c >> shift) & 0xFF) as f32;
    let (a, b) = (
        [part(a, 16), part(a, 8), part(a, 0)],
        [part(b, 16), part(b, 8), part(b, 0)],
    );
    let around = (screen.w + screen.h).max(1) as f32;
    let mut out = Vec::with_capacity((piece.w.max(0) * piece.h.max(0)) as usize);
    for y in piece.y - screen.y..piece.bottom() - screen.y {
        let from_y = y.min(screen.h - 1 - y);
        for x in piece.x - screen.x..piece.right() - screen.x {
            let from = from_y.min(x.min(screen.w - 1 - x)) as f32;
            let near = (1.0 - from / depth.max(1) as f32).clamp(0.0, 1.0);
            let alpha = near * near * STRONGEST;
            let way = (x + y) as f32 / around;
            let c = |i: usize| ((a[i] + (b[i] - a[i]) * way) * alpha).round() as u32;
            let alpha = (alpha * 255.0).round() as u32;
            out.push((alpha << 24) | (c(0) << 16) | (c(1) << 8) | c(2));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect::new(-100, 50, 300, 200);

    #[test]
    fn pieces_touch_without_overlapping() {
        let p = pieces(SCREEN, 40);
        let covered: i32 = p.iter().map(|r| r.w * r.h).sum();
        assert_eq!(covered, 300 * 200 - 220 * 120);
        assert_eq!(p[2].y, p[0].bottom());
        assert_eq!(p[3].bottom(), p[1].y);
        assert_eq!(p[3].right(), SCREEN.right());
        // A screen smaller than the light still works.
        assert_eq!(pieces(Rect::new(0, 0, 50, 20), 40)[2].h, 0);
    }

    #[test]
    fn light_fades_away_from_the_edge() {
        let top = pieces(SCREEN, 40)[0];
        let p = pixels(SCREEN, top, 40, 0xFF0000, 0x0000FF);
        assert_eq!(p.len(), 300 * 40);
        let alpha = |x: usize, y: usize| p[y * 300 + x] >> 24;
        assert_eq!(alpha(150, 0), 204);
        assert!(alpha(150, 10) > alpha(150, 30));
        assert!(alpha(150, 39) <= 1);
        // Premultiplied: no colour is brighter than its alpha.
        for v in &p {
            assert!([16, 8, 0].iter().all(|s| (v >> s) & 0xFF <= v >> 24));
        }
        // The first colour at the left, the second further on.
        assert!((p[0] >> 16) & 0xFF > p[0] & 0xFF);
        assert!(p[299] & 0xFF > p[0] & 0xFF);
    }
}
