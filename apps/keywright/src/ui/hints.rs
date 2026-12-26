//! The explanation of the setting under the pointer, for the panel beside
//! the settings pages.

use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::prelude::*;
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

// The row a search led to: it stands out for a moment, and the page scrolls
// to it. Only the UI thread draws.
thread_local! {
    static AIM: RefCell<Option<String>> = const { RefCell::new(None) };
    static SPOT: Cell<Option<Pixels>> = const { Cell::new(None) };
    static WORDS: RefCell<Option<Hint>> = const { RefCell::new(None) };
}

/// The next row drawn with this name is the one looked for.
pub fn aim(title: Option<String>) {
    AIM.set(title);
    SPOT.set(None);
    WORDS.set(None);
}

/// A row is being pointed out: the mouse does not change the panel.
pub fn aiming() -> bool {
    AIM.with_borrow(|a| a.is_some())
}

/// What the panel says about the row looked for.
pub fn explain(title: &str, text: &str) {
    WORDS.set(Some(Hint {
        title: title.into(),
        text: text.into(),
    }));
}

/// Moves that explanation to the panel.
pub fn show_words(cx: &mut App) {
    if let Some(h) = WORDS.take() {
        set(&h.title, &h.text, cx);
    }
}

/// This row is the one looked for.
pub fn aimed(title: &str) -> bool {
    AIM.with_borrow(|a| a.as_deref() == Some(title))
}

/// Where that row was in the last frame, from the top of the window.
pub fn spot() -> Option<Pixels> {
    SPOT.get()
}

/// Notes the place of the element it is in, which must be `relative`.
pub fn marker() -> impl IntoElement {
    canvas(
        |bounds, _, _| SPOT.set(Some(bounds.origin.y)),
        |_, _, _, _| {},
    )
    .absolute()
    .top_0()
    .left_0()
    .size_0()
}
