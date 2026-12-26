//! The indicator at the top of the screen (D-017): visible the whole time a
//! macro records or plays, or a paste sequence collects copies. It never
//! takes focus.

use std::time::Duration;

use gpui_kit::component::h_flex;
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Popup;
use crate::win::app::{self, Keywright};

pub struct Pill {
    /// The weak half of the beat.
    dim: bool,
}

impl Pill {
    fn new(cx: &mut Context<Self>) -> Self {
        // Two redraws a second, not sixty: something else is being recorded.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(650))
                    .await;
                let went = this.update(cx, |this, cx| {
                    let beats = cx.global::<Keywright>().recording
                        && super::theme::look(cx).cfg.motion != "none";
                    if beats || this.dim {
                        this.dim = beats && !this.dim;
                        cx.notify();
                    }
                });
                if went.is_err() {
                    return;
                }
            }
        })
        .detach();
        Pill { dim: false }
    }
}

impl Render for Pill {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let st = cx.global::<Keywright>();
        let t = st.t;
        let recording = st.recording;
        let sequence = !recording && !st.playing;
        let text = if sequence {
            let n = st.queue.remaining();
            let keys = st.keys_label_for("queue.paste_next").unwrap_or_default();
            match (n, st.pt()) {
                (0, true) => "Sequência: copie os itens em ordem".to_string(),
                (0, false) => "Sequence: copy the items in order".to_string(),
                (_, true) => format!("Sequência: {n} para colar · {keys}"),
                (_, false) => format!("Sequence: {n} to paste · {keys}"),
            }
        } else if recording {
            format!("{} · {}", t.recording, t.recording_hint)
        } else {
            t.playing.to_string()
        };
        let l = super::theme::look(cx);
        let ink = if sequence {
            super::theme::hex(l.c.on_accent)
        } else {
            white()
        };
        // The dot beats while something records.
        let dot = div()
            .size(px(10.))
            .flex_shrink_0()
            .rounded_full()
            .bg(ink.opacity(if self.dim { 0.45 } else { 1. }));
        let stop = if sequence {
            st.tr("Cancel", "Cancelar")
        } else {
            t.stop
        };
        h_flex()
            .size_full()
            .pl_4()
            .pr_2()
            .gap_2p5()
            .items_center()
            .rounded_full()
            .map(|d| {
                if sequence {
                    d.bg(l.gradient())
                } else {
                    d.bg(super::theme::recording())
                }
            })
            .text_color(ink)
            .text_sm()
            .font_weight(FontWeight::MEDIUM)
            .child(dot)
            .child(div().flex_1().min_w_0().truncate().child(text))
            .child(
                div()
                    .id("pill-stop")
                    .role(Role::Button)
                    .aria_label(stop)
                    .flex_none()
                    .px_3()
                    .py_1()
                    .rounded_full()
                    .bg(ink.opacity(0.18))
                    .hover(|d| d.bg(ink.opacity(0.30)))
                    .cursor_pointer()
                    .child(stop)
                    .on_click(move |_, _, cx| {
                        let action = if sequence {
                            "queue.toggle"
                        } else if recording {
                            "macro.record_toggle"
                        } else {
                            "macro.stop"
                        };
                        let _ = app::run_action(action, cx);
                    }),
            )
    }
}

/// Shows or hides the pill to match the state.
pub fn sync(cx: &mut App) {
    let st = cx.global::<Keywright>();
    let want = st.recording || st.playing || st.queue.is_active();
    if !want {
        super::close(Popup::Pill, cx);
        return;
    }
    if super::is_open(Popup::Pill, cx) {
        cx.refresh_windows();
        return;
    }
    let size = size(px(360.), px(42.));
    let mut bounds = Bounds::centered(None, size, cx);
    if let Some(d) = cx.primary_display() {
        bounds.origin.y = d.bounds().origin.y + px(12.);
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
    super::show(Popup::Pill, options, cx, |_, cx| cx.new(Pill::new));
}
