//! `settings.toml`: every option the settings window shows (D-009).
//! Missing keys take their defaults, so old files keep working. The settings
//! window is the main editor; the file stays readable and hand-editable and
//! hot-reloads the other way too.

use serde::{Deserialize, Serialize};

pub const FILE: &str = "settings.toml";
pub const SCHEMA_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub schema_version: u32,
    pub general: General,
    pub keyboard: KeyboardCfg,
    /// Every shortcut, for built-in actions, launchers, macros and text
    /// tools. Hyper shortcuts go through the keyboard engine; the others are
    /// registered with Windows (so a clash with another app is reported).
    pub shortcuts: Vec<Shortcut>,
    pub launchers: Vec<Launcher>,
    pub windows: WindowsCfg,
    pub clipboard: ClipboardCfg,
    pub expansion: ExpansionCfg,
    pub macros: MacrosCfg,
    pub audio: AudioCfg,
    pub everything: EverythingCfg,
    pub shelf: ShelfCfg,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            schema_version: SCHEMA_VERSION,
            general: General::default(),
            keyboard: KeyboardCfg::default(),
            shortcuts: default_shortcuts(),
            launchers: Vec::new(),
            windows: WindowsCfg::default(),
            clipboard: ClipboardCfg::default(),
            expansion: ExpansionCfg::default(),
            macros: MacrosCfg::default(),
            audio: AudioCfg::default(),
            everything: EverythingCfg::default(),
            shelf: ShelfCfg::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// "auto", "en" or "pt".
    pub language: String,
    /// "system", "light" or "dark".
    pub theme: String,
    /// Show a notification when a config file reloads.
    pub notify_reload: bool,
    /// The welcome checklist was dismissed.
    pub welcome_done: bool,
    /// Small on-screen messages (volume, mute, pause...).
    pub osd: bool,
    /// Name of the profile these settings were loaded from or saved as
    /// ("" = none). See [`crate::profiles`].
    pub profile: String,
    /// Look for a new version once a day (D-034, on by default since 0.3).
    pub check_updates: bool,
    /// The "Keywright checks for updates" notice was shown once.
    pub update_notice_shown: bool,
}

impl Default for General {
    fn default() -> Self {
        General {
            language: "auto".into(),
            theme: "system".into(),
            notify_reload: true,
            welcome_done: false,
            osd: true,
            profile: String::new(),
            check_updates: true,
            update_notice_shown: false,
        }
    }
}

/// Keys that can act as Hyper, with what tapping them alone does by default.
pub const HYPER_KEYS: &[&str] = &[
    "caps",
    "tab",
    "rctrl",
    "ralt",
    "rshift",
    "menu",
    "scrolllock",
    "f13",
    "f14",
    "f15",
    "f16",
    "f17",
    "f18",
    "f19",
    "f20",
    "none",
];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct KeyboardCfg {
    /// Key held for Hyper (one of [`HYPER_KEYS`]).
    pub hyper_key: String,
    /// Tapping the Hyper key alone: "esc", "key" (its normal function) or
    /// "none".
    pub hyper_tap: String,
    /// With CapsLock as Hyper: Shift+tap toggles the real Caps Lock.
    pub shift_tap_caps: bool,
    /// Time (ms) that separates a tap from a hold.
    pub tapping_term_ms: u32,
    /// Hyper + letters as arrows: "hjkl" (vim), "ijkl" or "off".
    pub navigation: String,
    /// Holding Hyper alone shows a sheet with every Hyper shortcut.
    pub cheat_sheet: bool,
    /// Use `keys.toml` (advanced) instead of the settings above.
    pub advanced_file: bool,
    /// Key remaps, global or for one app.
    pub remaps: Vec<Remap>,
}

impl Default for KeyboardCfg {
    fn default() -> Self {
        KeyboardCfg {
            hyper_key: "caps".into(),
            hyper_tap: "esc".into(),
            shift_tap_caps: true,
            tapping_term_ms: 200,
            navigation: "hjkl".into(),
            cheat_sheet: true,
            advanced_file: false,
            remaps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Remap {
    /// Physical key name (`"f1"`, `"menu"`...).
    pub from: String,
    /// A key (`"esc"`), a shortcut (`"ctrl+c"`) or `"block"`.
    pub to: String,
    /// Only in this app (exe name); empty = everywhere.
    pub app: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Shortcut {
    /// Action id (`"clipboard.open"`, `"launch:notes"`, `"macro.play:Name"`).
    pub action: String,
    /// `"hyper+v"`, `"hyper+shift+left"`, `"ctrl+alt+k"`...
    pub keys: String,
    /// Only while this app has focus (lower-case exe name); empty =
    /// everywhere. Hyper shortcuts only: other combinations go to Windows'
    /// `RegisterHotKey`, which can't tell apps apart.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub app: String,
}

impl Shortcut {
    pub fn new(keys: &str, action: &str) -> Shortcut {
        Shortcut {
            action: action.into(),
            keys: keys.into(),
            app: String::new(),
        }
    }
}

/// Shortcuts of a fresh install. None of them collides with Windows or the
/// usual app shortcuts: they all start with Hyper.
pub fn default_shortcuts() -> Vec<Shortcut> {
    [
        ("hyper+space", "palette.open"),
        ("hyper+v", "clipboard.open"),
        ("hyper+shift+v", "clipboard.paste_plain"),
        ("hyper+e", "everything.search"),
        ("hyper+m", "audio.mixer"),
        ("hyper+x", "audio.mic_mute"),
        ("hyper+equal", "audio.volume_up"),
        ("hyper+minus", "audio.volume_down"),
        ("hyper+0", "audio.mute"),
        ("hyper+shift+equal", "audio.app_up"),
        ("hyper+shift+minus", "audio.app_down"),
        ("hyper+shift+0", "audio.app_mute"),
        ("hyper+s", "shelf.toggle"),
        ("hyper+r", "macro.record_toggle"),
        ("hyper+p", "macro.play_last"),
        ("hyper+t", "window.toggle_topmost"),
        ("hyper+g", "window.ghost"),
        ("hyper+enter", "window.maximize_in_zone"),
        ("hyper+c", "window.center"),
        ("hyper+n", "window.minimize"),
        ("hyper+left", "window.zone_left"),
        ("hyper+right", "window.zone_right"),
        ("hyper+up", "window.zone_up"),
        ("hyper+down", "window.zone_down"),
        ("hyper+shift+left", "window.monitor_prev"),
        ("hyper+shift+right", "window.monitor_next"),
        ("hyper+shift+u", "text.upper"),
        ("hyper+shift+l", "text.lower"),
        ("hyper+shift+t", "text.title"),
        ("hyper+a", "awake.toggle"),
        ("hyper+w", "network.open"),
        ("hyper+comma", "settings.open"),
        ("hyper+slash", "help.cheatsheet"),
        ("hyper+esc", "core.toggle_pause"),
    ]
    .into_iter()
    .map(|(k, a)| Shortcut::new(k, a))
    .collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Launcher {
    /// Stable id used by shortcuts (`launch:<id>`).
    pub id: String,
    pub name: String,
    /// Program, file, folder, URL or `shell:AppsFolder\...` entry.
    pub target: String,
    pub args: String,
    /// Working folder (empty = the program's folder).
    pub start_in: String,
    /// "launch" (always start), "focus" (switch to it if running) or
    /// "toggle" (switch to it, or minimize it when it is already in front).
    pub mode: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WindowsCfg {
    pub enabled: bool,
    /// Modifier for mouse gestures: "lalt" (default), "win" or "lalt+win".
    pub modifier: String,
    /// A click with the modifier but no drag reaches the app (Alt+click).
    pub click_through: bool,
    /// Drag to a screen edge to snap (halves, quarters, top = maximize).
    pub edge_snap: bool,
    /// Distance from the edge, in pixels at 100% scale, that starts a snap.
    pub snap_distance: u32,
    /// Windows stick to screen edges while dragged or resized.
    pub magnet: bool,
    /// ...and to the edges of other windows.
    pub magnet_windows: bool,
    /// Pull distance of the magnet, in pixels.
    pub magnet_distance: u32,
    /// Zone layout used with Shift while dragging and by Hyper+arrows: one of
    /// [`crate::zones::LAYOUTS`] or "grid:CxR".
    pub zones: String,
    /// Gap between zones, in pixels at 100% scale.
    pub zone_gap: u32,
    /// Modifier + middle click: "topmost", "maximize", "minimize", "lower",
    /// "close", "center" or "none".
    pub middle_action: String,
    /// Modifier + wheel: "opacity", "volume" or "none".
    pub wheel_action: String,
    /// Opacity change per wheel notch, in percent.
    pub transparency_step: u8,
    /// Modifier + double click maximizes or restores.
    pub double_click_maximize: bool,
    /// Ignore gestures while a full-screen app (a game, a video) is in front.
    pub skip_fullscreen: bool,
    /// Colour the border of always-on-top windows (Windows 11).
    pub topmost_border: bool,
    /// Executable names (e.g. "photoshop.exe") never moved by gestures.
    pub exclude: Vec<String>,
    /// Opacity of a ghost window, in percent (20–90).
    pub ghost_opacity: u8,
}

impl Default for WindowsCfg {
    fn default() -> Self {
        WindowsCfg {
            enabled: true,
            modifier: "lalt".into(),
            click_through: true,
            edge_snap: true,
            snap_distance: 24,
            magnet: true,
            magnet_windows: true,
            magnet_distance: 18,
            zones: "halves".into(),
            zone_gap: 0,
            middle_action: "topmost".into(),
            wheel_action: "opacity".into(),
            transparency_step: 8,
            double_click_maximize: true,
            skip_fullscreen: true,
            topmost_border: true,
            exclude: Vec::new(),
            ghost_opacity: 45,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardCfg {
    pub enabled: bool,
    pub max_items: u32,
    /// Forget unpinned items older than this many days (0 = never).
    pub max_days: u32,
    pub images: bool,
    pub files: bool,
    /// Keep the formatting (HTML / RTF) of copied text.
    pub rich_text: bool,
    /// Largest image kept, in megabytes.
    pub max_image_mb: u32,
    /// Paste into the previous window after choosing an item.
    pub paste_on_pick: bool,
    /// Skip text that looks like a card number, IBAN, API key or token.
    pub skip_sensitive: bool,
    /// Where the history opens: "center", "mouse" or "caret".
    pub position: String,
    /// Executables whose copies are never recorded (password managers are
    /// always ignored, see `ALWAYS_IGNORED`).
    pub ignore_apps: Vec<String>,
}

/// Password managers and credential UIs: never recorded (D-017).
pub const ALWAYS_IGNORED: &[&str] = &[
    "keepass.exe",
    "keepassxc.exe",
    "bitwarden.exe",
    "1password.exe",
    "credentialuibroker.exe",
    "lastpass.exe",
    "dashlane.exe",
    "enpass.exe",
    "proton pass.exe",
    "nordpass.exe",
    "roboform.exe",
];

impl Default for ClipboardCfg {
    fn default() -> Self {
        ClipboardCfg {
            enabled: true,
            max_items: 300,
            max_days: 30,
            images: true,
            files: true,
            rich_text: true,
            max_image_mb: 16,
            paste_on_pick: true,
            skip_sensitive: true,
            position: "center".into(),
            ignore_apps: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ExpansionCfg {
    pub enabled: bool,
    /// Executables where snippets never expand.
    pub ignore_apps: Vec<String>,
    /// Backspace right after an expansion restores the typed trigger.
    pub undo_with_backspace: bool,
    /// Date format for {{date}}: "dd/mm/yyyy", "yyyy-mm-dd", "mm/dd/yyyy"
    /// or "dd.mm.yyyy".
    pub date_format: String,
}

impl Default for ExpansionCfg {
    fn default() -> Self {
        ExpansionCfg {
            enabled: true,
            ignore_apps: Vec::new(),
            undo_with_backspace: true,
            date_format: "dd/mm/yyyy".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacrosCfg {
    pub enabled: bool,
    /// A recording stops by itself after this many seconds.
    pub max_seconds: u32,
    /// Record mouse movement between clicks (simplified).
    pub record_moves: bool,
    /// Default playback speed for new macros (1.0 = as recorded).
    pub speed: f32,
}

impl Default for MacrosCfg {
    fn default() -> Self {
        MacrosCfg {
            enabled: true,
            max_seconds: 600,
            record_moves: true,
            speed: 1.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AudioCfg {
    pub enabled: bool,
    /// Volume change per shortcut press or wheel notch, in percent.
    pub step: u8,
    /// Where the mixer opens: "tray" (bottom right) or "center".
    pub mixer_position: String,
    /// While a program uses the microphone (a call), lower the others.
    pub duck_calls: bool,
    /// How loud the others stay during a call, in percent of their volume.
    pub duck_level: u8,
}

impl Default for AudioCfg {
    fn default() -> Self {
        AudioCfg {
            enabled: true,
            step: 2,
            mixer_position: "tray".into(),
            duck_calls: true,
            duck_level: 30,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EverythingCfg {
    pub enabled: bool,
    pub max_results: u32,
    /// Match the whole path, not just the name.
    pub match_path: bool,
}

impl Default for EverythingCfg {
    fn default() -> Self {
        EverythingCfg {
            enabled: true,
            max_results: 60,
            match_path: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ShelfCfg {
    pub enabled: bool,
    pub always_on_top: bool,
}

impl Default for ShelfCfg {
    fn default() -> Self {
        ShelfCfg {
            enabled: true,
            always_on_top: true,
        }
    }
}

impl Settings {
    pub fn from_toml(text: &str) -> Result<Settings, String> {
        let s: Settings = toml::from_str(text).map_err(|e| e.to_string())?;
        if s.schema_version > SCHEMA_VERSION {
            return Err(format!(
                "settings.toml is schema {} but this Keywright knows up to {SCHEMA_VERSION}",
                s.schema_version
            ));
        }
        Ok(s.normalized())
    }

    pub fn to_toml(&self) -> String {
        let body = toml::to_string_pretty(self).unwrap_or_default();
        format!(
            "# Keywright settings. Edited by the settings window; hand edits are welcome too.\n\
             # Missing keys use their defaults. Snippets live in snippets.toml.\n\n{body}"
        )
    }

    /// Clamps values to sane ranges and lower-cases exe names.
    pub fn normalized(mut self) -> Settings {
        self.schema_version = SCHEMA_VERSION;
        let k = &mut self.keyboard;
        if !HYPER_KEYS.contains(&k.hyper_key.as_str()) {
            k.hyper_key = "caps".into();
        }
        if !matches!(k.hyper_tap.as_str(), "esc" | "key" | "none") {
            k.hyper_tap = "esc".into();
        }
        if !matches!(k.navigation.as_str(), "hjkl" | "ijkl" | "off") {
            k.navigation = "hjkl".into();
        }
        k.tapping_term_ms = k.tapping_term_ms.clamp(100, 600);
        for r in &mut k.remaps {
            r.from = r.from.trim().to_lowercase();
            r.to = r.to.trim().to_lowercase();
            r.app = r.app.trim().to_lowercase();
        }
        k.remaps.retain(|r| !r.from.is_empty() && !r.to.is_empty());
        for s in &mut self.shortcuts {
            s.keys = s.keys.trim().to_lowercase();
            s.action = s.action.trim().to_string();
        }
        self.shortcuts
            .retain(|s| !s.keys.is_empty() && !s.action.is_empty());
        for (i, l) in self.launchers.iter_mut().enumerate() {
            l.name = l.name.trim().to_string();
            l.target = l.target.trim().to_string();
            if l.id.trim().is_empty() {
                l.id = format!("app{}", i + 1);
            }
            if !matches!(l.mode.as_str(), "launch" | "focus" | "toggle") {
                l.mode = "focus".into();
            }
        }
        let w = &mut self.windows;
        w.snap_distance = w.snap_distance.clamp(4, 200);
        w.magnet_distance = w.magnet_distance.clamp(2, 80);
        w.zone_gap = w.zone_gap.min(64);
        w.transparency_step = w.transparency_step.clamp(1, 50);
        if !matches!(
            w.middle_action.as_str(),
            "topmost" | "maximize" | "minimize" | "lower" | "close" | "center" | "none"
        ) {
            w.middle_action = "topmost".into();
        }
        if !matches!(w.wheel_action.as_str(), "opacity" | "volume" | "none") {
            w.wheel_action = "opacity".into();
        }
        lower(&mut w.exclude);
        let c = &mut self.clipboard;
        c.max_items = c.max_items.clamp(10, 5000);
        c.max_days = c.max_days.min(3650);
        c.max_image_mb = c.max_image_mb.clamp(1, 64);
        if !matches!(c.position.as_str(), "center" | "mouse" | "caret") {
            c.position = "center".into();
        }
        lower(&mut c.ignore_apps);
        lower(&mut self.expansion.ignore_apps);
        let m = &mut self.macros;
        m.max_seconds = m.max_seconds.clamp(5, 3600);
        m.speed = if m.speed.is_finite() {
            m.speed.clamp(0.1, 10.0)
        } else {
            1.0
        };
        self.audio.step = self.audio.step.clamp(1, 25);
        if !matches!(self.audio.mixer_position.as_str(), "tray" | "center") {
            self.audio.mixer_position = "tray".into();
        }
        self.everything.max_results = self.everything.max_results.clamp(5, 500);
        self
    }

    /// The keys bound to an action (first match), for menus and hints.
    pub fn keys_for(&self, action: &str) -> Option<&str> {
        self.shortcuts
            .iter()
            .find(|s| s.action == action)
            .map(|s| s.keys.as_str())
    }
}

fn lower(v: &mut Vec<String>) {
    for s in v.iter_mut() {
        *s = s.trim().to_lowercase();
    }
    v.retain(|s| !s.is_empty());
    v.sort();
    v.dedup();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_round_trip() {
        let s = Settings::default();
        assert_eq!(Settings::from_toml(&s.to_toml()).unwrap(), s);
    }

    #[test]
    fn partial_files_take_defaults_and_get_clamped() {
        let s = Settings::from_toml(
            "[windows]\nsnap_distance = 9999\nexclude = [' Photoshop.EXE ', '']\n[clipboard]\nmax_items = 1\n",
        )
        .unwrap();
        assert_eq!(s.windows.snap_distance, 200);
        assert_eq!(s.windows.exclude, vec!["photoshop.exe"]);
        assert_eq!(s.clipboard.max_items, 10);
        assert!(s.clipboard.enabled);
        assert_eq!(s.general, General::default());
        assert_eq!(s.shortcuts, default_shortcuts());
    }

    #[test]
    fn future_schema_is_refused_with_a_clear_message() {
        let e = Settings::from_toml("schema_version = 99").unwrap_err();
        assert!(e.contains("schema 99"));
    }

    #[test]
    fn typos_in_values_are_reported() {
        assert!(Settings::from_toml("[windows]\nenabled = 'yes'").is_err());
    }

    #[test]
    fn unknown_choices_fall_back_to_defaults() {
        let s = Settings::from_toml(
            "[keyboard]\nhyper_key = 'q'\nnavigation = 'wasd'\n[windows]\nmiddle_action = 'explode'",
        )
        .unwrap();
        assert_eq!(s.keyboard.hyper_key, "caps");
        assert_eq!(s.keyboard.navigation, "hjkl");
        assert_eq!(s.windows.middle_action, "topmost");
    }

    #[test]
    fn launchers_get_ids_and_a_mode() {
        let s =
            Settings::from_toml("[[launchers]]\nname = 'Notes'\ntarget = 'notepad.exe'").unwrap();
        assert_eq!(s.launchers[0].id, "app1");
        assert_eq!(s.launchers[0].mode, "focus");
    }

    #[test]
    fn every_default_shortcut_is_unique() {
        let mut seen = std::collections::HashSet::new();
        for s in default_shortcuts() {
            assert!(seen.insert(s.keys.clone()), "{} twice", s.keys);
        }
    }
}
