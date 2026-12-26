//! The look of the app: what the user can choose, the ready-made styles, and
//! the colours that follow from a choice. Every colour that carries text is
//! checked against its surface, so no combination ends up unreadable.

use serde::{Deserialize, Serialize};

use crate::color::{FROM_WINDOWS, contrast, hue, mix, readable, turn};

/// Three colours that make a background: window, card and text.
pub struct Palette {
    pub id: &'static str,
    pub en: &'static str,
    pub pt: &'static str,
    pub light: [u32; 3],
    pub dark: [u32; 3],
}

const fn palette(
    id: &'static str,
    en: &'static str,
    pt: &'static str,
    light: [u32; 3],
    dark: [u32; 3],
) -> Palette {
    Palette {
        id,
        en,
        pt,
        light,
        dark,
    }
}

pub const PALETTES: &[Palette] = &[
    palette(
        "ocean",
        "Ocean",
        "Oceano",
        [0xDCECF1, 0xF6FCFD, 0x0D2A35],
        [0x05161E, 0x0D232D, 0xDCF0F5],
    ),
    palette(
        "blue",
        "Cool blue",
        "Azulado",
        [0xF3F5F9, 0xFFFFFF, 0x1A2030],
        [0x12151B, 0x1C212A, 0xE8EBF1],
    ),
    palette(
        "ice",
        "Ice",
        "Gelo",
        [0xE8F0F9, 0xFFFFFF, 0x0F2036],
        [0x0A111F, 0x131D30, 0xDFE9F7],
    ),
    palette(
        "slate",
        "Slate",
        "Ardósia",
        [0xD9DFE6, 0xF1F4F8, 0x1C2733],
        [0x1C242E, 0x28323E, 0xE6EDF4],
    ),
    palette(
        "graphite",
        "Graphite",
        "Grafite",
        [0xF1F1F2, 0xFFFFFF, 0x18181B],
        [0x111113, 0x1B1B1E, 0xEDEDF0],
    ),
    palette(
        "black",
        "Black and white",
        "Preto e branco",
        [0xFFFFFF, 0xFFFFFF, 0x000000],
        [0x000000, 0x0C0C0D, 0xFAFAFA],
    ),
    palette(
        "forest",
        "Forest",
        "Floresta",
        [0xE4EDE2, 0xF8FBF6, 0x172619],
        [0x0B130E, 0x14211A, 0xE0EEE4],
    ),
    palette(
        "plum",
        "Plum",
        "Ameixa",
        [0xECE5F3, 0xFCFAFF, 0x241633],
        [0x130E1B, 0x20182C, 0xECE5F6],
    ),
    palette(
        "wine",
        "Wine",
        "Vinho",
        [0xF6E8EA, 0xFFFAFA, 0x33121A],
        [0x190B10, 0x27131B, 0xF7E6EA],
    ),
    palette(
        "leather",
        "Leather",
        "Couro",
        [0xF1E4DB, 0xFDF8F4, 0x2E1C12],
        [0x16100C, 0x241A13, 0xF4E7DD],
    ),
    palette(
        "paper",
        "Paper",
        "Papel",
        [0xF4EFE4, 0xFBF8F0, 0x2A241B],
        [0x1B1813, 0x252119, 0xF1EADC],
    ),
    palette(
        "bone",
        "Bone",
        "Osso",
        [0xDEDAD0, 0xF0EDE4, 0x26241F],
        [0x22211E, 0x2D2C28, 0xECE9E1],
    ),
];

/// Main colours offered as dots; any other can be typed or picked.
pub const ACCENTS: &[u32] = &[
    0x2DD4BF, 0x1FB6D6, 0x0A84FF, 0x2B5FE3, 0x7A5AF0, 0xC05AD6, 0xE8457C, 0xE5231B, 0xF0562B,
    0xF59331, 0xE6B400, 0x84B81F, 0x22A559, 0x64748B,
];

/// Letters that come with the app; any installed one can be chosen too.
pub const FONTS: &[&str] = &["Figtree", "Sora", "Segoe UI"];

pub const MATERIALS: &[&str] = &["glass", "mica", "solid"];
pub const PATTERNS: &[&str] = &["aurora", "horizon", "grid", "none"];
pub const MODULES: &[&str] = &["gradient", "each", "accent"];
pub const ICONS: &[&str] = &["soft", "solid", "line"];
pub const SELECTED: &[&str] = &["lit", "soft", "full"];
pub const CHARTS: &[&str] = &["area", "line", "bars"];
pub const MENUS: &[&str] = &["left", "icons", "right"];
pub const NOTICES: &[&str] = &["top", "bottom"];
pub const MOTIONS: &[&str] = &["fluid", "subtle", "none"];

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookCfg {
    /// One of [`PALETTES`].
    pub background: String,
    /// Main colour: `"#2dd4bf"`, or `"windows"` for Windows' own.
    pub accent: String,
    /// The other end of the gradient: `"none"`, `"near"`, `"opposite"` or a
    /// colour.
    pub second: String,
    /// How much the main colour tints the background, in percent.
    pub tint: u8,
    /// Colour of each part of the app: one of [`MODULES`].
    pub modules: String,
    /// What windows and cards are made of: one of [`MATERIALS`].
    pub material: String,
    /// How much shows through glass and mica, in percent.
    pub see_through: u8,
    /// Drawing behind the content: one of [`PATTERNS`].
    pub pattern: String,
    /// How strong that drawing is, in percent.
    pub strength: u8,
    /// Roundness of the cards, in pixels.
    pub corners: u8,
    /// Font family of the text.
    pub font: String,
    /// Font family of the titles; empty = the same as the text.
    pub title_font: String,
    /// Size of all text, in percent.
    pub text_size: u8,
    /// Size of the page titles, in pixels.
    pub title_size: u8,
    /// One of [`ICONS`].
    pub icons: String,
    /// How the chosen item shows: one of [`SELECTED`].
    pub selected: String,
    /// One of [`CHARTS`].
    pub charts: String,
    /// Where the menu of the settings window is: one of [`MENUS`].
    pub menu: String,
    /// Where the small messages appear: one of [`NOTICES`].
    pub notices: String,
    /// One of [`MOTIONS`]. Windows' own "animation effects" switch wins.
    pub motion: String,
    /// A soft light follows the mouse inside the windows.
    pub pointer_light: bool,
    /// The edges of the screen light up while Hyper is held.
    pub edge_light: bool,
    /// A drawing beside the settings shows what each one does.
    pub side_panel: bool,
}

impl Default for LookCfg {
    /// Aurora: dark glass, teal to blue, and lights.
    fn default() -> Self {
        LookCfg {
            background: "ocean".into(),
            accent: "#2dd4bf".into(),
            second: "#6f9bff".into(),
            tint: 0,
            modules: "gradient".into(),
            material: "glass".into(),
            see_through: 20,
            pattern: "aurora".into(),
            strength: 75,
            corners: 18,
            font: "Figtree".into(),
            title_font: "Sora".into(),
            text_size: 100,
            title_size: 26,
            icons: "soft".into(),
            selected: "lit".into(),
            charts: "area".into(),
            menu: "left".into(),
            notices: "top".into(),
            motion: "fluid".into(),
            pointer_light: true,
            edge_light: true,
            side_panel: true,
        }
    }
}

/// A ready-made style. `mode` is the light or dark setting it is made for.
pub struct Preset {
    pub id: &'static str,
    pub en: &'static str,
    pub pt: &'static str,
    pub mode: &'static str,
    make: fn() -> LookCfg,
}

impl Preset {
    /// The style, with the choices about behaviour (menu, messages, motion
    /// switched off) taken from `now`.
    pub fn look(&self, now: &LookCfg) -> LookCfg {
        let mut l = (self.make)();
        l.menu = now.menu.clone();
        l.notices = now.notices.clone();
        l.text_size = now.text_size;
        l.side_panel = now.side_panel;
        if now.motion == "none" {
            l.motion = "none".into();
        }
        l
    }

    /// The settings are this style.
    pub fn is(&self, look: &LookCfg, mode: &str) -> bool {
        self.mode == mode && self.look(look) == *look
    }
}

/// A plain look; the styles below change what makes them different.
fn plain() -> LookCfg {
    LookCfg {
        background: "blue".into(),
        accent: "#2b5fe3".into(),
        second: "none".into(),
        modules: "each".into(),
        material: "solid".into(),
        pattern: "none".into(),
        strength: 40,
        corners: 12,
        font: "Segoe UI".into(),
        title_font: String::new(),
        icons: "solid".into(),
        selected: "soft".into(),
        motion: "subtle".into(),
        pointer_light: false,
        edge_light: false,
        ..LookCfg::default()
    }
}

pub const PRESETS: &[Preset] = &[
    Preset {
        id: "aurora",
        en: "Aurora",
        pt: "Aurora",
        mode: "dark",
        make: LookCfg::default,
    },
    Preset {
        id: "crystal",
        en: "Crystal",
        pt: "Cristal",
        mode: "light",
        make: || LookCfg {
            background: "ice".into(),
            accent: "#0a7cf0".into(),
            second: "#4a5cf5".into(),
            strength: 45,
            corners: 20,
            icons: "solid".into(),
            selected: "soft".into(),
            edge_light: false,
            ..LookCfg::default()
        },
    },
    Preset {
        id: "neon",
        en: "Neon",
        pt: "Neon",
        mode: "dark",
        make: || LookCfg {
            background: "plum".into(),
            accent: "#e879f9".into(),
            second: "#7c5cff".into(),
            corners: 16,
            ..LookCfg::default()
        },
    },
    Preset {
        id: "copper",
        en: "Copper",
        pt: "Cobre",
        mode: "dark",
        make: || LookCfg {
            background: "leather".into(),
            accent: "#e09a63".into(),
            second: "#f2cfa6".into(),
            modules: "accent".into(),
            pattern: "horizon".into(),
            strength: 40,
            corners: 12,
            selected: "soft".into(),
            edge_light: false,
            ..LookCfg::default()
        },
    },
    Preset {
        id: "control",
        en: "Control room",
        pt: "Central",
        mode: "dark",
        make: || LookCfg {
            background: "forest".into(),
            accent: "#4ade80".into(),
            second: "none".into(),
            tint: 20,
            modules: "accent".into(),
            material: "solid".into(),
            pattern: "grid".into(),
            strength: 35,
            corners: 4,
            title_font: String::new(),
            title_size: 22,
            icons: "line".into(),
            charts: "bars".into(),
            motion: "subtle".into(),
            pointer_light: false,
            edge_light: false,
            ..LookCfg::default()
        },
    },
    Preset {
        id: "obsidian",
        en: "Obsidian",
        pt: "Obsidiana",
        mode: "dark",
        make: || LookCfg {
            background: "black".into(),
            accent: "#ffffff".into(),
            modules: "accent".into(),
            corners: 6,
            font: "Figtree".into(),
            icons: "line".into(),
            charts: "line".into(),
            ..plain()
        },
    },
    Preset {
        id: "paper",
        en: "Paper",
        pt: "Papel",
        mode: "light",
        make: || LookCfg {
            background: "paper".into(),
            accent: "#23408e".into(),
            modules: "accent".into(),
            corners: 8,
            font: "Figtree".into(),
            icons: "line".into(),
            charts: "line".into(),
            ..plain()
        },
    },
    Preset {
        id: "classic",
        en: "Like Windows",
        pt: "Como o Windows",
        mode: "system",
        make: || LookCfg {
            material: "mica".into(),
            see_through: 12,
            ..plain()
        },
    },
];

/// A style the user saved: everything on the Appearance page under a name.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OwnStyle {
    pub name: String,
    /// The look as [`LookCfg::code`] writes it.
    pub code: String,
}

/// Longest name of a style, in characters.
pub const STYLE_NAME: usize = 30;
/// More than anyone tells apart, and the page stays short.
pub const MAX_STYLES: usize = 24;

impl OwnStyle {
    pub fn new(name: &str, look: &LookCfg, mode: &str) -> OwnStyle {
        OwnStyle {
            name: style_name(name),
            code: look.code(mode),
        }
    }

    /// The look and its light or dark mode.
    pub fn look(&self) -> Option<(LookCfg, String)> {
        LookCfg::from_code(&self.code)
    }

    /// The settings are this style.
    pub fn is(&self, look: &LookCfg, mode: &str) -> bool {
        self.look().is_some_and(|(l, m)| m == mode && l == *look)
    }

    pub fn called(&self, name: &str) -> bool {
        self.name.to_lowercase() == name.trim().to_lowercase()
    }
}

/// A name as it is kept: one line, not too long.
pub fn style_name(name: &str) -> String {
    let words: Vec<&str> = name.split_whitespace().collect();
    let short: String = words.join(" ").chars().take(STYLE_NAME).collect();
    short.trim_end().to_string()
}

/// The first free name: "My style", "My style 2"…
pub fn free_name(base: &str, list: &[OwnStyle]) -> String {
    (1..)
        .map(|n| match n {
            1 => base.to_string(),
            n => format!("{base} {n}"),
        })
        .find(|name| !list.iter().any(|s| s.called(name)))
        .unwrap_or_default()
}

/// Drops what is not a style, and the second of two with one name.
pub fn tidy_styles(list: &mut Vec<OwnStyle>) {
    let mut seen = std::collections::HashSet::new();
    for s in list.iter_mut() {
        s.name = style_name(&s.name);
        s.code = s.code.trim().to_string();
    }
    list.retain(|s| !s.name.is_empty() && s.look().is_some() && seen.insert(s.name.to_lowercase()));
    list.truncate(MAX_STYLES);
}

/// A style by its name: the user's own first, then the ready-made ones by
/// id or name.
pub fn style(name: &str, own: &[OwnStyle], now: &LookCfg) -> Option<(LookCfg, String)> {
    if let Some(s) = own.iter().find(|s| s.called(name)) {
        return s.look();
    }
    let name = name.trim().to_lowercase();
    PRESETS
        .iter()
        .find(|p| [p.id, p.en, p.pt].iter().any(|x| x.to_lowercase() == name))
        .map(|p| (p.look(now), p.mode.to_string()))
}

/// This look is one of the styles, unchanged: replacing it loses nothing.
pub fn known(look: &LookCfg, mode: &str, own: &[OwnStyle]) -> bool {
    own.iter().any(|s| s.is(look, mode)) || PRESETS.iter().any(|p| p.is(look, mode))
}

/// `"#2dd4bf"`, `"2dd4bf"` or `"#2db"` as 0xRRGGBB.
pub fn parse_hex(s: &str) -> Option<u32> {
    let s = s.trim().trim_start_matches('#');
    if !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    match s.len() {
        6 => Some(v),
        3 => Some([8, 4, 0].iter().fold(0, |out, shift| {
            let d = (v >> shift) & 0xF;
            (out << 8) | (d << 4) | d
        })),
        _ => None,
    }
}

pub fn to_hex(c: u32) -> String {
    format!("#{:06x}", c & 0xFF_FFFF)
}

fn one_of(v: &mut String, list: &[&str]) {
    if !list.contains(&v.as_str()) {
        *v = list[0].into();
    }
}

impl LookCfg {
    /// Unknown choices go back to the first one, numbers into their range.
    pub fn normalize(&mut self) {
        if !PALETTES.iter().any(|p| p.id == self.background) {
            self.background = PALETTES[0].id.into();
        }
        let d = LookCfg::default();
        self.accent = match parse_hex(&self.accent) {
            Some(c) => to_hex(c),
            None if self.accent == FROM_WINDOWS => FROM_WINDOWS.into(),
            None => d.accent,
        };
        if !matches!(self.second.as_str(), "none" | "near" | "opposite") {
            self.second = parse_hex(&self.second).map_or("near".into(), to_hex);
        }
        one_of(&mut self.modules, MODULES);
        one_of(&mut self.material, MATERIALS);
        one_of(&mut self.pattern, PATTERNS);
        one_of(&mut self.icons, ICONS);
        one_of(&mut self.selected, SELECTED);
        one_of(&mut self.charts, CHARTS);
        one_of(&mut self.menu, MENUS);
        one_of(&mut self.notices, NOTICES);
        one_of(&mut self.motion, MOTIONS);
        self.tint = self.tint.min(100);
        self.see_through = self.see_through.min(60);
        self.strength = self.strength.clamp(10, 100);
        self.corners = self.corners.min(28);
        self.text_size = self.text_size.clamp(90, 125);
        self.title_size = self.title_size.clamp(18, 40);
        self.font = self.font.trim().to_string();
        if self.font.is_empty() {
            self.font = d.font;
        }
        self.title_font = self.title_font.trim().to_string();
    }

    /// The whole look in one line of text, to keep or to give to someone.
    pub fn code(&self, mode: &str) -> String {
        let table = toml::Table::try_from(self).unwrap_or_default();
        let mut out = format!("{CODE};mode={mode}");
        for (k, v) in &table {
            let v = match v {
                toml::Value::String(s) => s.replace([';', '='], " "),
                other => other.to_string(),
            };
            out.push_str(&format!(";{k}={v}"));
        }
        out
    }

    /// Reads [`LookCfg::code`] back: the look and its light or dark mode.
    /// Unknown entries are skipped, so codes survive newer versions.
    pub fn from_code(text: &str) -> Option<(LookCfg, String)> {
        let mut parts = text.trim().split(';');
        if parts.next() != Some(CODE) {
            return None;
        }
        let mut table = toml::Table::try_from(LookCfg::default()).ok()?;
        let mut mode = String::from("system");
        for part in parts {
            let Some((k, v)) = part.split_once('=') else {
                continue;
            };
            if k == "mode" {
                if matches!(v, "light" | "dark") {
                    mode = v.into();
                }
                continue;
            }
            let Some(old) = table.get_mut(k) else {
                continue;
            };
            let new = match old {
                toml::Value::String(_) => Some(toml::Value::String(v.into())),
                toml::Value::Integer(_) => {
                    v.parse::<u8>().ok().map(|n| toml::Value::Integer(n.into()))
                }
                toml::Value::Boolean(_) => v.parse().ok().map(toml::Value::Boolean),
                _ => None,
            };
            if let Some(new) = new {
                *old = new;
            }
        }
        let mut look: LookCfg = table.try_into().ok()?;
        look.normalize();
        Some((look, mode))
    }
}

const CODE: &str = "keywright-look";

/// How many parts of the app have a colour of their own.
pub const PARTS: usize = 10;

/// One colour per part when they are not a gradient (home, keyboard, text,
/// windows, macros, sound, files, network, this PC, settings).
const EACH: [u32; PARTS] = [
    0x2B5FE3, 0x6B4FD0, 0x1F7AD1, 0x0F8A6A, 0xCF2F6B, 0xCC5A12, 0x3F8F2E, 0x0B7FA6, 0x5A6475,
    0x6B7280,
];

/// Every colour of the app for one look and one mode.
#[derive(Debug, Clone, PartialEq)]
pub struct Colours {
    pub dark: bool,
    pub window: u32,
    pub card: u32,
    pub text: u32,
    /// Second-rank text; at least 4.6:1 on a card.
    pub muted: u32,
    /// Outline of a field.
    pub field: u32,
    /// Track of a switch that is off.
    pub off: u32,
    /// Fills, lines and glow.
    pub accent: u32,
    /// The accent as text: at least 4.5:1 on a card.
    pub accent_text: u32,
    /// The other end of the gradient.
    pub second: u32,
    /// Third colour of the aurora.
    pub third: u32,
    /// Text on the gradient, readable at both ends.
    pub on_accent: u32,
    pub good: u32,
    pub warn: u32,
    pub bad: u32,
    /// Fill, icon on the card, and icon on the fill, for each part.
    pub parts: [(u32, u32, u32); PARTS],
}

const INK: u32 = 0x07_1418;

/// White or ink on both of two colours, and how well it reads on the worse.
fn text_on_both(a: u32, b: u32) -> (u32, f32) {
    [0xFF_FFFF, INK]
        .map(|t| (t, contrast(t, a).min(contrast(t, b))))
        .into_iter()
        .max_by(|x, y| x.1.total_cmp(&y.1))
        .unwrap_or((INK, 1.0))
}

/// White or ink, whichever reads better on `c`.
pub fn text_on(c: u32) -> u32 {
    text_on_both(c, c).0
}

pub fn colours(l: &LookCfg, dark: bool, windows: Option<u32>) -> Colours {
    let p = PALETTES
        .iter()
        .find(|p| p.id == l.background)
        .unwrap_or(&PALETTES[0]);
    let [mut window, mut card, mut text] = if dark { p.dark } else { p.light };
    let raw = parse_hex(&l.accent)
        .or(windows.filter(|_| l.accent == FROM_WINDOWS))
        .unwrap_or(ACCENTS[0]);
    let k = f32::from(l.tint) / 100.0;
    window = mix(window, raw, k * if dark { 0.20 } else { 0.22 });
    card = mix(card, raw, k * if dark { 0.13 } else { 0.09 });
    text = readable(readable(text, card, 7.0), window, 7.0);
    // Some middle tones carry neither white nor ink well: a small step away
    // from the card settles it.
    let away = if dark { 0xFF_FFFF } else { 0 };
    let accent = {
        let base = readable(raw, card, 3.0);
        (0..=10)
            .map(|i| mix(base, away, i as f32 * 0.03))
            .find(|a| text_on_both(*a, *a).1 >= 4.5)
            .unwrap_or(base)
    };
    let accent_text = readable(raw, card, 4.6);
    let mut second = match l.second.as_str() {
        "none" => accent,
        // Blues go to teal; the rest goes on around the wheel.
        "near" => turn(
            raw,
            if (185.0..265.0).contains(&hue(raw)) {
                -34.0
            } else {
                38.0
            },
        ),
        "opposite" => turn(raw, 165.0),
        c => parse_hex(c).unwrap_or(accent),
    };
    second = readable(second, card, 2.4);
    // A button is one gradient with one text colour: the far end comes
    // nearer until that text reads on all of it.
    let far = second;
    let mut share: f32 = 1.0;
    while text_on_both(accent, second).1 < 4.5 && share > 0.0 {
        share -= 0.1;
        second = mix(accent, far, share.max(0.0));
    }
    let (on_accent, _) = text_on_both(accent, second);

    let reddish = {
        let h = hue(accent);
        crate::color::saturation(accent) > 0.25 && !(26.0..338.0).contains(&h)
    };
    let bad = match (reddish, dark) {
        (false, true) => 0xFF7B72,
        (false, false) => 0xC4281C,
        // Next to a red accent, trouble needs another colour.
        (true, true) => 0xFFD166,
        (true, false) => text,
    };
    let mut parts = [(0, 0, 0); PARTS];
    for (i, part) in parts.iter_mut().enumerate() {
        let fill = match l.modules.as_str() {
            "each" => EACH[i],
            "accent" => accent,
            // Without a second colour this is the accent everywhere.
            _ => mix(accent, far, i as f32 / (PARTS - 1) as f32),
        };
        *part = (fill, readable(fill, card, 3.6), text_on_both(fill, fill).0);
    }
    Colours {
        dark,
        window,
        card,
        text,
        muted: readable(readable(mix(text, window, 0.42), card, 4.8), window, 4.6),
        field: mix(card, text, 0.34),
        off: mix(card, text, if dark { 0.27 } else { 0.24 }),
        accent,
        accent_text,
        second,
        third: turn(accent, -40.0),
        on_accent,
        good: readable(if dark { 0x5FD08A } else { 0x17804A }, card, 4.5),
        warn: readable(if dark { 0xF0B849 } else { 0x9A6200 }, card, 4.5),
        bad: readable(bad, card, 4.5),
        parts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_colours_are_read_and_written() {
        assert_eq!(parse_hex("#2dd4bf"), Some(0x2DD4BF));
        assert_eq!(parse_hex(" 2DD4BF "), Some(0x2DD4BF));
        assert_eq!(parse_hex("#fa0"), Some(0xFFAA00));
        assert_eq!(parse_hex("#12"), None);
        assert_eq!(parse_hex("teal"), None);
        assert_eq!(parse_hex("+2dd4b"), None);
        assert_eq!(to_hex(0x0A84FF), "#0a84ff");
    }

    #[test]
    fn every_choice_reads_well() {
        let seconds = ["none", "near", "opposite", "#6f9bff", "#ffffff", "#000000"];
        let extra = [0xFFFFFF, 0x000000, 0xFFE600, 0x001A66, 0x808080];
        for p in PALETTES {
            for accent in ACCENTS.iter().chain(&extra) {
                for second in seconds {
                    for (dark, tint) in [(true, 0), (true, 100), (false, 0), (false, 100)] {
                        let l = LookCfg {
                            background: p.id.into(),
                            accent: to_hex(*accent),
                            second: second.into(),
                            tint,
                            ..LookCfg::default()
                        };
                        let c = colours(&l, dark, None);
                        let what = format!("{} {} {second} {dark} {tint}", p.id, l.accent);
                        assert!(contrast(c.text, c.card) >= 7.0, "text {what}");
                        assert!(contrast(c.text, c.window) >= 7.0, "text {what}");
                        assert!(contrast(c.muted, c.card) >= 4.5, "muted {what}");
                        assert!(contrast(c.muted, c.window) >= 4.5, "muted {what}");
                        assert!(contrast(c.accent_text, c.card) >= 4.5, "accent {what}");
                        assert!(contrast(c.accent, c.card) >= 3.0, "fill {what}");
                        assert!(contrast(c.on_accent, c.accent) >= 4.5, "button {what}");
                        assert!(contrast(c.on_accent, c.second) >= 4.5, "button {what}");
                        for (name, v) in [("good", c.good), ("warn", c.warn), ("bad", c.bad)] {
                            assert!(contrast(v, c.card) >= 4.5, "{name} {what}");
                        }
                        for (_, icon, _) in c.parts {
                            assert!(contrast(icon, c.card) >= 3.0, "icon {what}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_red_accent_leaves_trouble_a_colour_of_its_own() {
        let red = LookCfg {
            accent: "#e5231b".into(),
            ..LookCfg::default()
        };
        assert_eq!(colours(&red, true, None).bad, 0xFFD166);
        assert_eq!(colours(&LookCfg::default(), true, None).bad, 0xFF7B72);
        // White has no hue: not a red.
        let white = LookCfg {
            accent: "#ffffff".into(),
            ..LookCfg::default()
        };
        assert_eq!(colours(&white, true, None).bad, 0xFF7B72);
    }

    #[test]
    fn windows_own_colour_is_used_when_known() {
        let l = LookCfg {
            accent: FROM_WINDOWS.into(),
            ..LookCfg::default()
        };
        assert_eq!(colours(&l, true, Some(0x7ABF5A)).accent, 0x7ABF5A);
        assert_eq!(colours(&l, true, None).accent, ACCENTS[0]);
    }

    #[test]
    fn styles_are_valid_and_recognised() {
        let now = LookCfg {
            menu: "right".into(),
            text_size: 110,
            side_panel: false,
            ..LookCfg::default()
        };
        for p in PRESETS {
            let mut l = p.look(&now);
            assert_eq!(l.menu, "right");
            assert_eq!(l.text_size, 110);
            assert!(!l.side_panel);
            let before = l.clone();
            l.normalize();
            assert_eq!(l, before, "{}", p.id);
            assert!(p.is(&l, p.mode), "{}", p.id);
            let same = PRESETS.iter().filter(|x| x.is(&l, p.mode)).count();
            assert_eq!(same, 1, "{}", p.id);
        }
    }

    #[test]
    fn an_own_style_keeps_everything() {
        let look = LookCfg {
            menu: "right".into(),
            text_size: 115,
            side_panel: false,
            title_font: String::new(),
            corners: 3,
            ..LookCfg::default()
        };
        let s = OwnStyle::new("  Late   night ", &look, "light");
        assert_eq!(s.name, "Late night");
        assert_eq!(s.look(), Some((look.clone(), "light".into())));
        assert!(s.is(&look, "light") && !s.is(&look, "dark"));
        assert!(s.called("LATE NIGHT"));
        let own = [s];
        let now = LookCfg::default();
        assert_eq!(style("late night", &own, &now).unwrap().0, look);
        assert_eq!(style("Cristal", &own, &now).unwrap().1, "light");
        assert!(style("nothing", &own, &now).is_none());
        // What can be found again, and what would be lost.
        assert!(known(&look, "light", &own) && !known(&look, "light", &[]));
        assert!(known(&now, "dark", &[]));
        assert!(!known(&LookCfg { corners: 4, ..now }, "dark", &own));
    }

    #[test]
    fn own_styles_are_tidied() {
        let code = LookCfg::default().code("dark");
        let s = |name: &str, code: &str| OwnStyle {
            name: name.into(),
            code: code.into(),
        };
        let mut list = vec![
            s("One", &code),
            s("one ", &code),
            s("", &code),
            s("Two", "hello"),
            s(&"x".repeat(80), &code),
        ];
        tidy_styles(&mut list);
        let names: Vec<usize> = list.iter().map(|s| s.name.len()).collect();
        assert_eq!(names, [3, STYLE_NAME]);
        assert_eq!(free_name("One", &list), "One 2");
        assert_eq!(free_name("New", &list), "New");
        list = (0..90).map(|n| s(&n.to_string(), &code)).collect();
        tidy_styles(&mut list);
        assert_eq!(list.len(), MAX_STYLES);
    }

    #[test]
    fn a_look_travels_as_one_line() {
        for p in PRESETS {
            let look = p.look(&LookCfg::default());
            let code = look.code(p.mode);
            assert!(!code.contains('\n'));
            assert_eq!(
                LookCfg::from_code(&format!(" {code}\r\n")),
                Some((look, p.mode.to_string()))
            );
        }
        let (l, mode) =
            LookCfg::from_code("keywright-look;corners=900;accent=red;future=1;material=lava;x")
                .unwrap();
        assert_eq!(mode, "system");
        assert_eq!(l, LookCfg::default());
        assert_eq!(LookCfg::from_code("hello"), None);
    }
}
