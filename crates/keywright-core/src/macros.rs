//! Macro model (module 2): recorded steps, simplification and timing.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Button {
    Left,
    Right,
    Middle,
    X1,
    X2,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Action {
    /// Scancode (0xE0xx for extended keys) going down or up.
    Key {
        sc: u16,
        down: bool,
    },
    /// A mouse button at an absolute screen position. `rel` is the position
    /// relative to the window under the cursor (0..1), with its exe name, so
    /// playback can follow a moved window.
    Button {
        button: Button,
        down: bool,
        x: i32,
        y: i32,
        rel: Option<(f32, f32, String)>,
    },
    Move {
        x: i32,
        y: i32,
    },
    Wheel {
        delta: i32,
        horizontal: bool,
    },
    /// Types text (added in the editor).
    Text(String),
    /// Runs a Keywright action (added in the editor), e.g. `launch:notes`.
    Run(String),
    /// Holds the macro until a window is in front (added in the editor).
    WaitWindow(WaitWindow),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitWindow {
    /// Exe name, with or without ".exe" ("" = any program).
    pub exe: String,
    /// Part of the title, any case ("" = any title).
    pub title: String,
    /// Give up, and stop the macro, after this many seconds.
    pub timeout_s: u32,
}

impl WaitWindow {
    /// `None` when neither the program nor the title says what to wait for.
    pub fn new(exe: &str, title: &str, timeout_s: u32) -> Option<WaitWindow> {
        let w = WaitWindow {
            exe: exe.trim().to_lowercase(),
            title: title.trim().to_string(),
            timeout_s: timeout_s.clamp(1, 600),
        };
        (!w.exe.is_empty() || !w.title.is_empty()).then_some(w)
    }

    pub fn matches(&self, exe: &str, title: &str) -> bool {
        let bare = |s: &str| {
            let s = s.to_lowercase();
            s.strip_suffix(".exe").map(str::to_string).unwrap_or(s)
        };
        (self.exe.is_empty() || bare(&self.exe) == bare(exe))
            && title.to_lowercase().contains(&self.title.to_lowercase())
    }

    /// "notepad.exe “Report”" for lists.
    pub fn target(&self) -> String {
        match (self.exe.is_empty(), self.title.is_empty()) {
            (false, false) => format!("{} \u{201c}{}\u{201d}", self.exe, self.title),
            (false, true) => self.exe.clone(),
            _ => format!("\u{201c}{}\u{201d}", self.title),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    /// Milliseconds since the previous step.
    pub delay_ms: u32,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Macro {
    pub name: String,
    pub steps: Vec<Step>,
    /// Unix seconds.
    pub created: u64,
    #[serde(default = "one")]
    pub speed: f32,
    #[serde(default = "one_u")]
    pub repeat: u32,
}

fn one() -> f32 {
    1.0
}
fn one_u() -> u32 {
    1
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Library {
    pub macros: Vec<Macro>,
}

impl Library {
    pub fn get(&self, name: &str) -> Option<&Macro> {
        self.macros
            .iter()
            .find(|m| m.name.eq_ignore_ascii_case(name))
    }
    /// Adds or replaces by name.
    pub fn put(&mut self, m: Macro) {
        self.macros
            .retain(|x| !x.name.eq_ignore_ascii_case(&m.name));
        self.macros.insert(0, m);
    }
    pub fn remove(&mut self, name: &str) {
        self.macros.retain(|x| !x.name.eq_ignore_ascii_case(name));
    }
    /// A free "Macro N" name.
    pub fn next_name(&self) -> String {
        (1..)
            .map(|n| format!("Macro {n}"))
            .find(|n| self.get(n).is_none())
            .unwrap_or_default()
    }
}

/// Cleans a raw recording:
/// * mouse moves closer than `min_px` to the previous kept one are merged
///   (their delay is carried over), and the last move before a click is kept;
/// * a trailing key-down of the stop hotkey is not part of it (the caller
///   strips commands), but unmatched key-ups at the start are dropped.
pub fn simplify(steps: Vec<Step>, min_px: i32) -> Vec<Step> {
    let mut out: Vec<Step> = Vec::with_capacity(steps.len());
    let mut carry = 0u32;
    let mut last_move: Option<(i32, i32)> = None;
    let mut seen_down = std::collections::HashSet::new();
    for (i, s) in steps.iter().enumerate() {
        match &s.action {
            Action::Move { x, y } => {
                let next_is_click = matches!(
                    steps.get(i + 1).map(|n| &n.action),
                    Some(Action::Button { .. })
                );
                let far = last_move
                    .is_none_or(|(lx, ly)| (x - lx).abs() >= min_px || (y - ly).abs() >= min_px);
                if far || next_is_click {
                    out.push(Step {
                        delay_ms: s.delay_ms + carry,
                        action: s.action.clone(),
                    });
                    carry = 0;
                    last_move = Some((*x, *y));
                } else {
                    carry += s.delay_ms;
                }
            }
            Action::Key { sc, down: false } if !seen_down.contains(sc) => {
                carry += s.delay_ms;
            }
            a => {
                if let Action::Key { sc, down: true } = a {
                    seen_down.insert(*sc);
                }
                out.push(Step {
                    delay_ms: s.delay_ms + carry,
                    action: a.clone(),
                });
                carry = 0;
            }
        }
    }
    out
}

/// Delay to wait before a step at `speed` (2.0 = twice as fast), capped so
/// a long pause in a recording does not freeze playback for minutes.
pub fn scaled_delay(delay_ms: u32, speed: f32) -> u32 {
    let speed = if speed.is_finite() && speed > 0.0 {
        speed
    } else {
        1.0
    };
    ((delay_ms as f32 / speed).round() as u32).min(30_000)
}

/// Total duration of one run, for the UI.
pub fn duration_ms(m: &Macro) -> u64 {
    m.steps
        .iter()
        .map(|s| u64::from(scaled_delay(s.delay_ms, m.speed)))
        .sum()
}

/// Keys still held at the end of a macro, so the player can release them.
pub fn held_at_end(steps: &[Step]) -> Vec<u16> {
    let mut held = Vec::new();
    for s in steps {
        if let Action::Key { sc, down } = s.action {
            held.retain(|k| *k != sc);
            if down {
                held.push(sc);
            }
        }
    }
    held
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mv(d: u32, x: i32, y: i32) -> Step {
        Step {
            delay_ms: d,
            action: Action::Move { x, y },
        }
    }
    fn key(d: u32, sc: u16, down: bool) -> Step {
        Step {
            delay_ms: d,
            action: Action::Key { sc, down },
        }
    }

    #[test]
    fn small_moves_merge_but_the_one_before_a_click_stays() {
        let click = Step {
            delay_ms: 5,
            action: Action::Button {
                button: Button::Left,
                down: true,
                x: 13,
                y: 13,
                rel: None,
            },
        };
        let s = simplify(
            vec![
                mv(10, 0, 0),
                mv(10, 2, 2),
                mv(10, 5, 5),
                mv(10, 13, 13),
                click.clone(),
            ],
            8,
        );
        assert_eq!(s.len(), 3);
        assert_eq!(s[1].delay_ms, 30); // carried delays of merged moves
        assert_eq!(s[2], click);
    }

    #[test]
    fn leading_key_ups_are_dropped() {
        let s = simplify(
            vec![
                key(0, 0x1E, false),
                key(10, 0x1F, true),
                key(10, 0x1F, false),
            ],
            8,
        );
        assert_eq!(s, vec![key(10, 0x1F, true), key(10, 0x1F, false)]);
    }

    #[test]
    fn speed_and_caps() {
        assert_eq!(scaled_delay(100, 2.0), 50);
        assert_eq!(scaled_delay(100, 0.0), 100);
        assert_eq!(scaled_delay(10_000_000, 1.0), 30_000);
    }

    #[test]
    fn held_keys_are_found() {
        let steps = vec![key(0, 0x2A, true), key(0, 0x1E, true), key(0, 0x1E, false)];
        assert_eq!(held_at_end(&steps), vec![0x2A]);
    }

    #[test]
    fn a_wait_matches_program_and_part_of_the_title() {
        let w = WaitWindow::new(" Notepad ", "report", 0).unwrap();
        assert_eq!(w.timeout_s, 1);
        assert!(w.matches("notepad.exe", "My Report - Notepad"));
        assert!(!w.matches("notepad.exe", "Untitled"));
        assert!(!w.matches("notepad++.exe", "report"));
        let any = WaitWindow::new("", "PRÉVIA", 10).unwrap();
        assert!(any.matches("x.exe", "prévia de impressão"));
        assert!(WaitWindow::new(" ", "", 10).is_none());
    }

    #[test]
    fn library_names() {
        let mut lib = Library::default();
        assert_eq!(lib.next_name(), "Macro 1");
        lib.put(Macro {
            name: "Macro 1".into(),
            steps: vec![],
            created: 0,
            speed: 1.0,
            repeat: 1,
        });
        assert_eq!(lib.next_name(), "Macro 2");
        assert!(lib.get("macro 1").is_some());
        lib.remove("MACRO 1");
        assert!(lib.macros.is_empty());
    }
}
