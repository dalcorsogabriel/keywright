//! What lies behind the content of a window: the material, the drawing
//! (aurora, horizon, grid) and the light that follows the mouse. The content
//! is a cached view, so moving the light repaints the light and nothing else.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::glow;

use super::Popup;
use super::theme::{self, hex};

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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // Only the light moves with the pointer, so the content is reused.
        // Not for a screen reader: GPUI leaves the names of a reused view
        // out, and the window would look empty to it.
        let content = if window.is_a11y_active() {
            self.view.clone().into_any_element()
        } else {
            self.view
                .clone()
                .cached(StyleRefinement::default().size_full())
                .into_any_element()
        };
        let base = div().id("backdrop").relative().size_full();
        if self.kind == Kind::Bare {
            return base.child(content).into_any_element();
        }
        let l = theme::look(cx);
        let bg = match self.kind {
            Kind::Popup => l.popup(),
            _ => l.window(),
        };
        let drawing = (self.kind == Kind::Window && l.cfg.pattern != "none").then(|| drawing(cx));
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
        const REACH: Pixels = px(260.);
        let light = cx.global::<Lights>().pointer.clone();
        let at = self.0;
        canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                if let Some(at) = at {
                    let area = Bounds::centered_at(at, size(REACH * 2., REACH * 2.));
                    show(light, area, window);
                }
            },
        )
        .absolute()
        .inset_0()
    }
}

/// The soft lights of the look as small pictures, stretched when painted.
struct Lights {
    /// What they were made from.
    key: (u32, u32, u32, u8, bool),
    aurora: Arc<RenderImage>,
    pointer: Arc<RenderImage>,
}

impl Global for Lights {}

/// Draws the lights again in the colours of the look.
pub fn relight(cx: &mut App) {
    let l = theme::look(cx);
    let dark = l.c.dark;
    let key = (l.c.accent, l.c.second, l.c.third, l.cfg.strength, dark);
    if cx.try_global::<Lights>().is_some_and(|l| l.key == key) {
        return;
    }
    let strength = f32::from(l.cfg.strength) / 100. * if dark { 1. } else { 0.8 };
    let light = |at, reach, colour, strength| glow::Light {
        at,
        reach,
        colour,
        strength,
    };
    // Wider than 512 pixels on purpose: GPUI gives such a picture a texture of
    // its own size, and any smaller one a shared texture of 4 MB per window.
    let aurora = picture(
        (516, 72),
        &[
            light((0.04, 0.), (0.55, 0.60), l.c.accent, 0.60 * strength),
            light((1., 1.), (0.60, 0.65), l.c.second, 0.62 * strength),
            light((0.72, 0.06), (0.40, 0.45), l.c.third, 0.34 * strength),
        ],
    );
    let pointer = picture(
        (516, 64),
        &[light(
            (0.5, 0.5),
            (0.5, 0.5),
            l.c.accent,
            if dark { 0.26 } else { 0.18 },
        )],
    );
    let old = cx
        .try_global::<Lights>()
        .map(|l| (l.aurora.clone(), l.pointer.clone()));
    cx.set_global(Lights {
        key,
        aurora,
        pointer,
    });
    // The graphics memory of the ones before.
    if let Some((a, p)) = old {
        cx.drop_image(a, None);
        cx.drop_image(p, None);
    }
}

fn picture((w, h): (u32, u32), lights: &[glow::Light]) -> Arc<RenderImage> {
    let pixels = image::RgbaImage::from_raw(w, h, glow::picture(w, h, lights)).unwrap_or_default();
    Arc::new(RenderImage::new(vec![image::Frame::new(pixels)]))
}

fn show(light: Arc<RenderImage>, area: Bounds<Pixels>, window: &mut Window) {
    let _ = window.paint_image(area, area, Corners::default(), light, 0, false);
}

fn drawing(cx: &App) -> impl IntoElement + use<> {
    let l = theme::look(cx);
    let strength = f32::from(l.cfg.strength) / 100. * if l.c.dark { 1. } else { 0.7 };
    let a = hex(l.c.accent);
    let line = hex(l.c.text).opacity(0.16 * strength);
    let pattern = l.cfg.pattern.clone();
    let aurora = cx.global::<Lights>().aurora.clone();
    canvas(
        |_, _, _| (),
        move |area, (), window, _| {
            let (w, h) = (area.size.width, area.size.height);
            match pattern.as_str() {
                "aurora" => show(aurora, area, window),
                "horizon" => {
                    let low =
                        Bounds::new(point(area.left(), area.top() + h * 0.45), size(w, h * 0.55));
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

/// The light on the top edge of the card this is a child of. As a shadow of
/// the card itself, every pixel of the card would be worked out for one line.
pub fn shine(radius: Pixels, cx: &App) -> impl IntoElement + use<> {
    const EDGE: Pixels = px(1.);
    let light = theme::look(cx).shine();
    canvas(
        |_, _, _| (),
        move |b, (), window, _| {
            let card = b.dilate(EDGE);
            let top = Bounds::new(card.origin, size(card.size.width, radius + EDGE * 2.));
            window.with_content_mask(Some(ContentMask { bounds: top }), |window| {
                window.paint_inset_shadows(card, Corners::all(radius), &[light]);
            });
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
