//! The explanation of the setting under the pointer, for the panel beside
//! the settings pages.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::*;

/// The page being drawn has the panel next to it.
static PANEL: AtomicBool = AtomicBool::new(false);

/// Set around drawing the body of a page: rows are built without a way to
/// ask their page.
pub fn set_panel(on: bool) {
    PANEL.store(on, Ordering::Relaxed);
}

pub fn panel() -> bool {
    PANEL.load(Ordering::Relaxed)
}

#[derive(Default, Clone, PartialEq)]
pub struct Hint {
    pub title: String,
    pub text: String,
}

impl Global for Hint {}

pub fn is(title: &str, cx: &App) -> bool {
    cx.try_global::<Hint>().is_some_and(|h| h.title == title)
}

pub fn get(cx: &App) -> Option<Hint> {
    cx.try_global::<Hint>()
        .filter(|h| !h.title.is_empty())
        .cloned()
}

pub fn set(title: &str, text: &str, cx: &mut App) {
    let new = Hint {
        title: title.into(),
        text: text.into(),
    };
    if cx.try_global::<Hint>() != Some(&new) {
        cx.set_global(new);
    }
}

pub fn clear(cx: &mut App) {
    set("", "", cx);
}
