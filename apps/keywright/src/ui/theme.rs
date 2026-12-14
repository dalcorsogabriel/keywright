//! Keywright tokens on top of the gpui-component theme (DESIGN.md §3).

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;

/// "system", "light" or "dark".
pub fn apply(choice: &str, cx: &mut App) {
    match choice {
        "light" => Theme::change(ThemeMode::Light, None, cx),
        "dark" => Theme::change(ThemeMode::Dark, None, cx),
        _ => Theme::sync_system_appearance(None, cx),
    }
    let dark = Theme::global_mut(cx).is_dark();
    // Teak accent, contrast-checked for each mode.
    let (accent, on_accent): (Hsla, Hsla) = if dark {
        (rgb(0xF0A868).into(), rgb(0x1B1B1B).into())
    } else {
        (rgb(0x8F4F12).into(), rgb(0xFFFFFF).into())
    };
    let t = Theme::global_mut(cx);
    t.colors.primary = accent;
    t.colors.primary_hover = accent.opacity(0.9);
    t.colors.primary_active = accent.opacity(0.8);
    t.colors.primary_foreground = on_accent;
    t.colors.ring = accent;
    t.colors.slider_bar = accent;
    t.colors.slider_thumb = accent;
    t.colors.switch = accent;
    t.colors.link = accent;
    t.colors.caret = accent;
    t.colors.list_active = accent.opacity(0.14);
    t.colors.list_active_border = accent;
    t.colors.selection = accent.opacity(0.25);
    t.colors.sidebar_primary = accent;
    t.colors.sidebar_primary_foreground = on_accent;
    t.colors.progress_bar = accent;
    cx.refresh_windows();
}

/// Accent as 0xRRGGBB for Win32 drawing (window borders, snap overlay).
pub const ACCENT_RGB: u32 = 0xC8742A;

/// Recording red (DESIGN.md: `recording`).
pub fn recording() -> Hsla {
    rgb(0xC42B1C).into()
}
