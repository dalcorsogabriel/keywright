//! The lights of the look, as pixels: the ones along the edges of the screen
//! while Hyper is held, the aurora behind a window and the light under the
//! pointer. The last two are small pictures, stretched when they are drawn:
//! a soft gradient loses nothing, and showing a picture costs a fraction of
//! working out a blur for every pixel of every frame.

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

/// A round light: where its middle is and how far it reaches, as shares of
/// the picture, its colour and its strength in the middle.
pub struct Light {
    pub at: (f32, f32),
    pub reach: (f32, f32),
    pub colour: u32,
    pub strength: f32,
}

/// A picture of `w` by `h` pixels with the lights in it, the first on top,
/// as blue, green, red, alpha (not premultiplied).
pub fn picture(w: u32, h: u32, lights: &[Light]) -> Vec<u8> {
    let part = |c: u32, shift: u32| ((c >> shift) & 0xFF) as f32;
    let mut out = Vec::with_capacity((w * h * 4) as usize);
    for y in 0..h {
        for x in 0..w {
            let (px, py) = ((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32);
            // Premultiplied while the lights add up.
            let mut sum = [0f32; 4];
            for l in lights {
                let (dx, dy) = ((px - l.at.0) / l.reach.0, (py - l.at.1) / l.reach.1);
                let near = (1. - (dx * dx + dy * dy).sqrt()).max(0.);
                // Round at the middle and at the rim, where a straight
                // slope would leave a visible point and a visible ring.
                let near = near * near * (3. - 2. * near) * 0.5 + near * 0.5;
                let a = near * l.strength * (1. - sum[3]);
                for (i, shift) in [0, 8, 16].into_iter().enumerate() {
                    sum[i] += part(l.colour, shift) * a;
                }
                sum[3] += a;
            }
            let a = sum[3].max(1e-6);
            for c in &sum[..3] {
                out.push((c / a).round().clamp(0., 255.) as u8);
            }
            out.push((sum[3] * 255.).round() as u8);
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

    #[test]
    fn a_picture_is_brightest_where_the_light_is() {
        let light = |colour, at, strength| Light {
            at,
            reach: (0.5, 0.5),
            colour,
            strength,
        };
        let p = picture(20, 10, &[light(0x2DD4BF, (0., 0.), 0.5)]);
        assert_eq!(p.len(), 20 * 10 * 4);
        let pixel = |x: usize, y: usize| &p[(y * 20 + x) * 4..][..4];
        // Blue first; the colour is the same wherever it can be seen.
        assert_eq!(&pixel(0, 0)[..3], [0xBF, 0xD4, 0x2D]);
        assert_eq!(&pixel(4, 1)[..3], [0xBF, 0xD4, 0x2D]);
        assert!(pixel(0, 0)[3] > pixel(4, 1)[3] && pixel(0, 0)[3] <= 128);
        assert_eq!(pixel(19, 9)[3], 0);
        // Two full lights on the same spot: the first hides the second.
        let two = [
            light(0xFF0000, (0.025, 0.05), 1.),
            light(0x0000FF, (0.025, 0.05), 1.),
        ];
        assert_eq!(&picture(20, 10, &two)[..4], [0, 0, 255, 255]);
    }
}
