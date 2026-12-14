//! Other tools that do the same job: when they run at the same time as
//! Keywright, keys or mouse gestures can be handled twice. Pure logic over a
//! list of running executable names; the app takes the process snapshot.

use crate::settings::Settings;

/// A tool found running that overlaps with an enabled Keywright module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Overlap {
    pub tool: &'static str,
    /// Something will likely be handled twice (otherwise just a heads-up).
    pub conflict: bool,
    pub en: String,
    pub pt: String,
}

fn has(procs: &[String], names: &[&str]) -> bool {
    procs
        .iter()
        .any(|p| names.iter().any(|n| p.eq_ignore_ascii_case(n)))
}

/// Overlaps between running tools (`procs`, lower-case exe names) and the
/// modules turned on in `s`.
pub fn overlaps(procs: &[String], s: &Settings) -> Vec<Overlap> {
    let mut out = Vec::new();
    let mut add = |tool, conflict, en: &str, pt: &str| {
        out.push(Overlap {
            tool,
            conflict,
            en: en.to_string(),
            pt: pt.to_string(),
        });
    };
    let hyper_on = s.keyboard.hyper_key != "none" && !s.keyboard.advanced_file;
    if s.windows.enabled && has(procs, &["altsnap.exe"]) {
        add(
            "AltSnap",
            true,
            "AltSnap is running: both move windows with a modifier and drag. Quit AltSnap or turn off Keywright's Windows module.",
            "O AltSnap está rodando: os dois movem janelas com modificador e arrastar. Feche o AltSnap ou desligue o módulo Janelas do Keywright.",
        );
    }
    if s.expansion.enabled && has(procs, &["espanso.exe", "espansod.exe"]) {
        add(
            "Espanso",
            true,
            "Espanso is running: a trigger defined in both would expand twice. Import its snippets (Snippets page) and quit it, or keep the triggers different.",
            "O Espanso está rodando: um gatilho definido nos dois expandiria duas vezes. Importe os snippets dele (página Snippets) e feche-o, ou mantenha gatilhos diferentes.",
        );
    }
    if hyper_on
        && has(
            procs,
            &[
                "powertoys.keyboardmanagerengine.exe",
                "kanata.exe",
                "kmonad.exe",
            ],
        )
    {
        add(
            "Keyboard remapper",
            true,
            "A keyboard remapper (PowerToys Keyboard Manager, Kanata or KMonad) is running. If it also remaps the Hyper key, only one of them gets it.",
            "Um remapeador de teclado (Keyboard Manager do PowerToys, Kanata ou KMonad) está rodando. Se ele também remapear a tecla Hyper, só um dos dois a recebe.",
        );
    }
    let double_ctrl = s
        .shortcuts
        .iter()
        .any(|sc| matches!(sc.keys.trim(), "double+ctrl" | "double+lctrl"));
    if double_ctrl && has(procs, &["powertoys.exe"]) {
        add(
            "PowerToys",
            false,
            "PowerToys is running. Its Find My Mouse is turned on by a double tap of Left Ctrl by default, the same as one of your shortcuts. If both react, change one of them.",
            "O PowerToys está rodando. O Find My Mouse dele liga com Ctrl esquerdo duas vezes por padrão, igual a um dos seus atalhos. Se os dois reagirem, troque um deles.",
        );
    }
    if has(
        procs,
        &[
            "autohotkey.exe",
            "autohotkey64.exe",
            "autohotkeyu64.exe",
            "autohotkeyu32.exe",
            "autohotkey32.exe",
        ],
    ) {
        add(
            "AutoHotkey",
            false,
            "AutoHotkey scripts are running. They work together with Keywright unless a script uses the same keys.",
            "Scripts do AutoHotkey estão rodando. Funcionam junto com o Keywright, a não ser que usem as mesmas teclas.",
        );
    }
    if s.clipboard.enabled && has(procs, &["ditto.exe", "copyq.exe"]) {
        add(
            "Clipboard manager",
            false,
            "Another clipboard history (Ditto or CopyQ) is running. Both will keep a copy of everything; keep the one you prefer.",
            "Outro histórico de área de transferência (Ditto ou CopyQ) está rodando. Os dois guardam cópia de tudo; fique com o que preferir.",
        );
    }
    if s.windows.enabled && has(procs, &["powertoys.fancyzones.exe"]) {
        add(
            "FancyZones",
            false,
            "PowerToys FancyZones is running. It snaps with Shift while dragging the title bar and Keywright with the modifier, so both can stay; just avoid using both zone layouts at once.",
            "O FancyZones do PowerToys está rodando. Ele encaixa com Shift arrastando a barra de título e o Keywright com o modificador, então os dois podem ficar; só evite usar os dois layouts de zonas juntos.",
        );
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn procs(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn finds_conflicts_only_for_enabled_modules() {
        let mut s = Settings::default();
        let p = procs(&["AltSnap.exe", "espanso.exe", "notepad.exe"]);
        let found = overlaps(&p, &s);
        assert_eq!(found.len(), 2);
        assert!(found.iter().all(|o| o.conflict));
        s.windows.enabled = false;
        s.expansion.enabled = false;
        assert!(overlaps(&p, &s).is_empty());
    }

    #[test]
    fn remappers_only_matter_with_a_hyper_key() {
        let mut s = Settings::default();
        let p = procs(&["kanata.exe"]);
        assert_eq!(overlaps(&p, &s).len(), 1);
        s.keyboard.hyper_key = "none".into();
        assert!(overlaps(&p, &s).is_empty());
    }

    #[test]
    fn powertoys_matters_only_with_a_double_ctrl() {
        let mut s = Settings::default();
        let p = procs(&["PowerToys.exe"]);
        assert!(overlaps(&p, &s).is_empty());
        s.shortcuts.push(crate::settings::Shortcut::new(
            "double+ctrl",
            "palette.open",
        ));
        assert_eq!(overlaps(&p, &s)[0].tool, "PowerToys");
    }

    #[test]
    fn nothing_running_means_nothing_to_say() {
        assert!(overlaps(&[], &Settings::default()).is_empty());
    }
}
