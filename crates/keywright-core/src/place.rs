//! Where the windows of the app were when they were last open, so they come
//! back the same. Kept in the data folder: it belongs to this PC and its
//! screens, not to the settings.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub const FILE: &str = "places.toml";

/// One window: position and size when not maximized, in logical pixels.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub maximized: bool,
    /// Id of the screen it was on.
    pub screen: String,
}

impl Place {
    /// The same place, all of it inside a screen (x, y, width, height), or
    /// nothing when it makes no sense.
    pub fn fitted(&self, screen: (f32, f32, f32, f32), least: (f32, f32)) -> Option<Place> {
        let (sx, sy, sw, sh) = screen;
        let all = [self.x, self.y, self.w, self.h, sx, sy, sw, sh];
        if all.iter().any(|v| !v.is_finite()) || sw < 1. || sh < 1. {
            return None;
        }
        // A window smaller than it can be was never seen like that.
        if self.w < least.0 * 0.9 || self.h < least.1 * 0.9 {
            return None;
        }
        let (w, h) = (self.w.min(sw), self.h.min(sh));
        Some(Place {
            x: self.x.clamp(sx, sx + sw - w),
            y: self.y.clamp(sy, sy + sh - h),
            w,
            h,
            ..self.clone()
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Places {
    pub windows: BTreeMap<String, Place>,
}

impl Places {
    /// A file that cannot be read is as good as none.
    pub fn from_toml(text: &str) -> Places {
        toml::from_str(text).unwrap_or_default()
    }

    pub fn to_toml(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, w: f32, h: f32) -> Place {
        Place {
            x,
            y,
            w,
            h,
            screen: "a".into(),
            maximized: true,
        }
    }
    const SCREEN: (f32, f32, f32, f32) = (0., 0., 1366., 728.);
    const LEAST: (f32, f32) = (440., 380.);

    #[test]
    fn a_good_place_stays() {
        let p = at(100., 50., 900., 600.);
        assert_eq!(p.fitted(SCREEN, LEAST), Some(p.clone()));
        // Also on a screen to the left of the main one.
        let left = at(-1500., 50., 900., 600.);
        assert_eq!(left.fitted((-1920., 0., 1920., 1040.), LEAST), Some(left));
    }

    #[test]
    fn a_window_comes_back_whole() {
        let p = at(1200., -40., 900., 900.).fitted(SCREEN, LEAST).unwrap();
        assert_eq!((p.x, p.y, p.w, p.h), (466., 0., 900., 728.));
        assert!(p.maximized);
    }

    #[test]
    fn nonsense_is_ignored() {
        assert_eq!(at(0., 0., 120., 30.).fitted(SCREEN, LEAST), None);
        assert_eq!(at(f32::NAN, 0., 900., 600.).fitted(SCREEN, LEAST), None);
        assert_eq!(at(0., 0., 900., 600.).fitted((0., 0., 0., 0.), LEAST), None);
    }

    #[test]
    fn the_file_is_read_back() {
        let mut p = Places::default();
        p.windows.insert("settings".into(), at(1.5, 2., 900., 600.));
        assert_eq!(Places::from_toml(&p.to_toml()), p);
        assert_eq!(Places::from_toml("windows = 3"), Places::default());
    }
}
