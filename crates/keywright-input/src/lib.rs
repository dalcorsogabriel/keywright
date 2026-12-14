//! Keywright's input pipeline, free of any OS dependency.
//!
//! See `docs/research/02-phase-b-synthesis-modules-1-3.md` §1 and
//! `DECISIONS.md` D-004 for the design.

pub mod binding;
pub mod config;
pub mod engine;
pub mod key;

pub use binding::{Binding, Chord, DualRole, Hold, HoldPolicy, LayerId, Tap};
pub use config::{ConfigError, Keymap};
pub use engine::{Engine, KeyEvent, Step};
pub use key::{Key, keys};
