//! Physical keys, identified by their PC scancode (set 1).
//!
//! Keywright binds layers to *physical positions* so they survive keyboard layout
//! switches (ABNT2, US, IT...). Names follow the US-QWERTY legend of each
//! position, which is the convention every remapping tool uses; the UI shows the
//! legend of the user's active layout next to it.

use std::fmt;

/// A physical key: the set-1 scancode, with `0xE000` added for extended keys.
#[derive(Copy, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(pub u16);

impl Key {
    /// A non-extended key with the given scancode.
    pub const fn sc(code: u8) -> Key {
        Key(code as u16)
    }
    /// An extended key (E0 prefix) with the given scancode.
    pub const fn ext(code: u8) -> Key {
        Key(0xE000 | code as u16)
    }
    /// The low byte of the scancode.
    pub const fn scancode(self) -> u8 {
        (self.0 & 0xFF) as u8
    }
    /// Whether the key carries the E0 (extended) prefix.
    pub const fn is_extended(self) -> bool {
        self.0 & 0xE000 == 0xE000
    }
    /// Shift, Ctrl, Alt or Win (either side).
    pub fn is_modifier(self) -> bool {
        matches!(
            self,
            keys::LSHIFT
                | keys::RSHIFT
                | keys::LCTRL
                | keys::RCTRL
                | keys::LALT
                | keys::RALT
                | keys::LWIN
                | keys::RWIN
        )
    }
    pub fn is_shift(self) -> bool {
        matches!(self, keys::LSHIFT | keys::RSHIFT)
    }
    /// Parses a key name such as `"caps"`, `"a"`, `"f5"` or `"left"`.
    /// Also accepts `"sc:0x3A"` / `"sc:0xE048"` for keys without a name.
    pub fn from_name(name: &str) -> Option<Key> {
        let lower = name.trim().to_ascii_lowercase();
        if let Some(hex) = lower.strip_prefix("sc:") {
            let hex = hex.trim_start_matches("0x");
            return u16::from_str_radix(hex, 16).ok().map(Key);
        }
        NAMES
            .iter()
            .find(|(names, _)| names.split('|').any(|n| n == lower))
            .map(|&(_, k)| k)
    }
    /// The canonical name of the key, if it has one.
    pub fn name(self) -> Option<&'static str> {
        NAMES
            .iter()
            .find(|&&(_, k)| k == self)
            .map(|(names, _)| names.split('|').next().unwrap_or(names))
    }
}

impl fmt::Debug for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.name() {
            Some(n) => write!(f, "{n}"),
            None => write!(f, "sc:{:#06X}", self.0),
        }
    }
}

impl fmt::Display for Key {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Debug::fmt(self, f)
    }
}

/// Named constants for the keys the defaults and tests use.
pub mod keys {
    use super::Key;
    pub const ESC: Key = Key::sc(0x01);
    pub const TAB: Key = Key::sc(0x0F);
    pub const ENTER: Key = Key::sc(0x1C);
    pub const SPACE: Key = Key::sc(0x39);
    pub const BACKSPACE: Key = Key::sc(0x0E);
    pub const CAPS: Key = Key::sc(0x3A);
    pub const LSHIFT: Key = Key::sc(0x2A);
    pub const RSHIFT: Key = Key::sc(0x36);
    pub const LCTRL: Key = Key::sc(0x1D);
    pub const RCTRL: Key = Key::ext(0x1D);
    pub const LALT: Key = Key::sc(0x38);
    /// Right Alt. On ABNT2, Italian and most European layouts this is AltGr.
    pub const RALT: Key = Key::ext(0x38);
    pub const LWIN: Key = Key::ext(0x5B);
    pub const RWIN: Key = Key::ext(0x5C);
    pub const LEFT: Key = Key::ext(0x4B);
    pub const RIGHT: Key = Key::ext(0x4D);
    pub const UP: Key = Key::ext(0x48);
    pub const DOWN: Key = Key::ext(0x50);
    pub const HOME: Key = Key::ext(0x47);
    pub const END: Key = Key::ext(0x4F);
    pub const DELETE: Key = Key::ext(0x53);
    pub const A: Key = Key::sc(0x1E);
    pub const C: Key = Key::sc(0x2E);
    pub const E: Key = Key::sc(0x12);
    pub const H: Key = Key::sc(0x23);
    pub const J: Key = Key::sc(0x24);
    pub const K: Key = Key::sc(0x25);
    pub const L: Key = Key::sc(0x26);
    pub const M: Key = Key::sc(0x32);
    pub const P: Key = Key::sc(0x19);
    pub const R: Key = Key::sc(0x13);
    pub const S: Key = Key::sc(0x1F);
    pub const T: Key = Key::sc(0x14);
    pub const V: Key = Key::sc(0x2F);
    pub const X: Key = Key::sc(0x2D);
    pub const Z: Key = Key::sc(0x2C);
}

/// `(names separated by '|', key)`. The first name is canonical.
const NAMES: &[(&str, Key)] = &[
    ("esc|escape", Key::sc(0x01)),
    ("1", Key::sc(0x02)),
    ("2", Key::sc(0x03)),
    ("3", Key::sc(0x04)),
    ("4", Key::sc(0x05)),
    ("5", Key::sc(0x06)),
    ("6", Key::sc(0x07)),
    ("7", Key::sc(0x08)),
    ("8", Key::sc(0x09)),
    ("9", Key::sc(0x0A)),
    ("0", Key::sc(0x0B)),
    ("minus", Key::sc(0x0C)),
    ("equal", Key::sc(0x0D)),
    ("backspace|bspc", Key::sc(0x0E)),
    ("tab", Key::sc(0x0F)),
    ("q", Key::sc(0x10)),
    ("w", Key::sc(0x11)),
    ("e", Key::sc(0x12)),
    ("r", Key::sc(0x13)),
    ("t", Key::sc(0x14)),
    ("y", Key::sc(0x15)),
    ("u", Key::sc(0x16)),
    ("i", Key::sc(0x17)),
    ("o", Key::sc(0x18)),
    ("p", Key::sc(0x19)),
    ("lbracket", Key::sc(0x1A)),
    ("rbracket", Key::sc(0x1B)),
    ("enter|return", Key::sc(0x1C)),
    ("lctrl|ctrl|control", Key::sc(0x1D)),
    ("a", Key::sc(0x1E)),
    ("s", Key::sc(0x1F)),
    ("d", Key::sc(0x20)),
    ("f", Key::sc(0x21)),
    ("g", Key::sc(0x22)),
    ("h", Key::sc(0x23)),
    ("j", Key::sc(0x24)),
    ("k", Key::sc(0x25)),
    ("l", Key::sc(0x26)),
    ("semicolon", Key::sc(0x27)),
    ("quote", Key::sc(0x28)),
    ("grave", Key::sc(0x29)),
    ("lshift|shift", Key::sc(0x2A)),
    ("backslash", Key::sc(0x2B)),
    ("z", Key::sc(0x2C)),
    ("x", Key::sc(0x2D)),
    ("c", Key::sc(0x2E)),
    ("v", Key::sc(0x2F)),
    ("b", Key::sc(0x30)),
    ("n", Key::sc(0x31)),
    ("m", Key::sc(0x32)),
    ("comma", Key::sc(0x33)),
    ("period|dot", Key::sc(0x34)),
    ("slash", Key::sc(0x35)),
    ("rshift", Key::sc(0x36)),
    ("kp_multiply", Key::sc(0x37)),
    ("lalt|alt", Key::sc(0x38)),
    ("space|spc", Key::sc(0x39)),
    ("caps|capslock", Key::sc(0x3A)),
    ("f1", Key::sc(0x3B)),
    ("f2", Key::sc(0x3C)),
    ("f3", Key::sc(0x3D)),
    ("f4", Key::sc(0x3E)),
    ("f5", Key::sc(0x3F)),
    ("f6", Key::sc(0x40)),
    ("f7", Key::sc(0x41)),
    ("f8", Key::sc(0x42)),
    ("f9", Key::sc(0x43)),
    ("f10", Key::sc(0x44)),
    ("numlock", Key::ext(0x45)),
    ("scrolllock", Key::sc(0x46)),
    ("kp7", Key::sc(0x47)),
    ("kp8", Key::sc(0x48)),
    ("kp9", Key::sc(0x49)),
    ("kp_minus", Key::sc(0x4A)),
    ("kp4", Key::sc(0x4B)),
    ("kp5", Key::sc(0x4C)),
    ("kp6", Key::sc(0x4D)),
    ("kp_plus", Key::sc(0x4E)),
    ("kp1", Key::sc(0x4F)),
    ("kp2", Key::sc(0x50)),
    ("kp3", Key::sc(0x51)),
    ("kp0", Key::sc(0x52)),
    ("kp_decimal", Key::sc(0x53)),
    // The extra ISO key left of Z ("\|" on ABNT2 and IT).
    ("iso102|intl_backslash", Key::sc(0x56)),
    ("f11", Key::sc(0x57)),
    ("f12", Key::sc(0x58)),
    ("f13", Key::sc(0x64)),
    ("f14", Key::sc(0x65)),
    ("f15", Key::sc(0x66)),
    ("f16", Key::sc(0x67)),
    ("f17", Key::sc(0x68)),
    ("f18", Key::sc(0x69)),
    ("f19", Key::sc(0x6A)),
    ("f20", Key::sc(0x6B)),
    ("f21", Key::sc(0x6C)),
    ("f22", Key::sc(0x6D)),
    ("f23", Key::sc(0x6E)),
    ("f24", Key::sc(0x76)),
    // ABNT2: the "/?" key left of right Shift (VK_ABNT_C1).
    ("abnt_c1|intl_ro", Key::sc(0x73)),
    // ABNT2: the numpad "." key next to numpad "," (VK_ABNT_C2).
    ("abnt_c2|kp_comma", Key::sc(0x7E)),
    ("kp_enter", Key::ext(0x1C)),
    ("rctrl", Key::ext(0x1D)),
    ("kp_divide", Key::ext(0x35)),
    ("printscreen|prtsc", Key::ext(0x37)),
    ("ralt|altgr", Key::ext(0x38)),
    ("home", Key::ext(0x47)),
    ("up", Key::ext(0x48)),
    ("pgup|pageup", Key::ext(0x49)),
    ("left", Key::ext(0x4B)),
    ("right", Key::ext(0x4D)),
    ("end", Key::ext(0x4F)),
    ("down", Key::ext(0x50)),
    ("pgdn|pagedown", Key::ext(0x51)),
    ("ins|insert", Key::ext(0x52)),
    ("del|delete", Key::ext(0x53)),
    ("lwin|win|super", Key::ext(0x5B)),
    ("rwin", Key::ext(0x5C)),
    ("menu|apps", Key::ext(0x5D)),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for (names, key) in NAMES {
            assert!(seen.insert(*key), "duplicate key {key:?}");
            for n in names.split('|') {
                assert_eq!(Key::from_name(n), Some(*key), "{n}");
            }
            assert_eq!(Key::from_name(key.name().unwrap()), Some(*key));
        }
    }

    #[test]
    fn extended_flags_and_raw_scancodes() {
        assert!(keys::LEFT.is_extended());
        assert!(!keys::CAPS.is_extended());
        assert_eq!(keys::LEFT.scancode(), 0x4B);
        assert_eq!(Key::from_name("sc:0xE048"), Some(keys::UP));
        assert_eq!(Key::from_name("AltGr"), Some(keys::RALT));
        assert_eq!(format!("{:?}", Key(0x1234)), "sc:0x1234");
    }
}
