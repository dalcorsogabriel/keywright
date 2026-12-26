//! Colour arithmetic for the look ([`crate::look`]): mixing, turning around
//! the colour wheel, and the contrast that keeps text readable (WCAG 2.1).
//! Colours are 0xRRGGBB.

/// The accent setting that means the colour Windows uses for its own.
pub const FROM_WINDOWS: &str = "windows";

fn channels(c: u32) -> [f32; 3] {
    [16, 8, 0].map(|s| ((c >> s) & 0xFF) as f32 / 255.0)
}

fn luminance(c: u32) -> f32 {
    let [r, g, b] = channels(c).map(|v| {
        if v <= 0.040_45 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// From 1 (the same) to 21 (black on white).
pub fn contrast(a: u32, b: u32) -> f32 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// `a` with a share of `b` (0..1).
pub fn mix(a: u32, b: u32, share: f32) -> u32 {
    let (a, b) = (channels(a), channels(b));
    (0..3).fold(0, |out, i| {
        let v = (a[i] + (b[i] - a[i]) * share) * 255.0;
        (out << 8) | v.round() as u32
    })
}

/// `color`, moved just enough towards black or white to stand out from
/// `surface` by at least `min`.
pub fn readable(color: u32, surface: u32, min: f32) -> u32 {
    let to = if luminance(surface) > 0.18 {
        0x000000
    } else {
        0xFFFFFF
    };
    (0..=20)
        .map(|i| mix(color, to, i as f32 / 20.0))
        .find(|c| contrast(*c, surface) >= min)
        .unwrap_or(to)
}

/// Hue (0..360), saturation and lightness (0..1).
pub fn hsl(c: u32) -> (f32, f32, f32) {
    let [r, g, b] = channels(c);
    let (max, min) = (r.max(g).max(b), r.min(g).min(b));
    let (l, d) = ((max + min) / 2.0, max - min);
    if d <= f32::EPSILON {
        return (0.0, 0.0, l);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if max == r {
        ((g - b) / d).rem_euclid(6.0)
    } else if max == g {
        (b - r) / d + 2.0
    } else {
        (r - g) / d + 4.0
    };
    (h * 60.0, s.min(1.0), l)
}

pub fn from_hsl(h: f32, s: f32, l: f32) -> u32 {
    let a = s * l.min(1.0 - l);
    [0.0, 8.0, 4.0].iter().fold(0, |out, n| {
        let k = (n + h / 30.0).rem_euclid(12.0);
        let v = l - a * (k - 3.0).min(9.0 - k).clamp(-1.0, 1.0);
        (out << 8) | (v * 255.0).round() as u32
    })
}

pub fn hue(c: u32) -> f32 {
    hsl(c).0
}

pub fn saturation(c: u32) -> f32 {
    hsl(c).1
}

/// The same colour, `degrees` further around the wheel.
pub fn turn(c: u32, degrees: f32) -> u32 {
    let (h, s, l) = hsl(c);
    from_hsl((h + degrees).rem_euclid(360.0), s, l)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn contrast_matches_the_standard() {
        assert!((contrast(0x000000, 0xFFFFFF) - 21.0).abs() < 0.01);
        assert!((contrast(0x777777, 0xFFFFFF) - 4.48).abs() < 0.01);
        assert!((contrast(0x336699, 0x336699) - 1.0).abs() < 0.001);
    }

    #[test]
    fn a_colour_is_made_readable() {
        // Yellow on white, navy on a dark card.
        for (c, on) in [(0xFFE600, 0xFFFFFF), (0x001A66, 0x1C212A)] {
            assert!(contrast(c, on) < 4.5);
            assert!(contrast(readable(c, on, 4.5), on) >= 4.5);
        }
        // Colours that already work are left alone.
        assert_eq!(readable(0x2B5FE3, 0xFFFFFF, 4.5), 0x2B5FE3);
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.5), 0x808080);
    }

    #[test]
    fn colours_go_around_the_wheel_and_back() {
        for c in [0x2DD4BF, 0xE5231B, 0x6F9BFF, 0x808080, 0xFFFFFF, 0x000000] {
            let (h, s, l) = hsl(c);
            assert_eq!(from_hsl(h, s, l), c, "{c:06x}");
            assert_eq!(turn(c, 360.0), c);
        }
        assert_eq!(turn(0xFF0000, 120.0), 0x00FF00);
        assert!((hue(0x0000FF) - 240.0).abs() < 0.01);
        assert_eq!(saturation(0x777777), 0.0);
    }
}
