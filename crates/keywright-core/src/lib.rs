//! Platform-independent core of Keywright (DECISIONS.md D-009, D-011, D-012).
//!
//! Everything here is pure logic with unit tests: where files live, how the
//! command line is read, the local JSON-RPC protocol, the hot-reload debounce,
//! UI strings and the local log. The Windows shell in `apps/keywright` wires it
//! to the tray, the named pipe and the file watcher.

pub mod accents;
pub mod actions;
pub mod calc;
pub mod cleanup;
pub mod cli;
pub mod clip;
pub mod coexist;
pub mod color;
pub mod debounce;
pub mod desks;
pub mod diag;
pub mod dns;
pub mod dnsq;
pub mod files;
pub mod find;
pub mod fuzzy;
pub mod glow;
pub mod home;
pub mod i18n;
pub mod icon;
pub mod ipc;
pub mod keyboard;
pub mod log;
pub mod look;
pub mod macros;
pub mod net;
pub mod ocr;
pub mod paths;
pub mod place;
pub mod profiles;
pub mod queue;
pub mod rest;
pub mod ring;
pub mod route;
pub mod settings;
pub mod snippets;
pub mod sys;
pub mod text;
pub mod tools;
pub mod update;
pub mod usage;
pub mod vault;
pub mod watch;
pub mod zones;

/// Version shown in the tray menu and `keywright status`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
