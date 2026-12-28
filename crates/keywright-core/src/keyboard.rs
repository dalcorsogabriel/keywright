//! The keyboard profile edited in the settings window, compiled into the
//! engine's keymap (D-024). The profile is turned into `keys.toml` text and
//! parsed by the same code that reads a hand-written file, so both paths
//! behave the same and "export to keys.toml" is exact.

use keywright_input::{Key, Keymap};
use toml::{Table, Value};

use crate::accents;
use crate::settings::{KeyboardCfg, Shortcut};

/// A shortcut as typed in the settings: `hyper+shift+v`, `ctrl+alt+k`, or
/// a double tap of a modifier: `double+shift`.
#[derive(Clone, Debug, PartialEq, Eq, Default, Hash)]
pub struct Chord {
    /// Tap `key` (a modifier) twice; no other field is set.
    pub double: bool,
    pub hyper: bool,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Canonical key name (see `keywright_input::key`).
    pub key: String,
}

impl Chord {
    pub fn parse(text: &str) -> Result<Chord, String> {
        let text = text.trim().to_lowercase();
        if text.is_empty() {
            return Err("empty shortcut".into());
        }
        let parts: Vec<&str> = text.split('+').map(str::trim).collect();
        if parts[0] == "double" {
            let [_, key] = parts[..] else {
                return Err("a double tap names one key: double+shift".into());
            };
            if keywright_input::config::double_tap_keys(key).is_none() {
                return Err(format!(
                    "\"{key}\" can't be double-tapped (use Shift, Ctrl or Alt)"
                ));
            }
            let key = match key {
                "control" => "ctrl",
                "lalt" => "alt",
                "altgr" => "ralt",
                k => k,
            };
            return Ok(Chord {
                double: true,
                key: key.to_string(),
                ..Chord::default()
            });
        }
        let (last, mods) = parts.split_last().expect("split yields one part");
        let mut c = Chord::default();
        for m in mods {
            match *m {
                "hyper" => c.hyper = true,
                "ctrl" | "control" => c.ctrl = true,
                "alt" => c.alt = true,
                "shift" => c.shift = true,
                "win" | "super" | "meta" => c.win = true,
                other => return Err(format!("\"{other}\" is not a modifier")),
            }
        }
        let key = Key::from_name(last).ok_or_else(|| format!("unknown key \"{last}\""))?;
        if key.is_modifier() {
            return Err("a shortcut needs a key besides the modifiers".into());
        }
        c.key = key.name().unwrap_or(last).to_string();
        Ok(c)
    }

    pub fn key(&self) -> Option<Key> {
        Key::from_name(&self.key)
    }

    /// Hyper shortcuts are handled by the keyboard engine; others are
    /// registered with Windows.
    pub fn is_hyper(&self) -> bool {
        self.hyper
    }

    pub fn has_system_modifier(&self) -> bool {
        self.ctrl || self.alt || self.win
    }

    /// Human label, e.g. "Hyper + Shift + V" or "Shift ×2".
    pub fn label(&self) -> String {
        if self.double {
            let name = match self.key.as_str() {
                "lshift" => "Left Shift",
                "rshift" => "Right Shift",
                "ctrl" => "Ctrl",
                "lctrl" => "Left Ctrl",
                "rctrl" => "Right Ctrl",
                "alt" => "Alt",
                "ralt" => "AltGr",
                _ => "Shift",
            };
            return format!("{name} ×2");
        }
        let mut parts: Vec<String> = Vec::new();
        if self.hyper {
            parts.push("Hyper".into());
        }
        if self.ctrl {
            parts.push("Ctrl".into());
        }
        if self.alt {
            parts.push("Alt".into());
        }
        if self.shift {
            parts.push("Shift".into());
        }
        if self.win {
            parts.push("Win".into());
        }
        parts.push(key_label(&self.key));
        parts.join(" + ")
    }
}

impl std::fmt::Display for Chord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.double {
            return write!(f, "double+{}", self.key);
        }
        let mut parts: Vec<&str> = Vec::new();
        if self.hyper {
            parts.push("hyper");
        }
        if self.ctrl {
            parts.push("ctrl");
        }
        if self.alt {
            parts.push("alt");
        }
        if self.shift {
            parts.push("shift");
        }
        if self.win {
            parts.push("win");
        }
        parts.push(&self.key);
        f.write_str(&parts.join("+"))
    }
}

/// Short legend for a key name (US-QWERTY position names).
pub fn key_label(name: &str) -> String {
    let s = match name {
        "left" => "←",
        "right" => "→",
        "up" => "↑",
        "down" => "↓",
        "space" => "Space",
        "enter" => "Enter",
        "esc" => "Esc",
        "tab" => "Tab",
        "backspace" => "Backspace",
        "del" => "Delete",
        "ins" => "Insert",
        "home" => "Home",
        "end" => "End",
        "pgup" => "PgUp",
        "pgdn" => "PgDn",
        "comma" => ",",
        "period" => ".",
        "slash" => "/",
        "backslash" => "\\",
        "semicolon" => ";",
        "quote" => "'",
        "grave" => "`",
        "minus" => "-",
        "equal" => "=",
        "lbracket" => "[",
        "rbracket" => "]",
        "caps" => "CapsLock",
        "menu" => "Menu",
        "printscreen" => "PrtSc",
        "rctrl" => "Right Ctrl",
        "ralt" => "AltGr",
        other => return other.to_uppercase(),
    };
    s.to_string()
}

/// The result of compiling a profile.
pub struct Compiled {
    pub keymap: Keymap,
    /// Shortcuts without Hyper, for `RegisterHotKey`.
    pub global: Vec<(Chord, String)>,
    /// Things the user should know (clashes, invalid entries). The keymap is
    /// still usable: the offending entries are skipped.
    pub problems: Vec<String>,
}

fn s(v: &str) -> Value {
    Value::String(v.to_string())
}

/// What tapping the Hyper key alone sends.
fn hyper_tap_value(kb: &KeyboardCfg) -> String {
    match kb.hyper_tap.as_str() {
        "none" => "nothing".into(),
        "key" => kb.hyper_key.clone(),
        _ => "esc".into(),
    }
}

fn navigation(style: &str) -> &'static [(&'static str, &'static str)] {
    match style {
        "hjkl" => &[
            ("h", "left"),
            ("j", "down"),
            ("k", "up"),
            ("l", "right"),
            ("u", "home"),
            ("o", "end"),
            ("backspace", "del"),
        ],
        "ijkl" => &[
            ("i", "up"),
            ("j", "left"),
            ("k", "down"),
            ("l", "right"),
            ("u", "home"),
            ("o", "end"),
            ("backspace", "del"),
        ],
        _ => &[],
    }
}

/// Builds the `keys.toml` text for a profile. Also returns the non-Hyper
/// shortcuts and the problems found.
pub fn keys_toml(
    kb: &KeyboardCfg,
    shortcuts: &[Shortcut],
) -> (String, Vec<(Chord, String)>, Vec<String>) {
    let mut problems = Vec::new();
    let mut global = Vec::new();
    let mut root = Table::new();
    root.insert("schema_version".into(), Value::Integer(1));
    root.insert(
        "tapping_term_ms".into(),
        Value::Integer(i64::from(kb.tapping_term_ms)),
    );

    let mut base = Table::new();
    let mut apps: Table = Table::new();
    let hyper_on = kb.hyper_key != "none" && Key::from_name(&kb.hyper_key).is_some();
    if hyper_on {
        let mut dual = Table::new();
        dual.insert("tap".into(), s(&hyper_tap_value(kb)));
        if kb.hyper_key == "caps" && kb.shift_tap_caps && kb.hyper_tap != "key" {
            dual.insert("tap_shifted".into(), s("caps"));
        }
        dual.insert("hold".into(), s("layer:hyper"));
        base.insert(kb.hyper_key.clone(), Value::Table(dual));
    }
    for r in &kb.remaps {
        let Some(from) = Key::from_name(&r.from) else {
            problems.push(format!("remap: unknown key \"{}\"", r.from));
            continue;
        };
        let from = from.name().unwrap_or(&r.from).to_string();
        if hyper_on && from == kb.hyper_key {
            problems.push(format!(
                "remap of {} skipped: it is the Hyper key",
                key_label(&from)
            ));
            continue;
        }
        let to = if r.to == "block" {
            "block".to_string()
        } else if r.to.starts_with("cmd:") {
            r.to.clone()
        } else {
            match validate_target(&r.to) {
                Ok(t) => t,
                Err(e) => {
                    problems.push(format!("remap {}: {e}", key_label(&from)));
                    continue;
                }
            }
        };
        let table = if r.app.is_empty() {
            &mut base
        } else {
            apps.entry(r.app.clone())
                .or_insert_with(|| Value::Table(Table::new()))
                .as_table_mut()
                .expect("inserted as a table")
        };
        if table.contains_key(&from) {
            problems.push(format!(
                "{} is remapped twice{}",
                key_label(&from),
                if r.app.is_empty() {
                    String::new()
                } else {
                    format!(" for {}", r.app)
                }
            ));
            continue;
        }
        table.insert(from, s(&to));
    }

    let mut hyper = Table::new();
    hyper.insert("fallthrough".into(), Value::Boolean(false));
    for (k, v) in navigation(&kb.navigation) {
        hyper.insert((*k).into(), s(v));
    }
    let nav: Vec<&str> = navigation(&kb.navigation).iter().map(|(k, _)| *k).collect();
    let mut used: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut double = Table::new();
    let mut hyper_apps = Table::new();
    let hyper_phys = if hyper_on {
        Key::from_name(&kb.hyper_key)
    } else {
        None
    };
    for sc in shortcuts {
        let chord = match Chord::parse(&sc.keys) {
            Ok(c) => c,
            Err(e) => {
                problems.push(format!("shortcut \"{}\": {e}", sc.keys));
                continue;
            }
        };
        let app = sc.app.trim().to_lowercase();
        let canon = format!("{chord}@{app}");
        if !used.insert(canon) {
            problems.push(format!(
                "{} is assigned twice{}; only the first one works",
                chord.label(),
                if app.is_empty() {
                    String::new()
                } else {
                    format!(" in {app}")
                }
            ));
            continue;
        }
        if !app.is_empty() && !chord.is_hyper() {
            problems.push(format!(
                "{}: only Hyper shortcuts can be limited to one app ({app})",
                chord.label()
            ));
            continue;
        }
        if chord.double {
            let keys = keywright_input::config::double_tap_keys(&chord.key).unwrap_or_default();
            let mut added = 0;
            for k in keys {
                if Some(k) == hyper_phys {
                    continue; // tapping the Hyper key already does something
                }
                let name = k.name().unwrap_or_default().to_string();
                if double.contains_key(&name) {
                    problems.push(format!("{} overlaps another double tap", chord.label()));
                    continue;
                }
                double.insert(name, s(&format!("cmd:{}", sc.action)));
                added += 1;
            }
            if added == 0 && !problems.iter().any(|p| p.starts_with(&chord.label())) {
                problems.push(format!("{}: that is the Hyper key", chord.label()));
            }
            continue;
        }
        if chord.is_hyper() {
            if !hyper_on {
                problems.push(format!(
                    "{} needs a Hyper key (Keyboard → Hyper key)",
                    chord.label()
                ));
                continue;
            }
            if chord.has_system_modifier() {
                problems.push(format!("{}: Hyper combines with Shift only", chord.label()));
                continue;
            }
            if chord.key == kb.hyper_key {
                problems.push(format!("{}: that is the Hyper key itself", chord.label()));
                continue;
            }
            if !chord.shift && nav.contains(&chord.key.as_str()) {
                problems.push(format!(
                    "{} replaces the arrow key on that letter",
                    chord.label()
                ));
            }
            let name = if chord.shift {
                format!("shift+{}", chord.key)
            } else {
                chord.key.clone()
            };
            let table = if app.is_empty() {
                &mut hyper
            } else {
                hyper_apps
                    .entry(app)
                    .or_insert_with(|| Value::Table(Table::new()))
                    .as_table_mut()
                    .expect("inserted as a table")
            };
            table.insert(name, s(&format!("cmd:{}", sc.action)));
        } else {
            if !chord.has_system_modifier() && !is_function_key(&chord.key) {
                problems.push(format!(
                    "{} has no Ctrl, Alt or Win: it would stop that key from typing",
                    chord.label()
                ));
                continue;
            }
            global.push((chord, sc.action.clone()));
        }
    }
    root.insert("base".into(), Value::Table(base));
    if !apps.is_empty() {
        root.insert("apps".into(), Value::Table(apps));
    }
    if !hyper_apps.is_empty() {
        hyper.insert("apps".into(), Value::Table(hyper_apps));
    }
    let mut layers = Table::new();
    if hyper_on && kb.accents && !kb.accent_map.is_empty() {
        let layer = accent_layer(kb, &mut problems);
        hyper.insert("lalt".into(), s(&format!("layer:{}", accents::LAYER)));
        layers.insert(accents::LAYER.into(), Value::Table(layer));
    }
    layers.insert("hyper".into(), Value::Table(hyper));
    root.insert("layers".into(), Value::Table(layers));
    if !double.is_empty() {
        root.insert("double_tap".into(), Value::Table(double));
    }
    let text = format!(
        "# Generated by Keywright from the settings window.\n\
         # Turn on Keyboard → \"Use keys.toml\" to edit this file by hand instead.\n\n{}",
        toml::to_string_pretty(&root).unwrap_or_default()
    );
    (text, global, problems)
}

/// Hyper + Alt: keys with accents type them; the arrow letters stay
/// Alt+arrow (browser back...); anything else falls through to Hyper.
fn accent_layer(kb: &KeyboardCfg, problems: &mut Vec<String>) -> Table {
    let mut t = Table::new();
    t.insert("fallthrough".into(), Value::Boolean(true));
    for (k, v) in navigation(&kb.navigation) {
        t.insert((*k).into(), s(&format!("alt+{v}")));
    }
    for a in &kb.accent_map {
        let Some(key) = Key::from_name(&a.key).filter(|k| !k.is_modifier()) else {
            problems.push(format!("accents: unknown key \"{}\"", a.key));
            continue;
        };
        let name = key.name().unwrap_or(&a.key);
        t.insert(
            name.into(),
            s(&format!("cmd:{}:{}", accents::COMMAND, a.key)),
        );
        t.insert(
            format!("shift+{name}"),
            s(&format!("cmd:{}:shift+{}", accents::COMMAND, a.key)),
        );
    }
    t
}

fn is_function_key(name: &str) -> bool {
    name.len() >= 2
        && name.starts_with('f')
        && name[1..].parse::<u8>().is_ok_and(|n| (1..=24).contains(&n))
}

/// Checks a remap target: a key or modifiers+key.
fn validate_target(t: &str) -> Result<String, String> {
    let parts: Vec<&str> = t.split('+').map(str::trim).collect();
    let mut out = Vec::new();
    for (i, p) in parts.iter().enumerate() {
        let k = Key::from_name(p).ok_or_else(|| format!("unknown key \"{p}\""))?;
        if i + 1 < parts.len() && !k.is_modifier() {
            return Err(format!("\"{p}\" is not a modifier"));
        }
        out.push(k.name().unwrap_or(p).to_string());
    }
    Ok(out.join("+"))
}

/// Combinations Windows (or common tools) already use, with what they do.
/// Keywright can still try them; RegisterHotKey refuses some.
pub fn reserved(keys: &str) -> Option<&'static str> {
    let c = Chord::parse(keys).ok()?;
    if c.hyper || c.double {
        return None;
    }
    let mods = (c.ctrl, c.alt, c.shift, c.win);
    let k = c.key.as_str();
    Some(match (mods, k) {
        ((false, false, false, true), "v") => "clipboard history",
        ((false, false, false, true), "l") => "lock",
        ((false, false, false, true), "d") => "show desktop",
        ((false, false, false, true), "e") => "File Explorer",
        ((false, false, false, true), "r") => "Run",
        ((false, false, false, true), "i") => "Settings",
        ((false, false, false, true), "a") => "quick settings",
        ((false, false, false, true), "n") => "notifications",
        ((false, false, false, true), "x") => "quick link menu",
        ((false, false, false, true), "tab") => "Task View",
        ((false, false, false, true), "space") => "input language",
        ((false, false, false, true), "period") => "emoji panel",
        ((false, false, false, true), "left" | "right" | "up" | "down") => "Snap",
        ((false, false, true, true), "s") => "screenshot",
        ((false, true, false, false), "tab") => "switch windows",
        ((false, true, false, false), "f4") => "close window",
        ((false, true, false, false), "space") => "window menu",
        ((true, true, false, false), "del") => "security screen",
        ((true, false, true, false), "esc") => "Task Manager",
        ((true, false, false, false), "c" | "v" | "x" | "z" | "y" | "a" | "s") => {
            "edit command in most apps"
        }
        _ => return None,
    })
}

/// Checks one remap row before it is saved: `from` is a single key, `to`
/// a key or modifiers+key.
pub fn validate_remap(from: &str, to: &str) -> Result<(String, String), String> {
    let from = from.trim().to_lowercase();
    let k = Key::from_name(&from).ok_or_else(|| format!("unknown key \"{from}\""))?;
    let from = k.name().unwrap_or(&from).to_string();
    let to = to.trim().to_lowercase();
    if to == "block" {
        return Ok((from, to));
    }
    let to = validate_target(&to)?;
    if to == from {
        return Err("a key cannot be remapped to itself".into());
    }
    Ok((from, to))
}

/// Compiles a profile into a keymap ready for the engine.
pub fn compile(kb: &KeyboardCfg, shortcuts: &[Shortcut]) -> Compiled {
    let (text, global, mut problems) = keys_toml(kb, shortcuts);
    let keymap = match Keymap::from_toml(&text) {
        Ok(k) => k,
        Err(e) => {
            problems.push(format!("keyboard profile: {e}"));
            Keymap::default_keymap()
        }
    };
    Compiled {
        keymap,
        global,
        problems,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::{Remap, default_shortcuts};
    use keywright_input::Binding;

    #[test]
    fn reserved_and_remap_checks() {
        assert_eq!(reserved("win+v"), Some("clipboard history"));
        assert_eq!(reserved("hyper+v"), None);
        assert_eq!(reserved("ctrl+alt+k"), None);
        assert_eq!(
            validate_remap(" F1 ", "ctrl+shift+esc"),
            Ok(("f1".into(), "lctrl+lshift+esc".into()))
        );
        assert_eq!(
            validate_remap("ins", "Block"),
            Ok(("ins".into(), "block".into()))
        );
        assert!(validate_remap("nope", "a").is_err());
        assert!(validate_remap("a", "a").is_err());
        assert!(validate_remap("a", "a+b").is_err());
    }

    #[test]
    fn chords_parse_and_print_canonically() {
        let c = Chord::parse(" Hyper+Shift+V ").unwrap();
        assert!(c.hyper && c.shift && !c.ctrl);
        assert_eq!(c.to_string(), "hyper+shift+v");
        assert_eq!(c.label(), "Hyper + Shift + V");
        assert_eq!(
            Chord::parse("control+alt+escape").unwrap().to_string(),
            "ctrl+alt+esc"
        );
        assert!(Chord::parse("ctrl+shift").is_err());
        assert!(Chord::parse("foo+k").is_err());
        assert!(Chord::parse("ctrl+nokey").is_err());
    }

    #[test]
    fn the_default_profile_compiles_without_problems() {
        let c = compile(&KeyboardCfg::default(), &default_shortcuts());
        assert!(c.problems.is_empty(), "{:?}", c.problems);
        assert!(c.global.is_empty());
        let hyper = &c.keymap.layers[c.keymap.layer_id("hyper").unwrap()];
        assert!(hyper.map.contains_key(&Key::from_name("v").unwrap()));
        assert!(hyper.shifted.contains_key(&Key::from_name("v").unwrap()));
        assert!(c.keymap.base.contains_key(&Key::from_name("caps").unwrap()));
    }

    #[test]
    fn another_hyper_key_and_global_shortcuts() {
        let kb = KeyboardCfg {
            hyper_key: "tab".into(),
            hyper_tap: "key".into(),
            ..KeyboardCfg::default()
        };
        let sc = vec![
            Shortcut::new("hyper+v", "clipboard.open"),
            Shortcut::new("ctrl+alt+k", "palette.open"),
            Shortcut::new("k", "palette.open"),
            Shortcut::new("f13", "audio.mute"),
        ];
        let c = compile(&kb, &sc);
        assert!(c.keymap.base.contains_key(&Key::from_name("tab").unwrap()));
        assert!(!c.keymap.base.contains_key(&Key::from_name("caps").unwrap()));
        assert_eq!(c.global.len(), 2);
        assert_eq!(c.problems.len(), 1, "{:?}", c.problems);
    }

    #[test]
    fn clashes_and_invalid_entries_are_reported_not_fatal() {
        let kb = KeyboardCfg {
            remaps: vec![
                Remap {
                    from: "f1".into(),
                    to: "ctrl+z".into(),
                    app: String::new(),
                },
                Remap {
                    from: "f1".into(),
                    to: "esc".into(),
                    app: String::new(),
                },
                Remap {
                    from: "f2".into(),
                    to: "esc".into(),
                    app: "code.exe".into(),
                },
                Remap {
                    from: "caps".into(),
                    to: "esc".into(),
                    app: String::new(),
                },
            ],
            ..KeyboardCfg::default()
        };
        let sc = vec![
            Shortcut::new("hyper+v", "clipboard.open"),
            Shortcut::new("hyper+v", "palette.open"),
            Shortcut::new("hyper+ctrl+v", "palette.open"),
        ];
        let c = compile(&kb, &sc);
        assert_eq!(c.problems.len(), 4, "{:?}", c.problems);
        assert!(c.keymap.apps.contains_key("code.exe"));
    }

    #[test]
    fn actions_with_arguments_survive_the_round_trip() {
        let sc = vec![Shortcut::new("hyper+1", "macro.play:My \"first\" macro")];
        let c = compile(&KeyboardCfg::default(), &sc);
        assert!(c.problems.is_empty(), "{:?}", c.problems);
    }

    #[test]
    fn no_hyper_key_disables_hyper_shortcuts() {
        let kb = KeyboardCfg {
            hyper_key: "none".into(),
            ..KeyboardCfg::default()
        };
        let c = compile(&kb, &[Shortcut::new("hyper+v", "clipboard.open")]);
        assert_eq!(c.problems.len(), 1);
        assert!(c.keymap.base.is_empty());
    }

    #[test]
    fn double_taps_parse_label_and_compile() {
        let c = Chord::parse("Double+Shift").unwrap();
        assert!(c.double && !c.is_hyper() && !c.has_system_modifier());
        assert_eq!(c.to_string(), "double+shift");
        assert_eq!(c.label(), "Shift ×2");
        assert_eq!(
            Chord::parse("double+control").unwrap().to_string(),
            "double+ctrl"
        );
        assert!(Chord::parse("double+a").is_err());
        assert!(Chord::parse("double+win").is_err());
        assert!(Chord::parse("double+shift+a").is_err());
        assert_eq!(reserved("double+shift"), None);

        let kb = KeyboardCfg::default();
        let c = compile(
            &kb,
            &[
                Shortcut::new("double+shift", "palette.open"),
                Shortcut::new("double+lshift", "clipboard.open"),
            ],
        );
        assert_eq!(c.keymap.double_tap.len(), 2, "both shifts, once");
        assert_eq!(c.problems.len(), 1, "{:?}", c.problems);
        assert!(c.global.is_empty());

        // The Hyper key side is left out.
        let kb = KeyboardCfg {
            hyper_key: "rctrl".into(),
            ..KeyboardCfg::default()
        };
        let c = compile(&kb, &[Shortcut::new("double+ctrl", "palette.open")]);
        assert_eq!(c.keymap.double_tap.len(), 1);
        assert!(c.problems.is_empty(), "{:?}", c.problems);
        let c = compile(&kb, &[Shortcut::new("double+rctrl", "palette.open")]);
        assert!(c.keymap.double_tap.is_empty());
        assert_eq!(c.problems.len(), 1);
    }

    #[test]
    fn default_shortcuts_leave_every_arrow_layer_alone() {
        for nav in ["hjkl", "ijkl", "off"] {
            let kb = KeyboardCfg {
                navigation: nav.to_string(),
                ..KeyboardCfg::default()
            };
            let c = compile(&kb, &default_shortcuts());
            assert!(c.problems.is_empty(), "{nav}: {:?}", c.problems);
        }
    }

    #[test]
    fn every_offered_hyper_key_compiles_cleanly() {
        for h in crate::settings::HYPER_KEYS.iter().filter(|h| **h != "none") {
            let kb = KeyboardCfg {
                hyper_key: h.to_string(),
                ..KeyboardCfg::default()
            };
            let c = compile(&kb, &default_shortcuts());
            assert!(c.problems.is_empty(), "{h}: {:?}", c.problems);
            assert!(!c.keymap.layers.is_empty(), "{h}: no Hyper layer");
        }
    }

    #[test]
    fn hyper_shortcuts_can_be_limited_to_one_app() {
        let in_app = |keys: &str, action: &str, app: &str| Shortcut {
            app: app.into(),
            ..Shortcut::new(keys, action)
        };
        let c = compile(
            &KeyboardCfg::default(),
            &[
                Shortcut::new("hyper+g", "palette.open"),
                in_app("hyper+g", "launch:git", " Code.EXE "),
                in_app("hyper+shift+g", "launch:gitk", "code.exe"),
                in_app("hyper+g", "launch:other", "code.exe"),
                in_app("ctrl+alt+g", "launch:git", "code.exe"),
                in_app("double+shift", "launch:git", "code.exe"),
            ],
        );
        let hyper = &c.keymap.layers[c.keymap.layer_id("hyper").unwrap()];
        let g = Key::from_name("g").unwrap();
        let code = &hyper.apps["code.exe"];
        assert_eq!(
            code.map.get(&g),
            Some(&Binding::Command("launch:git".into()))
        );
        assert!(code.shifted.contains_key(&g));
        assert_eq!(
            hyper.map.get(&g),
            Some(&Binding::Command("palette.open".into()))
        );
        // Same keys twice in one app, plus two kinds that can't be per app.
        assert_eq!(c.problems.len(), 3, "{:?}", c.problems);
        assert!(c.global.is_empty() && c.keymap.double_tap.is_empty());
        // Saved settings only mention the app when there is one.
        let text = toml::to_string(&Shortcut::new("hyper+v", "clipboard.open")).unwrap();
        assert!(!text.contains("app"), "{text}");
    }

    #[test]
    fn accents_sit_on_hyper_alt_and_leave_the_rest_alone() {
        let kb = KeyboardCfg::default();
        let (text, _, problems) = keys_toml(&kb, &[Shortcut::new("hyper+v", "clipboard.open")]);
        assert!(problems.is_empty(), "{problems:?}");
        assert!(text.contains("lalt = \"layer:accents\""), "{text}");
        assert!(text.contains("a = \"cmd:accent.type:a\""));
        assert!(text.contains("\"shift+a\" = \"cmd:accent.type:shift+a\""));
        assert!(text.contains("h = \"alt+left\""));
        let c = compile(&kb, &[]);
        assert!(c.problems.is_empty(), "{:?}", c.problems);
        let off = KeyboardCfg {
            accents: false,
            ..kb.clone()
        };
        assert!(!keys_toml(&off, &[]).0.contains("accent"));
        let bad = KeyboardCfg {
            accent_map: vec![crate::accents::AccentKey {
                key: "zz".into(),
                chars: "x".into(),
            }],
            ..kb
        };
        assert_eq!(compile(&bad, &[]).problems.len(), 1);
    }

    #[test]
    fn hyper_alt_letter_reaches_the_app_as_an_accent() {
        use keywright_input::{Engine, KeyEvent, keys};
        let c = compile(
            &KeyboardCfg::default(),
            &[Shortcut::new("hyper+v", "clipboard.open")],
        );
        let mut e = Engine::new(c.keymap);
        let k = |n: &str| Key::from_name(n).unwrap();
        let mut got = Vec::new();
        let press: [(Key, bool, u64); 7] = [
            (keys::CAPS, true, 0),
            (k("lalt"), true, 300),
            (k("a"), true, 400),
            (k("a"), false, 450),
            (k("v"), true, 500),
            (k("v"), false, 550),
            (k("lalt"), false, 600),
        ];
        for (key, down, time) in press {
            let ev = if down {
                KeyEvent::down(key, time)
            } else {
                KeyEvent::up(key, time)
            };
            got.extend(e.process(ev).commands);
        }
        assert_eq!(got, ["accent.type:a", "clipboard.open"]);
    }
}
