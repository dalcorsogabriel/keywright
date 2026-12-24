//! Colour arithmetic for the look: accents the user can choose, and the
//! contrast that keeps text readable whichever one it is (WCAG 2.1).
//! Colours are 0xRRGGBB.

/// An accent of the app: how it looks on light and on dark surfaces.
pub struct Accent {
    pub id: &'static str,
    pub en: &'static str,
    pub pt: &'static str,
    pub light: u32,
    pub dark: u32,
}

/// The colour Windows uses for its own accents.
pub const FROM_WINDOWS: &str = "windows";

pub const ACCENTS: &[Accent] = &[
    Accent {
        id: "blue",
        en: "Blue",
        pt: "Azul",
        light: 0x2B5FE3,
        dark: 0x8CAEFF,
    },
    Accent {
        id: "teal",
        en: "Teal",
        pt: "Turquesa",
        light: 0x0B7A75,
        dark: 0x5CD6CC,
    },
    Accent {
        id: "copper",
        en: "Copper",
        pt: "Cobre",
        light: 0x9A5316,
        dark: 0xF0A868,
    },
    Accent {
        id: "rose",
        en: "Rose",
        pt: "Rosa",
        light: 0xC02661,
        dark: 0xFF9DBF,
    },
    Accent {
        id: "graphite",
        en: "Graphite",
        pt: "Grafite",
        light: 0x3D4657,
        dark: 0xC3CCDA,
    },
];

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

/// White or near-black, whichever reads better on `color`.
pub fn text_on(color: u32) -> u32 {
    const DARK: u32 = 0x10141C;
    if contrast(0xFFFFFF, color) >= contrast(DARK, color) {
        0xFFFFFF
    } else {
        DARK
    }
}

/// The accent for a setting. `windows` is Windows' own colour, when known.
pub fn accent(id: &str, windows: Option<u32>, dark: bool) -> u32 {
    if id == FROM_WINDOWS
        && let Some(c) = windows
    {
        return c;
    }
    let a = ACCENTS.iter().find(|a| a.id == id).unwrap_or(&ACCENTS[0]);
    if dark { a.dark } else { a.light }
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
    fn every_accent_reads_well_in_both_modes() {
        for a in ACCENTS {
            assert!(contrast(a.light, 0xFFFFFF) >= 4.5, "{} light", a.id);
            assert!(contrast(a.dark, 0x1C212A) >= 4.5, "{} dark", a.id);
            assert!(contrast(text_on(a.light), a.light) >= 4.5, "{}", a.id);
            assert!(contrast(text_on(a.dark), a.dark) >= 4.5, "{}", a.id);
        }
    }

    #[test]
    fn a_colour_of_windows_is_made_readable() {
        // Yellow on white, navy on a dark card.
        for (c, on) in [(0xFFE600, 0xFFFFFF), (0x001A66, 0x1C212A)] {
            assert!(contrast(c, on) < 4.5);
            assert!(contrast(readable(c, on, 4.5), on) >= 4.5);
        }
        // Colours that already work are left alone.
        assert_eq!(readable(0x2B5FE3, 0xFFFFFF, 4.5), 0x2B5FE3);
        assert_eq!(accent("windows", Some(0x123456), false), 0x123456);
        assert_eq!(accent("windows", None, false), ACCENTS[0].light);
        assert_eq!(accent("nope", None, true), ACCENTS[0].dark);
        assert_eq!(mix(0x000000, 0xFFFFFF, 0.5), 0x808080);
    }
}
