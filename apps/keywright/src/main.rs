//! Keywright — tray app and CLI in one exe (DECISIONS.md D-008, D-011).
//!
//! `keywright` starts the tray app (keyboard engine, config hot reload, local
//! API). Any other verb talks to the running instance; see `keywright help`.

// A tray app has no console window. CLI verbs attach to the parent console.
#![cfg_attr(windows, windows_subsystem = "windows")]

use std::path::Path;
use std::process::ExitCode;

use keywright_core::cli::{self, Command};
use keywright_input::Keymap;
use keywright_input::config::DEFAULT_KEYS_TOML;

#[cfg(windows)]
mod ui;
#[cfg(windows)]
mod win;

fn main() -> ExitCode {
    let mut command = cli::parse(std::env::args().skip(1));
    let setup = std::env::current_exe().is_ok_and(|e| {
        e.file_name()
            .is_some_and(|n| cli::is_setup_file(&n.to_string_lossy()))
    });
    if setup && std::env::args().len() < 2 {
        command = Command::Install { quiet: false };
    }
    #[cfg(windows)]
    if !matches!(command, Command::Start { .. }) {
        win::console::attach();
    }
    match command {
        Command::Start {
            keys,
            background,
            open,
        } => start(keys, background, open),
        Command::Check(path) => check(&path),
        Command::PrintDefaults => {
            print!("{DEFAULT_KEYS_TOML}");
            ExitCode::SUCCESS
        }
        Command::Remote { method, name } => remote(method, name),
        Command::Install { quiet } => install(quiet),
        Command::Uninstall { quiet } => uninstall(quiet),
        Command::Version => {
            println!("keywright {}", keywright_core::VERSION);
            ExitCode::SUCCESS
        }
        Command::Help => {
            print!("{}", cli::USAGE);
            ExitCode::SUCCESS
        }
        Command::Invalid(why) => {
            eprintln!("{why}\n\n{}", cli::USAGE);
            ExitCode::from(2)
        }
    }
}

/// Reads and validates a keys.toml.
pub fn load_keys(path: &Path) -> Result<Keymap, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    Keymap::from_toml(&text).map_err(|e| format!("{}: {e}", path.display()))
}

fn check(path: &Path) -> ExitCode {
    match load_keys(path) {
        Ok(km) => {
            println!(
                "{}: OK ({} base bindings, {} layers)",
                path.display(),
                km.base.len(),
                km.layers.len()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn start(keys: Option<std::path::PathBuf>, background: bool, open: Option<String>) -> ExitCode {
    win::app::run(keys, background, open)
}

#[cfg(windows)]
fn remote(method: &'static str, name: Option<String>) -> ExitCode {
    win::pipe::cli_call(method, name)
}

#[cfg(windows)]
fn install(quiet: bool) -> ExitCode {
    win::setup::install(quiet)
}

#[cfg(windows)]
fn uninstall(quiet: bool) -> ExitCode {
    win::setup::uninstall(quiet)
}

#[cfg(not(windows))]
fn install(_quiet: bool) -> ExitCode {
    eprintln!("Keywright runs on Windows.");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn uninstall(_quiet: bool) -> ExitCode {
    eprintln!("Keywright runs on Windows.");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn start(_keys: Option<std::path::PathBuf>, _background: bool, _open: Option<String>) -> ExitCode {
    eprintln!("Keywright runs on Windows. `keywright check <file>` works everywhere.");
    ExitCode::FAILURE
}

#[cfg(not(windows))]
fn remote(_method: &'static str, _name: Option<String>) -> ExitCode {
    eprintln!("Keywright runs on Windows.");
    ExitCode::FAILURE
}
