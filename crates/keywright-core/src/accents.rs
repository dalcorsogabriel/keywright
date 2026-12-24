//! The accent layer: Hyper + Alt + a letter types an accented character,
//! and the same letter again swaps it for the next one (a → á → à → ã…).
//! Works on any keyboard layout because the characters are sent as text.

use serde::{Deserialize, Serialize};

/// Command the keyboard engine emits: `accent.type:<key name>`.
pub const COMMAND: &str = "accent.type";
/// Name of the engine layer.
pub const LAYER: &str = "accents";

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct AccentKey {
    /// Physical key name, e.g. `"a"`.
    pub key: String,
    /// Characters in the order they appear, e.g. `"áàãâä"`.
    pub chars: String,
}

/// Portuguese, Spanish, Italian and English characters, the most common
/// ones first.
pub fn default_map() -> Vec<AccentKey> {
    [
        ("a", "áàãâäª"),
        ("e", "éèêë€"),
        ("i", "íìîï"),
        ("o", "óòõôöº"),
        ("u", "úùüû"),
        ("c", "ç©"),
        ("n", "ñ"),
        ("1", "¡"),
        ("slash", "¿"),
        ("abnt_c1", "¿"),
        ("q", "«»“”"),
        ("minus", "–—"),
        ("period", "…•"),
    ]
    .into_iter()
    .map(|(k, c)| AccentKey {
        key: k.into(),
        chars: c.into(),
    })
    .collect()
}

/// Tracks which variant comes next while the layer stays held.
#[derive(Debug, Default)]
pub struct Cycle {
    last: Option<(String, usize)>,
}

/// What to send for one press.
#[derive(Debug, PartialEq, Eq)]
pub struct Typed {
    /// Remove the previous variant first.
    pub replace: bool,
    pub ch: char,
}

impl Cycle {
    /// The layer was released or something else happened: start over.
    pub fn reset(&mut self) {
        self.last = None;
    }

    pub fn press(&mut self, map: &[AccentKey], key: &str, upper: bool) -> Option<Typed> {
        let chars: Vec<char> = map
            .iter()
            .find(|a| a.key == key)?
            .chars
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect();
        if chars.is_empty() {
            return None;
        }
        let (replace, i) = match &self.last {
            // With a single variant, pressing again types it again.
            Some((k, i)) if k == key && chars.len() > 1 => (true, (i + 1) % chars.len()),
            _ => (false, 0),
        };
        self.last = Some((key.to_string(), i));
        let c = chars[i];
        Some(Typed {
            replace,
            ch: if upper { upper_of(c) } else { c },
        })
    }
}

/// The capital letter, when it is a single character.
fn upper_of(c: char) -> char {
    let mut u = c.to_uppercase();
    match (u.next(), u.next()) {
        (Some(x), None) => x,
        _ => c,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_letter_cycles_and_another_starts_over() {
        let map = default_map();
        let mut c = Cycle::default();
        let mut go = |k: &str| {
            let t = c.press(&map, k, false).unwrap();
            (t.replace, t.ch)
        };
        assert_eq!(go("a"), (false, 'á'));
        assert_eq!(go("a"), (true, 'à'));
        assert_eq!(go("e"), (false, 'é'));
        assert_eq!(go("a"), (false, 'á'));
        for _ in 0..5 {
            go("a");
        }
        assert_eq!(go("a"), (true, 'á'), "wraps around");
    }

    #[test]
    fn single_variant_types_again() {
        let map = default_map();
        let mut c = Cycle::default();
        for _ in 0..2 {
            assert_eq!(
                c.press(&map, "n", true),
                Some(Typed {
                    replace: false,
                    ch: 'Ñ'
                })
            );
        }
        assert_eq!(c.press(&map, "z", false), None);
    }

    #[test]
    fn capitals_keep_symbols() {
        assert_eq!(upper_of('ç'), 'Ç');
        assert_eq!(upper_of('¿'), '¿');
        assert_eq!(upper_of('ß'), 'ß', "would become two letters");
    }

    #[test]
    fn default_keys_exist_and_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for a in default_map() {
            assert!(keywright_input::Key::from_name(&a.key).is_some());
            assert!(seen.insert(a.key));
        }
    }
}
