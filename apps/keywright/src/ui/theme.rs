//! Keywright's look on top of the gpui-component theme (DESIGN.md). The
//! choices live in the settings ([`LookCfg`]) and the colours are worked out
//! in `keywright_core::look`; here they reach the widgets.

use std::borrow::Cow;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::{ActiveTheme as _, Theme, ThemeMode, ThemeToken};
use gpui_kit::*;
use keywright_core::color::mix;
use keywright_core::look::{self, Colours, LookCfg};
use keywright_core::settings::Settings;

use crate::win::system;

/// Accent for Win32 drawing (window borders, snap overlay), as 0xRRGGBB.
static ACCENT: AtomicU32 = AtomicU32::new(0x2DD4BF);

pub fn accent_rgb() -> u32 {
    ACCENT.load(Ordering::Relaxed)
}

pub fn hex(c: u32) -> Hsla {
    rgb(c).into()
}

/// The look in use: the settings, after what Windows asks for.
pub struct Look {
    pub cfg: LookCfg,
    pub c: Colours,
    /// Windows show what is behind them.
    pub clear: bool,
}

impl Global for Look {}

pub fn look(cx: &App) -> &Look {
    cx.global::<Look>()
}

impl Look {
    /// Glows and lit keys.
    pub fn lit(&self) -> bool {
        self.cfg.selected == "lit"
    }

    /// From the accent to the second colour.
    pub fn gradient(&self) -> Background {
        gradient(self.c.accent, self.c.second)
    }

    /// Radius of cards and panels.
    pub fn radius(&self) -> Pixels {
        px(f32::from(self.cfg.corners))
    }

    /// Radius of buttons, fields and rows.
    pub fn small_radius(&self) -> Pixels {
        px((f32::from(self.cfg.corners) * 0.62).min(12.))
    }

    fn see_through(&self) -> f32 {
        if self.clear {
            // Whatever is dark behind a light window turns it grey.
            f32::from(self.cfg.see_through) / 100. * if self.c.dark { 1. } else { 0.4 }
        } else {
            0.
        }
    }

    /// Background of a whole window.
    pub fn window(&self) -> Hsla {
        hex(self.c.window).opacity(1. - self.see_through())
    }

    /// Background of a popup, which has less room for a card of its own.
    pub fn popup(&self) -> Hsla {
        hex(mix(self.c.window, self.c.card, 0.75)).opacity(1. - self.see_through() * 0.8)
    }

    /// Background of a card on a window.
    pub fn card(&self) -> Hsla {
        let through = self.clear || self.cfg.pattern != "none";
        hex(self.c.card).opacity(match (through, self.c.dark) {
            (false, _) => 1.,
            (true, true) => 0.55,
            (true, false) => 0.62,
        })
    }

    /// The thin line around a card.
    pub fn edge(&self) -> Hsla {
        if self.c.dark {
            white().opacity(0.09)
        } else {
            hex(self.c.text).opacity(0.10)
        }
    }

    /// Light on the top edge of a card.
    pub fn shine(&self) -> BoxShadow {
        let a = if self.c.dark { 0.16 } else { 0.9 };
        BoxShadow::new(px(0.), px(1.), white().opacity(a)).inset()
    }

    pub fn accent(&self) -> Hsla {
        hex(self.c.accent)
    }

    pub fn accent_text(&self) -> Hsla {
        hex(self.c.accent_text)
    }

    pub fn soft_accent(&self) -> Hsla {
        self.accent().opacity(if self.c.dark { 0.20 } else { 0.13 })
    }

    pub fn quiet(&self) -> Hsla {
        hex(self.c.text).opacity(if self.c.dark { 0.10 } else { 0.07 })
    }

    /// Font of the titles.
    pub fn title_font(&self) -> SharedString {
        let f = &self.cfg.title_font;
        family(if f.is_empty() { &self.cfg.font } else { f })
    }
}

pub fn gradient(from: u32, to: u32) -> Background {
    if from == to {
        return hex(from).into();
    }
    linear_gradient(
        120.,
        linear_color_stop(hex(from), 0.),
        linear_color_stop(hex(to), 1.),
    )
}

/// Segoe UI is what GPUI calls the system font here; naming it that way
/// also works where it is not installed.
fn family(name: &str) -> SharedString {
    if name == "Segoe UI" {
        ".SystemUIFont".into()
    } else {
        name.to_string().into()
    }
}

/// Makes the letters that come with the app available. Once, at start.
pub fn load_fonts(cx: &App) {
    let fonts: [&'static [u8]; 6] = [
        include_bytes!("../../assets/fonts/Figtree-Regular.ttf"),
        include_bytes!("../../assets/fonts/Figtree-Medium.ttf"),
        include_bytes!("../../assets/fonts/Figtree-SemiBold.ttf"),
        include_bytes!("../../assets/fonts/Figtree-Bold.ttf"),
        include_bytes!("../../assets/fonts/Sora-Regular.ttf"),
        include_bytes!("../../assets/fonts/Sora-SemiBold.ttf"),
    ];
    // Without them the text shows in the system font.
    let _ = cx
        .text_system()
        .add_fonts(fonts.into_iter().map(Cow::Borrowed).collect());
}

/// What to choose the letter from: the ones that come with the app, then
/// everything installed.
pub fn fonts(cx: &App) -> &'static [String] {
    // GPUI reads the fonts once, when it starts; asking again is slow and
    // brings nothing new.
    static LIST: OnceLock<Vec<String>> = OnceLock::new();
    LIST.get_or_init(|| {
        let mut list: Vec<String> = look::FONTS.iter().map(|f| f.to_string()).collect();
        let mut installed = cx.text_system().all_font_names();
        installed.retain(|f| !f.starts_with(['.', '@']) && !list.contains(f));
        installed.sort_by_key(|f| f.to_lowercase());
        installed.dedup();
        list.extend(installed);
        list
    })
}

/// The user turned on a contrast theme in Windows: plain surfaces, strong
/// text, nothing decorative.
fn for_contrast(mut l: LookCfg) -> LookCfg {
    l.background = "black".into();
    l.material = "solid".into();
    l.pattern = "none".into();
    l.tint = 0;
    l.selected = "full".into();
    l.icons = "line".into();
    l.pointer_light = false;
    l.edge_light = false;
    l
}

/// Applies the look chosen in the settings.
pub fn apply(s: &Settings, cx: &mut App) {
    match s.general.theme.as_str() {
        "light" => Theme::change(ThemeMode::Light, None, cx),
        "system" => Theme::sync_system_appearance(None, cx),
        _ => Theme::change(ThemeMode::Dark, None, cx),
    }
    let dark = Theme::global(cx).is_dark();
    let strong = system::contrast_theme();
    let cfg = if strong {
        for_contrast(s.look.clone())
    } else {
        s.look.clone()
    };
    let c = look::colours(&cfg, dark, system::accent_colour());
    ACCENT.store(c.accent, Ordering::Relaxed);
    let clear = cfg.material != "solid" && system::transparency();
    let old = cx
        .try_global::<Look>()
        .map(|l| (l.clear, l.cfg.material.clone()));
    let still = cfg.motion == "none" || !system::animations();
    let l = Look { cfg, c, clear };

    let text = hex(l.c.text);
    let quiet = l.quiet();
    let quieter = text.opacity(if dark { 0.17 } else { 0.13 });
    let line = text.opacity(if strong { 0.6 } else { 0.10 });
    let on_accent = hex(l.c.on_accent);
    let away = if dark { 0xFFFFFF } else { 0x000000 };
    let step = |by: f32| {
        let (a, b) = (mix(l.c.accent, away, by), mix(l.c.second, away, by));
        ThemeToken::new(hex(a), gradient(a, b))
    };
    let (plain, hover, active) = (step(0.), step(0.10), step(0.18));
    let accent = l.accent();
    // Menus lie over the content of their window, where nothing blurs it.
    let menu = hex(mix(l.c.card, l.c.text, if dark { 0.05 } else { 0. }));
    // Not `global_mut`: the widgets paint from a second copy of the colours
    // that only `update` keeps in step.
    Theme::update(cx, |t| {
        t.font_family = family(&l.cfg.font);
        t.font_size = px(16. * f32::from(l.cfg.text_size) / 100.);
        t.radius = l.small_radius();
        t.radius_lg = l.radius();
        // Always there: a bar that hides leaves no sign that a list goes on.
        t.scrollbar_mode = ScrollbarMode::Always;
        let c = &mut t.colors;
        c.background = hex(l.c.card);
        c.foreground = text;
        c.muted = quiet;
        c.muted_foreground = hex(l.c.muted);
        c.border = line;
        c.input = hex(l.c.field);
        c.popover = menu;
        c.popover_foreground = text;
        c.secondary = quiet;
        c.secondary_hover = quieter;
        c.secondary_active = quieter;
        c.secondary_foreground = text;
        c.accent = quiet;
        c.accent_foreground = text;
        c.button = quiet;
        c.button_hover = quieter;
        c.button_active = quieter;
        c.button_foreground = text;
        c.button_secondary = quiet;
        c.button_secondary_hover = quieter;
        c.button_secondary_active = quieter;
        c.button_secondary_foreground = text;
        c.sidebar = hex(l.c.window);
        c.sidebar_foreground = text;
        c.sidebar_border = line;
        c.title_bar = hex(l.c.window);
        c.title_bar_border = line;
        c.scrollbar = transparent_black();
        c.scrollbar_thumb = hex(l.c.muted).opacity(0.45);
        c.scrollbar_thumb_hover = hex(l.c.muted).opacity(0.8);
        c.tab_bar_segmented = quiet;
        c.list_hover = text.opacity(if dark { 0.07 } else { 0.05 });
        c.switch = hex(l.c.off);
        // One knob for both ends: ink when the gradient needs ink.
        c.switch_thumb = if dark { on_accent } else { white() };

        c.primary_foreground = on_accent;
        c.button_primary_foreground = on_accent;
        c.ring = accent;
        c.slider_thumb = accent;
        c.link = l.accent_text();
        c.caret = accent;
        c.list_active = l.soft_accent();
        c.list_active_border = accent;
        c.selection = accent.opacity(0.30);
        c.sidebar_primary = accent;
        c.sidebar_primary_foreground = on_accent;

        // Good, watch out, broken: the same in the notes, the network tools
        // and the meters.
        c.success = hex(l.c.good);
        c.warning = hex(l.c.warn);
        c.danger = hex(l.c.bad);
        c.info = l.accent_text();

        let k = &mut t.tokens;
        for (at, v) in [
            (&mut k.primary, plain),
            (&mut k.primary_hover, hover),
            (&mut k.primary_active, active),
            (&mut k.button_primary, plain),
            (&mut k.button_primary_hover, hover),
            (&mut k.button_primary_active, active),
            (&mut k.slider_bar, plain),
            (&mut k.progress_bar, plain),
        ] {
            *at = v;
        }
    });
    // The solid side of each gradient, for borders and outlined buttons.
    let now = (clear, l.cfg.material.clone());
    cx.set_global(l);
    super::backdrop::relight(cx);
    cx.set_reduce_motion(still);
    if cx.has_global::<crate::win::app::Keywright>() {
        super::paint_frames(cx);
        if old.is_some_and(|o| o != now) {
            super::change_material(cx);
        }
    }
}

/// What Windows puts behind a window of the app.
pub fn behind(cx: &App) -> WindowBackgroundAppearance {
    let l = look(cx);
    match (l.clear, l.cfg.material.as_str()) {
        (false, _) => WindowBackgroundAppearance::Opaque,
        (true, "mica") => WindowBackgroundAppearance::MicaBackdrop,
        _ => WindowBackgroundAppearance::Blurred,
    }
}

/// Recording red (DESIGN.md: `recording`): the same in every look.
pub fn recording() -> Hsla {
    hex(0xC42B1C)
}

/// Digits of one width, so a value does not dance as it changes.
pub fn tabular() -> FontFeatures {
    FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
}

/// The colour of a part of the app, used in its icon so the part is
/// recognised before its name is read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Hue {
    Home,
    Keyboard,
    Text,
    Windows,
    Macros,
    Sound,
    Files,
    Network,
    Pc,
    Settings,
}

impl Hue {
    /// Fill, icon on a card, icon on the fill.
    fn colours(self, cx: &App) -> (u32, u32, u32) {
        look(cx).c.parts[self as usize]
    }

    pub fn fill(self, cx: &App) -> Hsla {
        hex(self.colours(cx).0)
    }

    pub fn icon(self, cx: &App) -> Hsla {
        if look(cx).cfg.icons == "line" && look(cx).cfg.modules == "accent" {
            return cx.theme().foreground;
        }
        hex(self.colours(cx).1)
    }

    pub fn on_fill(self, cx: &App) -> Hsla {
        hex(self.colours(cx).2)
    }
}
