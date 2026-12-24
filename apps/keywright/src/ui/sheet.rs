//! The shortcut sheet: every Hyper shortcut on one screen. It appears while
//! Hyper is held alone for a moment (and goes away on release), or on demand
//! from the palette.

use std::sync::atomic::{AtomicBool, Ordering};

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::actions::{self, Group};
use keywright_core::keyboard::Chord;

use super::{Popup, widgets};
use crate::win::app::Keywright;

/// The sheet on screen was opened by holding Hyper.
static HELD: AtomicBool = AtomicBool::new(false);

pub struct Sheet {
    /// Opened by holding Hyper (closes on release) rather than on demand.
    auto: bool,
    _sub: Option<Subscription>,
}

impl super::Navigable for Sheet {
    fn nav(&mut self, nav: super::Nav, _: &mut Window, cx: &mut Context<Self>) -> bool {
        if nav == super::Nav::Escape {
            cx.defer(hide);
            return true;
        }
        false
    }
}

impl Render for Sheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let st = cx.global::<Keywright>();
        let entries = entries(st);
        let columns = arrange(&entries, columns_in(window.viewport_size().width));
        let block = |g: Group| {
            v_flex()
                .gap_0p5()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.primary)
                        .child(g.label(st.lang)),
                )
                .children(entries.iter().filter(|e| e.0 == g).map(|(_, name, keys)| {
                    h_flex()
                        .gap_2()
                        .justify_between()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_xs()
                                .truncate()
                                .child(name.clone()),
                        )
                        .child(widgets::keys(&keys.replacen("Hyper + ", "", 1), cx))
                }))
        };
        let columns: Vec<Div> = columns
            .into_iter()
            .map(|(_, groups)| {
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_4()
                    .children(groups.into_iter().map(block))
            })
            .collect();
        let kb = &st.settings.keyboard;
        let accents: Option<String> = (kb.accents && kb.hyper_key != "none" && !kb.advanced_file)
            .then(|| {
                kb.accent_map
                    .iter()
                    .map(|a| {
                        let first: String = a.chars.chars().take(5).collect();
                        format!("{}  {first}", keywright_core::keyboard::key_label(&a.key))
                    })
                    .collect::<Vec<_>>()
                    .join("   ·   ")
            });
        let accents_title = st.tr(
            "Accents: Hyper + Alt + letter, again for the next one",
            "Acentos: Hyper + Alt + letra, de novo para o próximo",
        );
        let title = st.tr("Hyper +", "Hyper +");
        let hint = if self.auto {
            st.tr("Release Hyper to close", "Solte o Hyper para fechar")
        } else {
            st.tr("Esc to close", "Esc para fechar")
        };
        super::frame(cx)
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(div().text_xs().text_color(t.muted_foreground).child(hint)),
            )
            .child(
                div()
                    .id("sheet-cols")
                    .flex()
                    .items_start()
                    .gap_8()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(columns),
            )
            .when_some(accents, |d, a| {
                d.child(
                    v_flex()
                        .gap_1()
                        .pt_2()
                        .border_t_1()
                        .border_color(t.border)
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.primary)
                                .child(accents_title),
                        )
                        .child(div().text_sm().whitespace_normal().child(a)),
                )
            })
    }
}

type Entry = (Group, String, String);

const GROUPS: [Group; 9] = [
    Group::General,
    Group::Clipboard,
    Group::Windows,
    Group::Text,
    Group::Audio,
    Group::Macros,
    Group::Tools,
    Group::Network,
    Group::System,
];

/// The shortcuts that work now, as (group, command, keys).
fn entries(st: &Keywright) -> Vec<Entry> {
    // Shortcuts limited to another app don't apply here; one limited to
    // this app hides the everywhere one on the same keys.
    let focused = st.focused_app.as_deref().unwrap_or_default();
    let here = |s: &&keywright_core::settings::Shortcut| {
        if s.app.is_empty() {
            !st.settings
                .shortcuts
                .iter()
                .any(|o| o.keys == s.keys && !o.app.is_empty() && o.app == focused)
        } else {
            s.app == focused
        }
    };
    let mut entries: Vec<Entry> = st
        .settings
        .shortcuts
        .iter()
        .filter(here)
        .filter_map(|s| {
            let c = Chord::parse(&s.keys).ok()?;
            let group = actions::find(&s.action).map_or(Group::Tools, |a| a.group);
            Some((group, st.action_label(&s.action), c.label()))
        })
        .collect();
    entries.sort_by_key(|e| (e.0 as u8, e.1.to_lowercase()));
    entries
}

/// The groups of each column and its height in lines: each group goes to
/// the shortest column so far.
fn arrange(entries: &[Entry], count: usize) -> Vec<(usize, Vec<Group>)> {
    let mut columns: Vec<(usize, Vec<Group>)> = vec![(0, Vec::new()); count];
    for g in GROUPS {
        let rows = entries.iter().filter(|e| e.0 == g).count();
        if rows > 0
            && let Some(c) = columns.iter_mut().min_by_key(|c| c.0)
        {
            c.0 += rows + 2;
            c.1.push(g);
        }
    }
    columns
}

fn columns_in(width: Pixels) -> usize {
    match width {
        w if w < px(760.) => 2,
        w if w < px(1080.) => 3,
        _ => 4,
    }
}

const WIDTH: f32 = 1200.;
/// One shortcut with its keycap.
const LINE: f32 = 28.;
/// Title, accents and margins.
const REST: f32 = 150.;

fn options(focus: bool, cx: &App) -> WindowOptions {
    let room = cx
        .primary_display()
        .map_or(size(px(1366.), px(768.)), |d| d.bounds().size);
    let w = (room.width - px(40.)).min(px(WIDTH));
    let columns = arrange(&entries(cx.global::<Keywright>()), columns_in(w));
    let lines = columns.iter().map(|c| c.0).max().unwrap_or(0);
    let h = px(lines as f32 * LINE + REST).min(room.height - px(80.));
    let mut o = super::popup_options(WIDTH, REST, cx);
    o.focus = focus;
    o.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
        None,
        size(w, h),
        cx,
    )));
    o
}

/// Shows the sheet. `manual`: opened on demand (takes focus, Esc closes).
pub fn show(manual: bool, cx: &mut App) {
    if super::is_open(Popup::Sheet, cx) {
        return;
    }
    HELD.store(!manual, Ordering::Relaxed);
    super::show(Popup::Sheet, options(manual, cx), cx, move |window, cx| {
        cx.new(|cx| {
            let sub = manual.then(|| {
                super::close_on_blur(Popup::Sheet, window, cx);
                super::intercept(window, cx)
            });
            Sheet {
                auto: !manual,
                _sub: sub,
            }
        })
    });
}

pub fn toggle(cx: &mut App) {
    if super::is_open(Popup::Sheet, cx) {
        hide(cx);
    } else {
        show(true, cx);
    }
}

pub fn hide(cx: &mut App) {
    super::close(Popup::Sheet, cx);
}

/// Hyper released: close the sheet if holding Hyper opened it, also when
/// its window is still on the way.
pub fn hide_auto(cx: &mut App) {
    if HELD.swap(false, Ordering::Relaxed) {
        hide(cx);
    }
}
