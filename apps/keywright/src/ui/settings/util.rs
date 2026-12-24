//! Small pure helpers of the settings editors (kept apart so they can be
//! unit-tested without the large view code).

use keywright_core::actions;
use keywright_core::i18n::Lang;
use keywright_core::keyboard;
use keywright_core::macros::Action;

use super::tr;

/// Lower-case exe names from free text ("Brave, C:\x\Code.exe" →
/// brave.exe, code.exe).
pub(super) fn exe_names(text: &str) -> Vec<String> {
    text.split([',', ';', '\n'])
        .map(|s| s.trim().trim_matches('"').to_lowercase())
        .map(|s| s.rsplit(['\\', '/']).next().unwrap_or_default().to_string())
        .filter(|s| !s.is_empty())
        .map(|s| {
            if s.contains('.') {
                s
            } else {
                format!("{s}.exe")
            }
        })
        .collect()
}

pub(super) fn speed_options() -> Vec<(String, String)> {
    ["0.25", "0.5", "1", "1.5", "2", "4", "10"]
        .iter()
        .map(|v| (v.to_string(), format!("×{v}")))
        .collect()
}

pub(super) fn speed_key(v: f32) -> String {
    ["0.25", "0.5", "1", "1.5", "2", "4", "10"]
        .iter()
        .min_by(|a, b| {
            let da = (a.parse::<f32>().unwrap_or(1.0) - v).abs();
            let db = (b.parse::<f32>().unwrap_or(1.0) - v).abs();
            da.total_cmp(&db)
        })
        .map_or_else(|| "1".into(), |s| s.to_string())
}

/// "lctrl+lshift+esc" → "Ctrl + Shift + Esc".
pub(super) fn label_combo(combo: &str) -> String {
    combo
        .split('+')
        .map(|k| match k {
            "lctrl" | "rctrl" | "ctrl" => "Ctrl".to_string(),
            "lalt" | "alt" => "Alt".to_string(),
            "ralt" => "AltGr".to_string(),
            "lshift" | "rshift" | "shift" => "Shift".to_string(),
            "lwin" | "rwin" | "win" => "Win".to_string(),
            other => keyboard::key_label(other),
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

/// One macro step in words.
pub(super) fn step_text(a: &Action, lang: Lang) -> String {
    let pt = lang == Lang::Pt;
    match a {
        Action::Key { sc, down } => {
            let name = keywright_input::Key(*sc)
                .name()
                .map_or_else(|| format!("sc {sc:#06x}"), keyboard::key_label);
            format!("{name} {}", if *down { "↓" } else { "↑" })
        }
        Action::Button {
            button, down, x, y, ..
        } => {
            let b = match button {
                keywright_core::macros::Button::Left => tr(pt, "Left button", "Botão esquerdo"),
                keywright_core::macros::Button::Right => tr(pt, "Right button", "Botão direito"),
                keywright_core::macros::Button::Middle => tr(pt, "Middle button", "Botão do meio"),
                keywright_core::macros::Button::X1 => "X1",
                keywright_core::macros::Button::X2 => "X2",
            };
            format!("{b} {} ({x}, {y})", if *down { "↓" } else { "↑" })
        }
        Action::Move { x, y } => format!("{} ({x}, {y})", tr(pt, "Move to", "Mover para")),
        Action::Wheel { delta, horizontal } => format!(
            "{} {delta}",
            if *horizontal {
                tr(pt, "Wheel sideways", "Roda para o lado")
            } else {
                tr(pt, "Wheel", "Roda")
            }
        ),
        Action::Text(t) => {
            let short: String = t.chars().take(60).collect();
            format!("{} \"{short}\"", tr(pt, "Type", "Digitar"))
        }
        Action::Run(id) => format!(
            "{} {}",
            tr(pt, "Run", "Rodar"),
            actions::find(id).map_or(id.as_str(), |a| a.label(lang))
        ),
        Action::WaitWindow(w) => {
            let t = w.target();
            if pt {
                format!("Esperar a janela {t} (até {} s)", w.timeout_s)
            } else {
                format!("Wait for the window {t} (up to {} s)", w.timeout_s)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exe_names_are_normalized() {
        assert_eq!(
            exe_names("Brave, C:\\Tools\\Code.exe;\"KeePassXC\"\n proton pass.exe"),
            vec!["brave.exe", "code.exe", "keepassxc.exe", "proton pass.exe"]
        );
        assert!(exe_names(" , ;").is_empty());
    }

    #[test]
    fn speeds_round_to_known_values() {
        assert_eq!(speed_key(1.0), "1");
        assert_eq!(speed_key(0.3), "0.25");
        assert_eq!(speed_key(3.5), "4");
    }

    #[test]
    fn combos_read_well() {
        assert_eq!(label_combo("lctrl+lshift+esc"), "Ctrl + Shift + Esc");
    }
}
