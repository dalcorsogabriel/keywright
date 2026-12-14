//! `keys.toml`: the user-facing keymap format, and its compiled form.
//!
//! ```toml
//! schema_version = 1
//! tapping_term_ms = 200
//!
//! [base]
//! caps = { tap = "esc", tap_shifted = "caps", hold = "layer:hyper" }
//!
//! [layers.hyper]
//! h = "left"                 # acts as Left while held
//! space = "cmd:palette.open" # runs an action
//! t = "ctrl+shift+t"         # taps a shortcut
//!
//! [double_tap]               # tap a modifier twice, nothing in between
//! shift = "cmd:palette.open" # "shift"/"ctrl" mean either side; "alt" is left Alt
//! ```
//!
//! Binding strings: a key name (`"left"`), a shortcut (`"ctrl+shift+t"`),
//! `"cmd:<action>"`, `"layer:<name>"` (while held), `"toggle:<name>"`, `"block"`.

use std::collections::{BTreeMap, HashMap};

use serde::Deserialize;

use crate::binding::{Binding, Chord, DualRole, Hold, HoldPolicy, LayerId, Tap};
use crate::key::Key;

pub const SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_TAPPING_TERM_MS: u32 = 200;
pub const DEFAULT_DOUBLE_TAP_MS: u32 = 300;

/// Keys that can be double-tapped: modifiers whose lone tap does nothing
/// visible. Win is excluded (a lone tap opens Start). Generic names expand
/// to both sides, except "alt", which stays left Alt because AltGr types
/// characters on many layouts.
pub fn double_tap_keys(name: &str) -> Option<Vec<Key>> {
    use crate::key::keys;
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "shift" => vec![keys::LSHIFT, keys::RSHIFT],
        "ctrl" | "control" => vec![keys::LCTRL, keys::RCTRL],
        "alt" | "lalt" => vec![keys::LALT],
        "lshift" => vec![keys::LSHIFT],
        "rshift" => vec![keys::RSHIFT],
        "lctrl" => vec![keys::LCTRL],
        "rctrl" => vec![keys::RCTRL],
        "ralt" | "altgr" => vec![keys::RALT],
        _ => return None,
    })
}

/// The default keymap shipped with Keywright (see docs/research/02, §6).
pub const DEFAULT_KEYS_TOML: &str = include_str!("../default-keys.toml");

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("keys.toml is not valid TOML: {0}")]
    Toml(String),
    #[error("keys.toml has schema_version {found}, this Keywright understands {SCHEMA_VERSION}")]
    Schema { found: u32 },
    #[error("[{section}] {key}: unknown key name \"{name}\"")]
    UnknownKey {
        section: String,
        key: String,
        name: String,
    },
    #[error("[{section}] {key}: \"{value}\" refers to layer \"{layer}\", which is not defined")]
    UnknownLayer {
        section: String,
        key: String,
        value: String,
        layer: String,
    },
    #[error("[{section}] {key}: {message}")]
    Invalid {
        section: String,
        key: String,
        message: String,
    },
}

/// A compiled keymap, ready for the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Keymap {
    pub tapping_term_ms: u32,
    pub base: HashMap<Key, Binding>,
    pub layers: Vec<Layer>,
    /// Per-app overrides of the base layer, keyed by lower-case exe name
    /// (`[apps."code.exe"]`). Looked up before `base` while that app has focus.
    pub apps: HashMap<String, HashMap<Key, Binding>>,
    /// Actions run when a modifier is tapped twice with nothing in between
    /// (`[double_tap]`). The taps themselves still reach Windows.
    pub double_tap: HashMap<Key, String>,
    /// Longest tap, and longest gap between the two taps.
    pub double_tap_ms: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layer {
    pub name: String,
    /// When false (the default), keys without a binding on this layer are
    /// swallowed while it is active, so a held Hyper never types stray letters.
    /// Modifiers always fall through.
    pub fallthrough: bool,
    pub map: HashMap<Key, Binding>,
    /// Bindings used while Shift is also held (`"shift+v" = ...`).
    pub shifted: HashMap<Key, Binding>,
    /// Bindings that apply only while one app has focus, keyed by lower-case
    /// exe name (`[layers.hyper.apps."code.exe"]`). Looked up before `map`.
    pub apps: HashMap<String, AppKeys>,
}

/// One app's bindings on a layer.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppKeys {
    pub map: HashMap<Key, Binding>,
    pub shifted: HashMap<Key, Binding>,
}

impl Keymap {
    pub fn layer_id(&self, name: &str) -> Option<LayerId> {
        self.layers.iter().position(|l| l.name == name)
    }

    /// Parses and validates a `keys.toml`.
    pub fn from_toml(text: &str) -> Result<Keymap, ConfigError> {
        let raw: RawKeymap = toml::from_str(text).map_err(|e| ConfigError::Toml(e.to_string()))?;
        if raw.schema_version != SCHEMA_VERSION {
            return Err(ConfigError::Schema {
                found: raw.schema_version,
            });
        }
        let names: Vec<String> = raw.layers.keys().cloned().collect();
        let mut keymap = Keymap {
            tapping_term_ms: raw.tapping_term_ms.unwrap_or(DEFAULT_TAPPING_TERM_MS),
            base: HashMap::new(),
            layers: Vec::new(),
            apps: HashMap::new(),
            double_tap: HashMap::new(),
            double_tap_ms: raw.double_tap_ms.unwrap_or(DEFAULT_DOUBLE_TAP_MS),
        };
        if !(100..=1000).contains(&keymap.double_tap_ms) {
            return Err(ConfigError::Invalid {
                section: "top level".into(),
                key: "double_tap_ms".into(),
                message: "must be between 100 and 1000".into(),
            });
        }
        for (name, value) in &raw.double_tap {
            let here = Here {
                section: "double_tap",
                key: name,
            };
            let keys = double_tap_keys(name).ok_or_else(|| {
                here.invalid("only shift, ctrl, alt (or lshift, rshift, lctrl, rctrl, lalt, ralt) can be double-tapped")
            })?;
            let cmd = value
                .trim()
                .strip_prefix("cmd:")
                .ok_or_else(|| here.invalid("a double tap runs an action: \"cmd:<action>\""))?;
            let cmd = command(&here, cmd)?;
            for k in keys {
                if keymap.double_tap.insert(k, cmd.clone()).is_some() {
                    return Err(here
                        .invalid("this key is double-tapped twice (two names for the same key)"));
                }
            }
        }
        let ctx = Ctx { layers: &names };
        keymap.base = ctx.compile_map("base", &raw.base)?;
        for name in &names {
            let raw_layer = &raw.layers[name];
            let section = format!("layers.{name}");
            let (map, shifted) = ctx.compile_split(&section, &raw_layer.keys)?;
            let mut apps = HashMap::new();
            for (app, keys) in &raw_layer.apps {
                let section = format!("layers.{name}.apps.\"{app}\"");
                let (map, shifted) = ctx.compile_split(&section, keys)?;
                apps.insert(app.trim().to_lowercase(), AppKeys { map, shifted });
            }
            keymap.layers.push(Layer {
                name: name.clone(),
                fallthrough: raw_layer.fallthrough,
                map,
                shifted,
                apps,
            });
        }
        for (app, map) in &raw.apps {
            let section = format!("apps.\"{app}\"");
            keymap
                .apps
                .insert(app.trim().to_lowercase(), ctx.compile_map(&section, map)?);
        }
        Ok(keymap)
    }

    pub fn default_keymap() -> Keymap {
        Keymap::from_toml(DEFAULT_KEYS_TOML).expect("the built-in keys.toml is valid")
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawKeymap {
    schema_version: u32,
    tapping_term_ms: Option<u32>,
    #[serde(default)]
    base: BTreeMap<String, RawBinding>,
    #[serde(default)]
    layers: BTreeMap<String, RawLayer>,
    #[serde(default)]
    apps: BTreeMap<String, BTreeMap<String, RawBinding>>,
    #[serde(default)]
    double_tap: BTreeMap<String, String>,
    double_tap_ms: Option<u32>,
}

fn is_shifted_name(k: &str) -> bool {
    let l = k.trim().to_ascii_lowercase();
    l.starts_with("shift+") && l.len() > 6
}

fn strip_shift(k: &str) -> &str {
    &k.trim()[6..]
}

#[derive(Deserialize)]
struct RawLayer {
    #[serde(default)]
    fallthrough: bool,
    #[serde(default)]
    apps: BTreeMap<String, BTreeMap<String, RawBinding>>,
    #[serde(flatten)]
    keys: BTreeMap<String, RawBinding>,
}

#[derive(Deserialize, Clone)]
#[serde(untagged)]
enum RawBinding {
    Simple(String),
    Dual(RawDual),
}

#[derive(Deserialize, Clone)]
#[serde(deny_unknown_fields)]
struct RawDual {
    tap: String,
    hold: String,
    tap_shifted: Option<String>,
    policy: Option<String>,
    term_ms: Option<u32>,
}

struct Ctx<'a> {
    layers: &'a [String],
}

type Split = (HashMap<Key, Binding>, HashMap<Key, Binding>);

impl Ctx<'_> {
    /// Compiles a layer's keys, splitting `"shift+x"` names into the
    /// shifted map.
    fn compile_split(
        &self,
        section: &str,
        keys: &BTreeMap<String, RawBinding>,
    ) -> Result<Split, ConfigError> {
        let (plain, shifted): (BTreeMap<_, _>, BTreeMap<_, _>) = keys
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .partition(|(k, _)| !is_shifted_name(k));
        let shifted: BTreeMap<String, RawBinding> = shifted
            .into_iter()
            .map(|(k, v)| (strip_shift(&k).to_string(), v))
            .collect();
        Ok((
            self.compile_map(section, &plain)?,
            self.compile_map(section, &shifted)?,
        ))
    }

    fn compile_map(
        &self,
        section: &str,
        raw: &BTreeMap<String, RawBinding>,
    ) -> Result<HashMap<Key, Binding>, ConfigError> {
        let mut map = HashMap::new();
        for (key_name, value) in raw {
            let key = Key::from_name(key_name).ok_or_else(|| ConfigError::UnknownKey {
                section: section.into(),
                key: key_name.clone(),
                name: key_name.clone(),
            })?;
            let here = Here {
                section,
                key: key_name,
            };
            let binding = match value {
                RawBinding::Simple(s) => self.binding(&here, s)?,
                RawBinding::Dual(d) => Binding::DualRole(self.dual(&here, d)?),
            };
            if map.insert(key, binding).is_some() {
                return Err(here.invalid("this key is bound twice (two names for the same key)"));
            }
        }
        Ok(map)
    }

    fn binding(&self, here: &Here, value: &str) -> Result<Binding, ConfigError> {
        let v = value.trim();
        if v.eq_ignore_ascii_case("block") {
            return Ok(Binding::Block);
        }
        if let Some(cmd) = v.strip_prefix("cmd:") {
            return command(here, cmd).map(Binding::Command);
        }
        if let Some(layer) = v.strip_prefix("layer:") {
            return self.layer(here, value, layer).map(Binding::Momentary);
        }
        if let Some(layer) = v.strip_prefix("toggle:") {
            return self.layer(here, value, layer).map(Binding::Toggle);
        }
        let chord = parse_chord(here, v)?;
        Ok(if chord.mods.is_empty() {
            Binding::Remap(chord.key)
        } else {
            Binding::Chord(chord)
        })
    }

    fn dual(&self, here: &Here, raw: &RawDual) -> Result<DualRole, ConfigError> {
        let hold = if let Some(layer) = raw.hold.trim().strip_prefix("layer:") {
            Hold::Layer(self.layer(here, &raw.hold, layer)?)
        } else {
            let k = parse_key(here, raw.hold.trim())?;
            if !k.is_modifier() {
                return Err(here.invalid("hold must be \"layer:<name>\" or a modifier key"));
            }
            Hold::Modifier(k)
        };
        let policy = match raw.policy.as_deref().map(str::trim) {
            None => HoldPolicy::default(),
            Some("hold-on-other-press") => HoldPolicy::HoldOnOtherPress,
            Some("permissive") => HoldPolicy::Permissive,
            Some("timeout") => HoldPolicy::Timeout,
            Some(other) => {
                return Err(here.invalid(&format!(
                    "unknown policy \"{other}\" (use hold-on-other-press, permissive or timeout)"
                )));
            }
        };
        if raw.term_ms == Some(0) {
            return Err(here.invalid("term_ms must be greater than 0"));
        }
        Ok(DualRole {
            tap: tap(here, &raw.tap)?,
            tap_shifted: raw
                .tap_shifted
                .as_deref()
                .map(|t| tap(here, t))
                .transpose()?,
            hold,
            policy,
            term_ms: raw.term_ms,
        })
    }

    fn layer(&self, here: &Here, value: &str, name: &str) -> Result<LayerId, ConfigError> {
        let name = name.trim();
        self.layers
            .iter()
            .position(|l| l == name)
            .ok_or_else(|| ConfigError::UnknownLayer {
                section: here.section.into(),
                key: here.key.into(),
                value: value.into(),
                layer: name.into(),
            })
    }
}

struct Here<'a> {
    section: &'a str,
    key: &'a str,
}

impl Here<'_> {
    fn invalid(&self, message: &str) -> ConfigError {
        ConfigError::Invalid {
            section: self.section.into(),
            key: self.key.into(),
            message: message.into(),
        }
    }
}

fn tap(here: &Here, value: &str) -> Result<Tap, ConfigError> {
    let v = value.trim();
    if v.is_empty() || v.eq_ignore_ascii_case("nothing") {
        return Ok(Tap::Nothing);
    }
    if let Some(cmd) = v.strip_prefix("cmd:") {
        return command(here, cmd).map(Tap::Command);
    }
    let chord = parse_chord(here, v)?;
    Ok(if chord.mods.is_empty() {
        Tap::Key(chord.key)
    } else {
        Tap::Chord(chord)
    })
}

fn command(here: &Here, cmd: &str) -> Result<String, ConfigError> {
    let cmd = cmd.trim();
    // Action names are `module.verb`, optionally with an argument after a
    // colon (`launch:notes`, `macro.play:My macro`).
    let valid = !cmd.is_empty() && !cmd.chars().any(char::is_control);
    if valid {
        Ok(cmd.to_string())
    } else {
        Err(here.invalid(&format!("\"cmd:{cmd}\" is not a valid action name")))
    }
}

fn parse_chord(here: &Here, value: &str) -> Result<Chord, ConfigError> {
    let parts: Vec<&str> = value.split('+').map(str::trim).collect();
    let (last, mods) = parts.split_last().expect("split always yields one part");
    let key = parse_key(here, last)?;
    let mut out = Vec::new();
    for m in mods {
        let k = parse_key(here, m)?;
        if !k.is_modifier() {
            return Err(here.invalid(&format!("\"{m}\" in \"{value}\" is not a modifier")));
        }
        out.push(k);
    }
    Ok(Chord { mods: out, key })
}

fn parse_key(here: &Here, name: &str) -> Result<Key, ConfigError> {
    Key::from_name(name).ok_or_else(|| ConfigError::UnknownKey {
        section: here.section.into(),
        key: here.key.into(),
        name: name.into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::key::keys;

    #[test]
    fn default_keymap_compiles() {
        let km = Keymap::default_keymap();
        let hyper = km.layer_id("hyper").unwrap();
        match &km.base[&keys::CAPS] {
            Binding::DualRole(d) => {
                assert_eq!(d.tap, Tap::Key(keys::ESC));
                assert_eq!(d.tap_shifted, Some(Tap::Key(keys::CAPS)));
                assert_eq!(d.hold, Hold::Layer(hyper));
            }
            other => panic!("caps is {other:?}"),
        }
        assert_eq!(km.layers[hyper].map[&keys::H], Binding::Remap(keys::LEFT));
        assert_eq!(
            km.layers[hyper].map[&keys::SPACE],
            Binding::Command("palette.open".into())
        );
    }

    #[test]
    fn reports_readable_errors() {
        let err =
            Keymap::from_toml("schema_version = 1\n[base]\ncaps = \"layer:nope\"").unwrap_err();
        assert_eq!(
            err.to_string(),
            "[base] caps: \"layer:nope\" refers to layer \"nope\", which is not defined"
        );

        let err = Keymap::from_toml("schema_version = 1\n[base]\nfoo = \"esc\"").unwrap_err();
        assert!(matches!(err, ConfigError::UnknownKey { .. }), "{err}");

        let err = Keymap::from_toml("schema_version = 1\n[base]\nq = \"a+b\"").unwrap_err();
        assert!(err.to_string().contains("is not a modifier"), "{err}");

        let err = Keymap::from_toml("schema_version = 2").unwrap_err();
        assert_eq!(err, ConfigError::Schema { found: 2 });

        let err =
            Keymap::from_toml("schema_version = 1\n[base]\ncaps = { tap = \"esc\", hold = \"a\" }")
                .unwrap_err();
        assert!(err.to_string().contains("hold must be"), "{err}");

        let err = Keymap::from_toml("schema_version = 1\n[base]\nesc = \"a\"\nescape = \"b\"")
            .unwrap_err();
        assert!(err.to_string().contains("bound twice"), "{err}");
    }

    #[test]
    fn parses_every_binding_form() {
        let km = Keymap::from_toml(
            r#"
            schema_version = 1
            tapping_term_ms = 150
            [base]
            a = "block"
            b = "toggle:nav"
            c = "layer:nav"
            d = "ctrl+shift+t"
            e = { tap = "cmd:x.y", hold = "lctrl", policy = "permissive", term_ms = 180 }
            [layers.nav]
            fallthrough = true
            h = "left"
            "#,
        )
        .unwrap();
        let nav = km.layer_id("nav").unwrap();
        assert_eq!(km.tapping_term_ms, 150);
        assert_eq!(km.base[&keys::A], Binding::Block);
        assert_eq!(km.base[&Key::from_name("b").unwrap()], Binding::Toggle(nav));
        assert_eq!(km.base[&keys::C], Binding::Momentary(nav));
        assert_eq!(
            km.base[&Key::from_name("d").unwrap()],
            Binding::Chord(Chord {
                mods: vec![keys::LCTRL, keys::LSHIFT],
                key: keys::T
            })
        );
        assert_eq!(
            km.base[&keys::E],
            Binding::DualRole(DualRole {
                tap: Tap::Command("x.y".into()),
                tap_shifted: None,
                hold: Hold::Modifier(keys::LCTRL),
                policy: HoldPolicy::Permissive,
                term_ms: Some(180),
            })
        );
        assert!(km.layers[nav].fallthrough);
    }
}
