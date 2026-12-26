//! The mouse ring: chosen actions in a circle around the pointer. Holding
//! the ring button shows it without taking the focus (the input thread
//! follows the pointer and says which slice it is in); the `ring.open`
//! command shows the same ring as a popup for clicks, arrows and numbers.

use std::time::Duration;

use gpui_kit::component::{ActiveTheme as _, Sizable as _};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::ring::position;

use super::backdrop::glow;
use super::theme::{self, hex};
use super::{Anchor, Nav, Navigable, Popup};
use crate::win::app::{self, Keywright};

const SIZE: f32 = 372.;
/// Distance from the middle to the centre of a bubble.
const RADIUS: f32 = 132.;
const BUBBLE: f32 = 60.;
/// The bubble under the pointer.
const CHOSEN: f32 = 72.;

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
        let l = theme::look(cx);
        let surface = hex(l.c.card);
        let edge = l.edge();
        let motion = l.cfg.motion.clone();
        let bubble = |i: usize, id: &str, label: &str| {
            let (dx, dy) = position(i, n, RADIUS);
            let on = active == Some(i);
            let size = if on { CHOSEN } else { BUBBLE };
            let ink = if on {
                hex(l.c.on_accent)
            } else {
                l.accent_text()
            };
            // Apps, macros and snippets of the user would all look alike.
            let own = matches!(
                keywright_core::actions::split(id).0,
                "launch" | "macro.play" | "snippet.insert"
            );
            let inside = if own {
                div()
                    .text_size(px(18.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(ink)
                    .child(initials(id, label))
                    .into_any_element()
            } else {
                super::palette::action_icon(id)
                    .with_size(px(if on { 28. } else { 24. }))
                    .text_color(ink)
                    .into_any_element()
            };
            let shape = div()
                .id(("ring", i))
                .role(Role::Button)
                .aria_label(label.to_string())
                .absolute()
                .size(px(size))
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .border_1()
                .cursor_pointer()
                .map(|d| {
                    if on {
                        d.bg(l.gradient())
                            .border_color(transparent_black())
                            .child(glow(px(size / 2.), px(1.), 14., l.accent().opacity(0.40)))
                    } else {
                        d.bg(surface).border_color(edge).child(glow(
                            px(size / 2.),
                            px(1.),
                            8.,
                            black().opacity(0.20),
                        ))
                    }
                })
                .child(inside)
                .when(!held, |d| {
                    d.child(
                        div()
                            .absolute()
                            .top(px(-2.))
                            .left(px(-2.))
                            .size(px(20.))
                            .rounded_full()
                            .bg(surface)
                            .border_1()
                            .border_color(edge)
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xs()
                            .text_color(t.muted_foreground)
                            .child((i + 1).to_string()),
                    )
                    .on_hover(cx.listener(move |this: &mut Ring, over: &bool, _, cx| {
                        if *over {
                            this.selected = Some(i);
                        } else if this.selected == Some(i) {
                            this.selected = None;
                        }
                        cx.notify();
                    }))
                    .on_click(move |_, _, cx| run(i, cx))
                });
            let at = move |d: Stateful<Div>, share: f32| {
                d.left(px(c + dx * share - size / 2.))
                    .top(px(c + dy * share - size / 2.))
            };
            // They come out of the pointer.
            let time = match motion.as_str() {
                "fluid" => 190,
                "subtle" => 90,
                _ => return at(shape, 1.).into_any_element(),
            };
            shape
                .with_animation(
                    ("ring-in", i),
                    Animation::new(Duration::from_millis(time)),
                    move |d, t| {
                        let t = 1. - (1. - t).powi(3);
                        at(d, 0.55 + 0.45 * t).opacity(t)
                    },
                )
                .into_any_element()
        };
        let bubbles: Vec<AnyElement> = list
            .iter()
            .enumerate()
            .map(|(i, (id, label))| bubble(i, id, label))
            .collect();
        div()
            .relative()
            .size_full()
            .child(
                // The middle: what will run.
                div()
                    .absolute()
                    .left(px(c - 68.))
                    .top(px(c - 34.))
                    .w(px(136.))
                    .h(px(68.))
                    .px_3()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded(l.radius())
                    .bg(surface)
                    .border_1()
                    .border_color(edge)
                    .child(glow(l.radius(), px(1.), 8., black().opacity(0.20)))
                    .text_center()
                    .line_height(relative(1.25))
                    .map(|d| {
                        if active.is_some() {
                            d.text_sm()
                                .text_color(t.foreground)
                                .font_weight(FontWeight::SEMIBOLD)
                        } else {
                            d.text_xs().text_color(t.muted_foreground)
                        }
                    })
                    .child(div().w_full().line_clamp(3).child(middle)),
            )
            .children(bubbles)
    }
}

/// Two letters for something the user named: "Open Brave" → "Br", "Visual
/// Studio" → "VS", ":date" → "da".
fn initials(id: &str, label: &str) -> String {
    let name = match keywright_core::actions::split(id) {
        ("launch", _) => label.split_once(' ').map_or(label, |(_, name)| name),
        (_, Some(name)) => name,
        _ => label,
    };
    let mut words = name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty());
    let first = words.next().unwrap_or("?");
    match words.next() {
        Some(second) => first
            .chars()
            .take(1)
            .chain(second.chars().take(1))
            .collect::<String>()
            .to_uppercase(),
        None => first.chars().take(2).collect(),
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

#[cfg(test)]
mod tests {
    use super::initials;

    #[test]
    fn a_bubble_shows_the_name_not_the_verb() {
        assert_eq!(initials("launch:brave", "Abrir Brave"), "Br");
        assert_eq!(initials("launch:vs", "Open Visual Studio"), "VS");
        assert_eq!(initials("macro.play:login", "Tocar macro “login”"), "lo");
        assert_eq!(
            initials("snippet.insert::date", "Insert snippet :date"),
            "da"
        );
    }
}
