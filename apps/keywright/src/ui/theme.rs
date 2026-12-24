//! Keywright's look on top of the gpui-component theme (DESIGN.md): cool
//! neutral surfaces, one accent the user can choose, and a colour of its
//! own for each part of the app.

use std::sync::atomic::{AtomicU32, Ordering};

use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;
use keywright_core::color;
use keywright_core::settings::General;

/// Accent for Win32 drawing (window borders, snap overlay), as 0xRRGGBB.
static ACCENT: AtomicU32 = AtomicU32::new(0x2B5FE3);

pub fn accent_rgb() -> u32 {
    ACCENT.load(Ordering::Relaxed)
}

fn hex(c: u32) -> Hsla {
    rgb(c).into()
}

/// The surfaces and text colours of one mode.
struct Surfaces {
    window: u32,
    card: u32,
    popover: u32,
    text: u32,
    muted: u32,
    quiet: u32,
    quiet_hover: u32,
    line: Hsla,
    field: u32,
}

fn surfaces(dark: bool) -> Surfaces {
    if dark {
        Surfaces {
            window: 0x12151B,
            card: 0x1C212A,
            popover: 0x1A1F27,
            text: 0xE8EBF1,
            muted: 0x9FA9B9,
            quiet: 0x272E39,
            quiet_hover: 0x323A47,
            line: white().opacity(0.09),
            field: 0x3E4756,
        }
    } else {
        Surfaces {
            window: 0xF3F5F9,
            card: 0xFFFFFF,
            popover: 0xFCFDFE,
            text: 0x1A2030,
            muted: 0x586274,
            quiet: 0xE8ECF3,
            quiet_hover: 0xDCE2EC,
            line: hex(0x0F172A).opacity(0.10),
            field: 0xB4BDCC,
        }
    }
}

/// Applies the look chosen in the settings.
pub fn apply(g: &General, cx: &mut App) {
    match g.theme.as_str() {
        "light" => Theme::change(ThemeMode::Light, None, cx),
        "dark" => Theme::change(ThemeMode::Dark, None, cx),
        _ => Theme::sync_system_appearance(None, cx),
    }
    let dark = Theme::global(cx).is_dark();
    let s = surfaces(dark);
    let wanted = color::accent(&g.accent, crate::win::system::accent_colour(), dark);
    let accent = color::readable(wanted, s.card, 4.5);
    ACCENT.store(accent, Ordering::Relaxed);
    let on_accent = hex(color::text_on(accent));
    let away = if dark { 0xFFFFFF } else { 0x000000 };
    let (hover, active) = (
        hex(color::mix(accent, away, 0.10)),
        hex(color::mix(accent, away, 0.20)),
    );
    let accent = hex(accent);
    // Not `global_mut`: the widgets paint from a second copy of the colours
    // that only `update` keeps in step.
    Theme::update(cx, |t| {
        t.radius = px(8.);
        t.radius_lg = px(12.);
        // Always there: a bar that hides leaves no sign that a list goes on.
        t.scrollbar_mode = ScrollbarMode::Always;
        let c = &mut t.colors;
        c.background = hex(s.card);
        c.foreground = hex(s.text);
        c.muted = hex(s.quiet);
        c.muted_foreground = hex(s.muted);
        c.border = s.line;
        c.input = hex(s.field);
        c.popover = hex(s.popover);
        c.popover_foreground = hex(s.text);
        c.secondary = hex(s.quiet);
        c.secondary_hover = hex(s.quiet_hover);
        c.secondary_active = hex(s.quiet_hover);
        c.secondary_foreground = hex(s.text);
        c.accent = hex(s.quiet);
        c.accent_foreground = hex(s.text);
        c.button = hex(s.quiet);
        c.button_hover = hex(s.quiet_hover);
        c.button_active = hex(s.quiet_hover);
        c.button_foreground = hex(s.text);
        c.sidebar = hex(s.window);
        c.sidebar_foreground = hex(s.text);
        c.sidebar_border = s.line;
        c.title_bar = hex(s.window);
        c.title_bar_border = s.line;
        c.scrollbar = transparent_black();
        c.scrollbar_thumb = hex(s.muted).opacity(0.45);
        c.scrollbar_thumb_hover = hex(s.muted).opacity(0.8);
        c.tab_bar_segmented = hex(s.quiet);
        c.list_hover = hex(s.quiet).opacity(0.7);
        c.switch = hex(s.field);

        c.primary = accent;
        c.primary_hover = hover;
        c.primary_active = active;
        c.primary_foreground = on_accent;
        c.button_primary = accent;
        c.button_primary_hover = hover;
        c.button_primary_active = active;
        c.button_primary_foreground = on_accent;
        c.ring = accent;
        c.slider_bar = accent;
        c.slider_thumb = accent;
        c.link = accent;
        c.caret = accent;
        c.list_active = accent.opacity(0.14);
        c.list_active_border = accent;
        c.selection = accent.opacity(0.28);
        c.sidebar_primary = accent;
        c.sidebar_primary_foreground = on_accent;
        c.progress_bar = accent;

        // Good, watch out, broken: the same in the notes, the network tools
        // and the meters.
        c.success = hex(if dark { 0x4CC38A } else { 0x1A7F4B });
        c.warning = hex(if dark { 0xF0B849 } else { 0x9A6200 });
        c.danger = hex(if dark { 0xFF8A80 } else { 0xC62828 });
        c.info = accent;
    });
    if cx.has_global::<crate::win::app::Keywright>() {
        super::paint_frames(cx);
    }
}

/// Background of a whole window, over Mica.
pub fn window(cx: &App) -> Hsla {
    let dark = Theme::global(cx).is_dark();
    hex(surfaces(dark).window).opacity(if dark { 0.88 } else { 0.86 })
}

/// Recording red (DESIGN.md: `recording`).
pub fn recording() -> Hsla {
    hex(0xC42B1C)
}

/// The colour of a part of the app, used behind its white icon so the part
/// is recognised before its name is read.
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
    pub fn color(self) -> Hsla {
        hex(match self {
            Hue::Home => 0x2B5FE3,
            Hue::Keyboard => 0x6A55C9,
            Hue::Text => 0x2477C9,
            Hue::Windows => 0x0F837A,
            Hue::Macros => 0xC7366A,
            Hue::Sound => 0xC2571A,
            Hue::Files => 0x3F7F3A,
            Hue::Network => 0x0A7EA4,
            Hue::Pc => 0x5A6577,
            Hue::Settings => 0x6B7280,
        })
    }
}
