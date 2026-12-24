//! The mouse ring: chosen actions in a circle around the pointer. Holding
//! the ring button shows it without taking the focus (the input thread
//! follows the pointer and says which slice it is in); the `ring.open`
//! command shows the same ring as a popup for clicks, arrows and numbers.

use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::ring::position;

use super::{Anchor, Nav, Navigable, Popup};
use crate::win::app::{self, Keywright};

const SIZE: f32 = 392.;
/// Distance from the middle to the centre of an action.
const RADIUS: f32 = 142.;
const ITEM: (f32, f32) = (98., 72.);

pub struct Ring {
    /// Shown while the button is held: the input thread picks.
    held: bool,
    selected: Option<usize>,
    _sub: Option<Subscription>,
}

fn items(cx: &App) -> Vec<(String, String)> {
    let st = cx.global::<Keywright>();
    st.settings
        .ring
        .items
        .iter()
        .map(|id| (id.clone(), st.action_label(id)))
        .collect()
}

fn run(i: usize, cx: &mut App) {
    let Some((action, _)) = items(cx).into_iter().nth(i) else {
        return;
    };
    cx.defer(move |cx| app::run_from_popup(Popup::Ring, action, cx));
}

impl Navigable for Ring {
    fn nav(&mut self, nav: Nav, _: &mut Window, cx: &mut Context<Self>) -> bool {
        let n = items(cx).len().max(1);
        match nav {
            Nav::Down | Nav::Tab { shift: false } => {
                self.selected = Some(self.selected.map_or(0, |s| (s + 1) % n));
            }
            Nav::Up | Nav::Tab { shift: true } => {
                self.selected = Some(self.selected.map_or(n - 1, |s| (s + n - 1) % n));
            }
            Nav::Digit(d) if (1..=n).contains(&d) => run(d - 1, cx),
            Nav::Enter { .. } => {
                if let Some(s) = self.selected {
                    run(s, cx);
                }
            }
            Nav::Escape => cx.defer(|cx| super::close(Popup::Ring, cx)),
            _ => return false,
        }
        cx.notify();
        true
    }
}

impl Render for Ring {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let st = cx.global::<Keywright>();
        let active = if self.held {
            st.ring_hover
        } else {
            self.selected
        };
        let idle = if self.held {
            st.tr("Release here to cancel", "Solte aqui para cancelar")
        } else {
            st.tr("Click or press a number", "Clique ou aperte um número")
        };
        let list = items(cx);
        let n = list.len();
        let held = self.held;
        let middle = active
            .and_then(|i| list.get(i))
            .map_or_else(|| idle.to_string(), |(_, l)| l.clone());
        let c = SIZE / 2.;
        div()
            .relative()
            .size_full()
            .child(
                // The middle: what will run.
                div()
                    .absolute()
                    .left(px(c - 64.))
                    .top(px(c - 40.))
                    .w(px(128.))
                    .h(px(80.))
                    .p_2()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(px(16.))
                    .bg(t.popover.opacity(0.96))
                    .border_1()
                    .border_color(t.border)
                    .text_xs()
                    .text_center()
                    .when(active.is_none(), |d| d.text_color(t.muted_foreground))
                    .when(active.is_some(), |d| {
                        d.text_color(t.foreground).font_weight(FontWeight::SEMIBOLD)
                    })
                    .child(middle),
            )
            .children(list.into_iter().enumerate().map(|(i, (id, label))| {
                let (dx, dy) = position(i, n, RADIUS);
                let on = active == Some(i);
                let text = if held {
                    label.clone()
                } else {
                    format!("{} {label}", i + 1)
                };
                v_flex()
                    .id(("ring", i))
                    .role(Role::Button)
                    .aria_label(label)
                    .absolute()
                    .left(px(c + dx - ITEM.0 / 2.))
                    .top(px(c + dy - ITEM.1 / 2.))
                    .w(px(ITEM.0))
                    .h(px(ITEM.1))
                    .px_1()
                    .gap_1()
                    .items_center()
                    .justify_center()
                    .rounded(px(10.))
                    .border_1()
                    .cursor_pointer()
                    .when(on, |d| {
                        d.bg(t.primary)
                            .border_color(t.primary)
                            .text_color(t.primary_foreground)
                    })
                    .when(!on, |d| {
                        d.bg(t.popover.opacity(0.96))
                            .border_color(t.border)
                            .text_color(t.foreground)
                    })
                    .child(super::palette::action_icon(&id).text_color(if on {
                        t.primary_foreground
                    } else {
                        t.primary
                    }))
                    .child(
                        div()
                            .w_full()
                            .whitespace_normal()
                            .line_clamp(2)
                            .text_center()
                            .text_xs()
                            .line_height(relative(1.2))
                            .child(text),
                    )
                    .when(!held, |d| {
                        d.on_hover(cx.listener(move |this: &mut Ring, over: &bool, _, cx| {
                            if *over {
                                this.selected = Some(i);
                            } else if this.selected == Some(i) {
                                this.selected = None;
                            }
                            cx.notify();
                        }))
                        .on_click(move |_, _, cx| run(i, cx))
                    })
            }))
    }
}

/// A transparent window with its middle at a screen point.
fn options(x: f32, y: f32, held: bool, cx: &App) -> WindowOptions {
    let mut o = super::popup_options(SIZE, SIZE, cx);
    o.focus = !held;
    o.window_background = WindowBackgroundAppearance::Transparent;
    if let Some((_, _, scale, work)) = super::anchor_point(Anchor::Mouse) {
        let s = scale.max(0.5);
        let (mut left, mut top) = (x / s - SIZE / 2., y / s - SIZE / 2.);
        if !held {
            // Every action must be clickable. While holding, the ring stays
            // around the pointer, because the direction is what counts.
            let (wx, wy) = (work.x as f32 / s, work.y as f32 / s);
            let (ww, wh) = (work.w as f32 / s, work.h as f32 / s);
            left = left.min(wx + ww - SIZE).max(wx);
            top = top.min(wy + wh - SIZE).max(wy);
        }
        o.window_bounds = Some(WindowBounds::Windowed(Bounds {
            origin: point(px(left), px(top)),
            size: size(px(SIZE), px(SIZE)),
        }));
    }
    o
}

/// The ring button is being held at this screen point.
pub fn show_held(x: i32, y: i32, cx: &mut App) {
    super::close_transient(cx);
    let o = options(x as f32, y as f32, true, cx);
    super::show(Popup::RingHeld, o, cx, |_, cx| {
        cx.new(|_| Ring {
            held: true,
            selected: None,
            _sub: None,
        })
    });
}

pub fn toggle(cx: &mut App) {
    let (x, y) = super::anchor_point(Anchor::Mouse).map_or((0., 0.), |(x, y, ..)| (x, y));
    let o = options(x, y, false, cx);
    super::toggle(Popup::Ring, o, cx, |window, cx| {
        cx.new(|cx| {
            super::close_on_blur(Popup::Ring, window, cx);
            Ring {
                held: false,
                selected: None,
                _sub: Some(super::intercept(window, cx)),
            }
        })
    });
}
