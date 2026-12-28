//! Files written by earlier releases still open, with everything the user
//! had set. `old/<version>` was written by the code of that release, always
//! with the same choices; the vaults use a key of 32 sevens.

use std::path::{Path, PathBuf};

use keywright_core::clip::{Content, History};
use keywright_core::macros::{Action, Button, Library};
use keywright_core::settings::Settings;
use keywright_core::snippets::SnippetFile;
use keywright_core::vault::Vault;
use toml::Value;

fn versions() -> Vec<(String, PathBuf)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/old");
    let mut list: Vec<_> = std::fs::read_dir(root)
        .unwrap()
        .map(|e| e.unwrap())
        .map(|e| (e.file_name().to_string_lossy().into_owned(), e.path()))
        .collect();
    list.sort();
    assert!(list.len() >= 5);
    list
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

/// Everything `old` says that `new` says differently.
fn changed(path: &str, old: &Value, new: Option<&Value>, out: &mut Vec<String>) {
    match (old, new) {
        (Value::Table(a), Some(Value::Table(b))) => {
            for (k, v) in a {
                changed(&format!("{path}.{k}"), v, b.get(k), out);
            }
        }
        (_, Some(b)) if b == old => {}
        _ => out.push(path.to_string()),
    }
}

#[test]
fn settings_keep_what_the_user_chose() {
    for (version, dir) in versions() {
        let text = read(&dir, "settings.toml");
        let now = Settings::from_toml(&text).unwrap_or_else(|e| panic!("{version}: {e}"));

        assert_eq!(now.general.theme, "light", "{version}");
        assert_eq!(now.keyboard.hyper_key, "f13", "{version}");
        assert_eq!(now.keyboard.remaps[0].app, "code.exe", "{version}");
        assert_eq!(now.launchers[0].name, "Notas", "{version}");
        assert_eq!(now.clipboard.max_items, 77, "{version}");
        assert!(!now.shelf.enabled, "{version}");
        assert!(now.home.blocks.is_empty(), "{version}: Home as it was");

        let old: Value = Value::Table(text.parse().unwrap());
        let new: Value = Value::Table(now.to_toml().parse().unwrap());
        let mut out = Vec::new();
        changed("", &old, Some(&new), &mut out);
        // The accent moved to [look] in 0.6; shortcuts are looked at below.
        out.retain(|p| p != ".general.accent" && p != ".shortcuts");
        assert!(out.is_empty(), "{version}: {out:?}");

        // Newer versions add their own shortcuts after the user's, and never
        // bring back one that was removed.
        let list = |v: &Value| v.get("shortcuts").unwrap().as_array().unwrap().clone();
        assert!(list(&new).starts_with(&list(&old)), "{version}");
        assert!(!now.shortcuts.iter().any(|s| s.action == "audio.mixer"));
        assert!(now.shortcuts.iter().any(|s| s.app == "code.exe"));

        // What is written now reads back the same.
        assert_eq!(Settings::from_toml(&now.to_toml()), Ok(now), "{version}");
    }
}

#[test]
fn snippets_come_along() {
    for (version, dir) in versions() {
        let file = SnippetFile::from_toml(&read(&dir, "snippets.toml")).unwrap();
        let s = &file.snippets[0];
        assert_eq!(s.trigger, ":olá", "{version}");
        assert_eq!(s.replace, "Olá, {{cursor}}!\nTudo bem? \"ok\" \\o/");
        assert!(s.word && s.case, "{version}");
        assert_eq!(s.apps, ["outlook.exe"], "{version}");
        assert_eq!(file.snippets.len(), 2, "{version}");
    }
}

#[test]
fn the_history_and_the_macros_open() {
    let vault = Vault::new(&[7; 32]);
    for (version, dir) in versions() {
        let bytes = vault.load(&dir.join("clipboard.vault")).unwrap().unwrap();
        let h: History = serde_json::from_slice(&bytes).unwrap();
        assert_eq!(h.items.len(), 4, "{version}");
        assert!(h.items[3].pinned, "{version}");
        assert_eq!(h.items[3].content.text(), Some("primeiro ção 😀"));
        assert!(matches!(
            &h.items[0].content,
            Content::Image { width: 640, .. }
        ));

        let bytes = vault.load(&dir.join("macros.vault")).unwrap().unwrap();
        let l: Library = serde_json::from_slice(&bytes).unwrap();
        let m = l.get("entrar").unwrap();
        assert_eq!((m.steps.len(), m.repeat), (7, 2), "{version}");
        assert!(matches!(
            &m.steps[2].action,
            Action::Button { button: Button::X1, x: -5, rel: Some((_, _, app)), .. } if app == "brave.exe"
        ));
    }
}
