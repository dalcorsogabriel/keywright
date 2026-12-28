//! On-screen notices: a small island at the top (or the bottom) of the
//! screen that confirms what a shortcut did ("Microphone muted", the volume)
//! and leaves after a moment. It never takes the focus nor a click.

use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_input_win::winutil;

use super::assets::Lucide;
use super::{Popup, backdrop, chart, theme, widgets};
use crate::win::app::Keywright;

const SHOW_FOR: Duration = Duration::from_millis(1500);
/// Messages longer than this get the wide window and more time to read.
const SHORT: usize = 34;
/// Room around the island for its glow.
const AROUND: f32 = 16.;
const HEIGHT: f32 = 48.;

/// What the notice shows. Kept outside the window so a message sent while
/// the window is still being created is not lost, and only the newest
/// message's timer closes it.
#[derive(Default)]
struct OsdState {
    text: String,
    level: Option<f32>,
    /// Where the window is: the wide one or not, at the top or not.
    spot: (bool, bool),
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
        let l = theme::look(cx);
        let icon = match level {
            Some(v) => {
                let icon = if v <= 0. {
                    Lucide::VolumeX
                } else {
                    Lucide::Volume2
                };
                div()
                    .size(px(30.))
                    .flex_shrink_0()
                    .rounded_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(l.gradient())
                    .child(
                        Icon::new(icon)
                            .with_size(px(16.))
                            .text_color(theme::hex(l.c.on_accent)),
                    )
                    .into_any_element()
            }
            None => widgets::logo(22.).into_any_element(),
        };
        // "Brave 40%": the number is at the end of the line anyway.
        let name = match level {
            Some(_) => text
                .trim_end_matches(|c: char| c.is_ascii_digit() || c == '%' || c == ' ')
                .to_string(),
            None => text,
        };
        let radius = px(HEIGHT / 2.);
        let island = h_flex()
            .relative()
            .h(px(HEIGHT))
            .max_w_full()
            .pl(px(9.))
            .pr_4()
            .gap_3()
            .items_center()
            .rounded(radius)
            .bg(theme::hex(l.c.card))
            .border_1()
            .border_color(if l.lit() {
                l.accent().opacity(0.45)
            } else {
                l.edge()
            })
            .text_color(t.foreground)
            .text_sm()
            .child(backdrop::glow(
                radius,
                px(1.),
                AROUND - 2.,
                if l.lit() {
                    l.accent().opacity(0.28)
                } else {
                    black().opacity(0.22)
                },
            ))
            .child(icon)
            .when(!name.is_empty(), |d| {
                d.child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::MEDIUM)
                        .child(name),
                )
            })
            .when_some(level, |d, v| {
                d.child(div().w(px(150.)).child(chart::meter(v, 6., cx)))
                    .child(
                        div()
                            .w(px(30.))
                            .text_right()
                            .font_weight(FontWeight::SEMIBOLD)
                            .font_features(theme::tabular())
                            .child(format!("{:.0}", v * 100.)),
                    )
            });
        div()
            .size_full()
            .p(px(AROUND))
            .flex()
            .justify_center()
            .child(backdrop::drop_in("osd", island, cx))
    }
}

/// Shows a message (replacing the one on screen).
pub fn show(text: &str, cx: &mut App) {
    // Errors come in English from code that does not know the language.
    let pt = cx.global::<Keywright>().pt();
    open(keywright_core::i18n::known(text, pt), None, cx);
}

/// Shows a message with a level bar (0..1), e.g. the volume.
pub fn level(value: f32, text: &str, cx: &mut App) {
    open(text.to_string(), Some(value.clamp(0., 1.)), cx);
}

/// Where the notice goes: under the recording indicator when that is there.
fn place(wide: bool, cx: &mut App) -> Bounds<Pixels> {
    let w = if wide { 600. } else { 360. } + 2. * AROUND;
    let h = HEIGHT + 2. * AROUND;
    let top = theme::look(cx).cfg.notices == "top";
    let below = if super::is_open(Popup::Pill, cx) {
        52.
    } else {
        0.
    };
    let mut bounds = Bounds::centered(None, size(px(w), px(h)), cx);
    if let Some(d) = cx.primary_display() {
        let db = d.bounds();
        bounds.origin.y = if top {
            db.origin.y + px(14. + below - AROUND)
        } else {
            db.bottom() - px(h + 88. - AROUND)
        };
    }
    bounds
}

fn open(text: String, level: Option<f32>, cx: &mut App) {
    if !cx.global::<Keywright>().settings.general.osd {
        return;
    }
    let chars = text.chars().count();
    let wide = chars > SHORT || (level.is_some() && chars > 12);
    let spot = (wide, theme::look(cx).cfg.notices == "top");
    if cx.try_global::<OsdState>().is_some_and(|o| o.spot != spot) {
        // Another place: a new window.
        super::close(Popup::Osd, cx);
    }
    let show_for =
        SHOW_FOR + Duration::from_millis(45 * chars.saturating_sub(SHORT).min(60) as u64);
    let generation = {
        let st = cx.default_global::<OsdState>();
        st.spot = spot;
        st.text = text;
        st.level = level;
        st.generation += 1;
        st.generation
    };
    let existing = cx.global::<Keywright>().windows.get(&Popup::Osd).copied();
    let shown = existing.is_some_and(|h| h.update(cx, |_, window, _| window.refresh()).is_ok());
    if !shown {
        if existing.is_some() {
            cx.global_mut::<Keywright>().windows.remove(&Popup::Osd);
        }
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(place(wide, cx))),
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
        super::show(Popup::Osd, options, cx, |window, cx| {
            // It may lie over the tabs of a browser: clicks go through.
            if let Some(h) = super::hwnd_of(window) {
                crate::win::shell::run(move || winutil::click_through(winutil::from_raw(h)));
            }
            cx.new(|_| Osd)
        });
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
