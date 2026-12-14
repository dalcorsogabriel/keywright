//! What a key does on a layer.

use crate::key::Key;

/// Index of a layer in [`crate::config::Keymap::layers`].
pub type LayerId = usize;

/// The action of a key on a given layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Binding {
    /// Acts as another key: press and release follow the physical key, so
    /// auto-repeat and held modifiers keep working (`h = "left"`).
    Remap(Key),
    /// Taps a shortcut once when the key goes down (`t = "ctrl+shift+t"`).
    Chord(Chord),
    /// Runs a named action (a module "verb") when the key goes down.
    Command(String),
    /// Activates a layer while the key is held.
    Momentary(LayerId),
    /// Switches a layer on or off.
    Toggle(LayerId),
    /// One thing on tap, another on hold.
    DualRole(DualRole),
    /// Swallows the key.
    Block,
}

/// A shortcut: modifiers held around one key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chord {
    pub mods: Vec<Key>,
    pub key: Key,
}

/// What a dual-role key does when tapped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Tap {
    Key(Key),
    Chord(Chord),
    Command(String),
    Nothing,
}

/// What a dual-role key does while held.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Hold {
    /// Activates a layer. This is how the *virtual* Hyper key works: nothing is
    /// sent to Windows, so the Office-key shortcuts never fire.
    Layer(LayerId),
    /// Acts as a real modifier (e.g. Ctrl).
    Modifier(Key),
}

/// When an undecided dual-role key becomes a hold.
#[derive(Copy, Clone, Debug, PartialEq, Eq, Default)]
pub enum HoldPolicy {
    /// As soon as another key goes down. Best for a Hyper key: Hyper+V reacts
    /// immediately.
    #[default]
    HoldOnOtherPress,
    /// When another key is pressed *and released* while it is held. Best for
    /// home-row keys, where fast typing rolls over.
    Permissive,
    /// Only when the tapping term runs out.
    Timeout,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DualRole {
    pub tap: Tap,
    /// Tap used instead when Shift is physically held at press time
    /// (default config: Shift+CapsLock = real Caps Lock).
    pub tap_shifted: Option<Tap>,
    pub hold: Hold,
    pub policy: HoldPolicy,
    /// Overrides the keymap's tapping term.
    pub term_ms: Option<u32>,
}
