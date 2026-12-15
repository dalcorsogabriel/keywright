//! Command line (D-011). The same `keywright.exe` starts the app or, when it
//! is already running, talks to it over the local pipe.

use std::path::PathBuf;

use crate::ipc::method;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    /// Start the app (tray). `keys` overrides the keyboard config file;
    /// `background` (from "Start with Windows") never opens a window.
    Start {
        keys: Option<PathBuf>,
        background: bool,
    },
    /// Validate a keys.toml and exit.
    Check(PathBuf),
    /// Print the built-in keys.toml.
    PrintDefaults,
    /// Send one JSON-RPC call to the running instance and print the reply.
    Remote {
        method: &'static str,
        name: Option<String>,
    },
    Version,
    Help,
    /// Bad usage; the text says what was wrong.
    Invalid(String),
}

pub const USAGE: &str = "\
Keywright — Windows power utilities

usage:
  keywright                     start (tray icon); if already running, say so
  keywright --keys <file>       start with a specific keys.toml
  keywright --background        start in the tray only, no window (used at sign-in)
  keywright status              show whether it runs, is paused, config errors
  keywright pause | resume      pause or resume keyboard features
  keywright reload              reload the configuration now
  keywright run <action>        run an action, e.g. `keywright run core.toggle_pause`
  keywright quit                stop the running instance
  keywright check <file>        validate a keys.toml
  keywright print-defaults      print the default keys.toml
  keywright version
";

pub fn parse<I: IntoIterator<Item = String>>(args: I) -> Command {
    let mut args: Vec<String> = args.into_iter().collect();
    let before = args.len();
    args.retain(|a| a != "--background");
    let background = args.len() != before;
    match parse_rest(args) {
        Command::Start { keys, .. } => Command::Start { keys, background },
        _ if background => {
            Command::Invalid("`--background` only goes with starting the app".into())
        }
        other => other,
    }
}

fn parse_rest(args: Vec<String>) -> Command {
    let arg = |i: usize| args.get(i).cloned();
    let one = |cmd: Command| {
        if args.len() > 1 {
            Command::Invalid(format!("`{}` takes no arguments", args[0]))
        } else {
            cmd
        }
    };
    let remote = |m: &'static str| {
        one(Command::Remote {
            method: m,
            name: None,
        })
    };
    match args.first().map(String::as_str) {
        None => Command::Start {
            keys: None,
            background: false,
        },
        Some("--keys") => match (arg(1), args.len()) {
            (Some(p), 2) => Command::Start {
                keys: Some(PathBuf::from(p)),
                background: false,
            },
            _ => Command::Invalid("`--keys` needs exactly one file".into()),
        },
        Some("check") => match (arg(1), args.len()) {
            (Some(p), 2) => Command::Check(PathBuf::from(p)),
            _ => Command::Invalid("`check` needs exactly one file".into()),
        },
        Some("print-defaults") => one(Command::PrintDefaults),
        Some("status") => remote(method::STATUS),
        Some("pause") => remote(method::PAUSE),
        Some("resume") => remote(method::RESUME),
        Some("reload") => remote(method::RELOAD),
        Some("quit") => remote(method::QUIT),
        Some("run") => match (arg(1), args.len()) {
            (Some(a), 2) => Command::Remote {
                method: method::RUN_ACTION,
                name: Some(a),
            },
            _ => Command::Invalid("`run` needs exactly one action name".into()),
        },
        Some("version" | "--version" | "-V") => one(Command::Version),
        Some("help" | "--help" | "-h" | "/?") => Command::Help,
        Some(other) => Command::Invalid(format!("unknown command `{other}`")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Command {
        parse(s.split_whitespace().map(String::from))
    }

    #[test]
    fn no_arguments_starts_the_app() {
        assert_eq!(
            p(""),
            Command::Start {
                keys: None,
                background: false
            }
        );
        assert_eq!(
            p("--keys my.toml"),
            Command::Start {
                keys: Some("my.toml".into()),
                background: false
            }
        );
        assert_eq!(
            p("--background"),
            Command::Start {
                keys: None,
                background: true
            }
        );
        assert_eq!(
            p("--keys my.toml --background"),
            Command::Start {
                keys: Some("my.toml".into()),
                background: true
            }
        );
        assert!(matches!(p("status --background"), Command::Invalid(_)));
    }

    #[test]
    fn verbs_become_remote_calls() {
        assert_eq!(
            p("pause"),
            Command::Remote {
                method: method::PAUSE,
                name: None
            }
        );
        assert_eq!(
            p("run window.toggle_topmost"),
            Command::Remote {
                method: method::RUN_ACTION,
                name: Some("window.toggle_topmost".into())
            }
        );
    }

    #[test]
    fn bad_usage_is_reported_not_guessed() {
        assert!(matches!(p("check"), Command::Invalid(_)));
        assert!(matches!(p("pause now"), Command::Invalid(_)));
        assert!(matches!(p("frobnicate"), Command::Invalid(_)));
        assert!(matches!(p("run"), Command::Invalid(_)));
    }
}
