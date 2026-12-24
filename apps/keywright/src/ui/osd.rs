//! On-screen display: a small pill near the bottom of the screen that
//! confirms what a shortcut did ("Microphone muted", "Volume 40%") and fades
//! after a moment. It never takes the focus.

use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Popup;
use crate::win::app::Keywright;

const SHOW_FOR: Duration = Duration::from_millis(1400);
/// Messages longer than this get the wide window and more time to read.
const SHORT: usize = 36;

/// What the OSD shows. Kept outside the window so a message sent while the
/// window is still being created is not lost, and only the newest message's
/// timer closes it.
#[derive(Default)]
struct OsdState {
    text: String,
    level: Option<f32>,
    wide: bool,
    generation: u64,
}

impl Global for OsdState {}

pub struct Osd;

impl Render for Osd {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (text, level) = cx
            .try_global::<OsdState>()
            .map(|o| (o.text.clone(), o.level))
            .unwrap_or_default();
        let t = cx.theme();
        v_flex()
            .size_full()
            .justify_center()
            .px_4()
            .gap_1()
            .rounded_full()
            .bg(t.popover.opacity(0.96))
            .border_1()
            .border_color(t.border)
            .text_color(t.foreground)
            .text_sm()
            .child(div().w_full().truncate().text_center().child(text))
            .when_some(level, |d, l| {
                d.child(
                    h_flex()
                        .w_full()
                        .h(px(4.))
                        .rounded_full()
                        .bg(t.muted)
                        .child(
                            div()
                                .h_full()
                                .rounded_full()
                                .bg(t.primary)
                                .w(relative(l.clamp(0.0, 1.0))),
                        ),
                )
            })
    }
}

/// Shows a message (replacing the one on screen).
pub fn show(text: &str, cx: &mut App) {
    open(text.to_string(), None, cx);
}

/// Shows a message with a level bar (0..1), e.g. the volume.
pub fn level(value: f32, text: &str, cx: &mut App) {
    open(text.to_string(), Some(value), cx);
}

fn width(wide: bool) -> f32 {
    if wide { 580. } else { 280. }
}

fn open(text: String, level: Option<f32>, cx: &mut App) {
    if !cx.global::<Keywright>().settings.general.osd {
        return;
    }
    let had_level = cx
        .try_global::<OsdState>()
        .is_some_and(|o| o.level.is_some());
    let chars = text.chars().count();
    let wide = chars > SHORT;
    let was_wide = cx.try_global::<OsdState>().is_some_and(|o| o.wide);
    if wide != was_wide {
        // Another width means another place: a new window.
        super::close(Popup::Osd, cx);
    }
    let show_for = if wide {
        SHOW_FOR + Duration::from_millis(45 * (chars - SHORT).min(60) as u64)
    } else {
        SHOW_FOR
    };
    let generation = {
        let st = cx.default_global::<OsdState>();
        st.wide = wide;
        st.text = text;
        st.level = level;
        st.generation += 1;
        st.generation
    };
    let existing = cx.global::<Keywright>().windows.get(&Popup::Osd).copied();
    let shown = existing.is_some_and(|h| {
        h.update(cx, |_, window, _| {
            if had_level != level.is_some() {
                let h = if level.is_some() { 56.0 } else { 44.0 };
                window.resize(size(px(width(wide)), px(h)));
            }
            window.refresh();
        })
        .is_ok()
    });
    if !shown {
        if existing.is_some() {
            cx.global_mut::<Keywright>().windows.remove(&Popup::Osd);
        }
        let w = width(wide);
        let h = if level.is_some() { 56.0 } else { 44.0 };
        let size = size(px(w), px(h));
        let mut bounds = Bounds::centered(None, size, cx);
        if let Some(d) = cx.primary_display() {
            let db = d.bounds();
            bounds.origin.y = db.origin.y + db.size.height - size.height - px(96.);
        }
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            titlebar: None,
            focus: false,
            show: true,
            kind: WindowKind::PopUp,
            is_movable: false,
            is_resizable: false,
            is_minimizable: false,
            window_background: WindowBackgroundAppearance::Transparent,
            ..WindowOptions::default()
        };
        // Does nothing if the window is already being created; it will
        // render the newest state.
        super::show(Popup::Osd, options, cx, |_, cx| cx.new(|_| Osd));
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(show_for).await;
        cx.update(|cx| {
            if cx.try_global::<OsdState>().map(|o| o.generation) == Some(generation) {
                super::close(Popup::Osd, cx);
            }
        });
    })
    .detach();
}
