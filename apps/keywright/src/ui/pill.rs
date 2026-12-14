//! The recording indicator (D-017): visible the whole time a macro records
//! or plays. It never takes focus.

use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Popup;
use crate::win::app::{self, Keywright};

pub struct Pill;

impl Render for Pill {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let st = cx.global::<Keywright>();
        let t = st.t;
        let recording = st.recording;
        let red = super::theme::recording();
        let text = if recording {
            format!("{} · {}", t.recording, t.recording_hint)
        } else {
            t.playing.to_string()
        };
        let _ = cx.theme();
        h_flex()
            .size_full()
            .px_3()
            .gap_2()
            .rounded_full()
            .bg(red)
            .text_color(white())
            .text_sm()
            .child(div().size(px(10.)).rounded_full().bg(white()))
            .child(div().flex_1().truncate().child(text))
            .child(
                Button::new("pill-stop")
                    .compact()
                    .label(t.stop)
                    .on_click(move |_, _, cx| {
                        let action = if recording {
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
    let want = st.recording || st.playing;
    if !want {
        super::close(Popup::Pill, cx);
        return;
    }
    if super::is_open(Popup::Pill, cx) {
        cx.refresh_windows();
        return;
    }
    let size = size(px(340.), px(40.));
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
    super::show(Popup::Pill, options, cx, |_, cx| cx.new(|_| Pill));
}
