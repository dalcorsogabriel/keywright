//! What lies behind the content of a window: the material, the drawing
//! (aurora, horizon, grid) and the light that follows the mouse. The content
//! is a cached view, so moving the light repaints the light and nothing else.

use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;

use super::Popup;
use super::theme::{self, Look, hex};

/// How the backdrop of a window is painted.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A window with a title bar: material, drawing and light.
    Window,
    /// A popup: material and light.
    Popup,
    /// A shape of its own on a transparent window.
    Bare,
}

impl Kind {
    pub fn of(p: Popup) -> Kind {
        match p {
            Popup::Settings | Popup::Network | Popup::Shelf => Kind::Window,
            Popup::Osd | Popup::Pill | Popup::Ring | Popup::RingHeld => Kind::Bare,
            _ => Kind::Popup,
        }
    }
}

pub struct Backdrop {
    kind: Kind,
    view: AnyView,
    light: Entity<Light>,
}

impl Backdrop {
    pub fn new(kind: Kind, view: AnyView, cx: &mut App) -> Self {
        Backdrop {
            kind,
            view,
            light: cx.new(|_| Light(None)),
        }
    }
}

impl Render for Backdrop {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = self
            .view
            .clone()
            .cached(StyleRefinement::default().size_full());
        let base = div().id("backdrop").relative().size_full();
        if self.kind == Kind::Bare {
            return base.child(content).into_any_element();
        }
        let l = theme::look(cx);
        let bg = match self.kind {
            Kind::Popup => l.popup(),
            _ => l.window(),
        };
        let drawing = (self.kind == Kind::Window && l.cfg.pattern != "none").then(|| drawing(l));
        let follows = l.cfg.pointer_light;
        base.bg(bg)
            .overflow_hidden()
            .children(drawing)
            .when(follows, |d| {
                let (light, gone) = (self.light.clone(), self.light.clone());
                d.child(self.light.clone())
                    .on_mouse_move(move |e, _, cx| {
                        light.update(cx, |l, cx| {
                            l.0 = Some(e.position);
                            cx.notify();
                        });
                    })
                    .on_hover(move |over, _, cx| {
                        if !*over {
                            gone.update(cx, |l, cx| {
                                l.0 = None;
                                cx.notify();
                            });
                        }
                    })
            })
            .child(div().absolute().inset_0().child(content))
            .into_any_element()
    }
}

/// The light under the pointer.
struct Light(Option<Point<Pixels>>);

impl Render for Light {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let l = theme::look(cx);
        let color = l.accent().opacity(if l.c.dark { 0.42 } else { 0.30 });
        let at = self.0;
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if let Some(at) = at {
                    blob(at, px(75.), color, window);
                }
            },
        )
        .absolute()
        .inset_0()
    }
}

/// A round glow: a small square, blurred as far as it is wide.
fn blob(center: Point<Pixels>, radius: Pixels, color: Hsla, window: &mut Window) {
    let half = radius * 0.75;
    let bounds = Bounds::new(
        point(center.x - half, center.y - half),
        size(half * 2., half * 2.),
    );
    let glow = BoxShadow::new(px(0.), px(0.), color).blur_radius(radius);
    window.paint_drop_shadows(bounds, Corners::all(half), &[glow]);
}

fn drawing(l: &Look) -> impl IntoElement + use<> {
    let strength = f32::from(l.cfg.strength) / 100. * if l.c.dark { 1. } else { 0.7 };
    let (a, b, c) = (hex(l.c.accent), hex(l.c.second), hex(l.c.third));
    let line = hex(l.c.text).opacity(0.16 * strength);
    let pattern = l.cfg.pattern.clone();
    canvas(
        |_, _, _| (),
        move |area, (), window, _| {
            let (w, h) = (area.size.width, area.size.height);
            let at = |x: f32, y: f32| point(area.left() + w * x, area.top() + h * y);
            let r = w.min(h * 1.6);
            match pattern.as_str() {
                "aurora" => {
                    blob(at(0.04, 0.04), r * 0.24, a.opacity(0.62 * strength), window);
                    blob(at(1.0, 0.98), r * 0.28, b.opacity(0.62 * strength), window);
                    blob(at(0.72, 0.02), r * 0.17, c.opacity(0.40 * strength), window);
                }
                "horizon" => {
                    let low = Bounds::new(at(0., 0.45), size(w, h * 0.55));
                    window.paint_quad(fill(
                        low,
                        linear_gradient(
                            0.,
                            linear_color_stop(a.opacity(0.55 * strength), 0.),
                            linear_color_stop(a.opacity(0.), 1.),
                        ),
                    ));
                }
                "grid" => {
                    let step = px(28.);
                    let mut x = area.left() + step;
                    while x < area.right() {
                        window.paint_quad(fill(
                            Bounds::new(point(x, area.top()), size(px(1.), h)),
                            line,
                        ));
                        x += step;
                    }
                    let mut y = area.top() + step;
                    while y < area.bottom() {
                        window.paint_quad(fill(
                            Bounds::new(point(area.left(), y), size(w, px(1.))),
                            line,
                        ));
                        y += step;
                    }
                }
                _ => {}
            }
        },
    )
    .absolute()
    .inset_0()
}

/// A glow around the element this is a child of. GPUI paints a shadow also
/// behind its own element, where a translucent one would show it, so this is
/// made of thin rings that all stay outside. `edge` is the width of the
/// element's border.
pub fn glow(radius: Pixels, edge: Pixels, reach: f32, color: Hsla) -> impl IntoElement + use<> {
    const STEP: f32 = 2.;
    canvas(
        |_, _, _| (),
        move |b, (), window, _| {
            let n = (reach / STEP).ceil() as i32;
            for i in 0..n {
                let far = (i as f32 + 0.5) / n as f32;
                let out = edge + px((i + 1) as f32 * STEP);
                window.paint_quad(quad(
                    b.dilate(out),
                    Corners::all(radius + out - edge),
                    transparent_black(),
                    px(STEP),
                    color.opacity((1. - far) * (1. - far)),
                    BorderStyle::Solid,
                ));
            }
        },
    )
    .absolute()
    .inset_0()
}

/// How new content comes in: up into its place while it appears. `order`
/// staggers the blocks of a page.
pub fn enter<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    element: E,
    order: usize,
    cx: &App,
) -> AnyElement {
    let (time, rise, wait) = match theme::look(cx).cfg.motion.as_str() {
        "fluid" => (280, 14., 40),
        "subtle" => (140, 4., 0),
        _ => return element.into_any_element(),
    };
    let wait = wait * order.min(6) as u64;
    let whole = time + wait;
    element
        .with_animation(
            id,
            Animation::new(Duration::from_millis(whole)),
            move |e, t| {
                let t = ((t * whole as f32 - wait as f32) / time as f32).clamp(0., 1.);
                let t = 1. - (1. - t).powi(4);
                e.opacity(t).relative().top(px(rise * (1. - t)))
            },
        )
        .into_any_element()
}

/// How a notice arrives: from the edge of the screen it lives at.
pub fn drop_in<E: IntoElement + Styled + 'static>(
    id: impl Into<ElementId>,
    element: E,
    cx: &App,
) -> AnyElement {
    let l = theme::look(cx);
    let (time, way) = match l.cfg.motion.as_str() {
        "fluid" => (220, 16.),
        "subtle" => (120, 5.),
        _ => return element.into_any_element(),
    };
    let way = if l.cfg.notices == "top" { -way } else { way };
    element
        .with_animation(
            id,
            Animation::new(Duration::from_millis(time)),
            move |e, t| {
                let t = 1. - (1. - t).powi(4);
                e.opacity(t).relative().top(px(way * (1. - t)))
            },
        )
        .into_any_element()
}
