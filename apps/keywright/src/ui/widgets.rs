//! Small building blocks shared by the windows: setting rows that never cut
//! their text (they stack when the window is narrow), key chips, cards,
//! steppers and choice menus. Explanations wait behind an ⓘ next to the
//! name they explain (D-046), unless the settings ask for them in the open
//! or the panel beside the page shows them ([`super::hints`]).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::{Scrollbar, ScrollbarHandle};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::assets::Lucide;
use super::backdrop::{glow, shine};
use super::hints;
use super::theme::{self, Hue};

/// The icon of a part of the app, in the colour of that part.
pub fn chip(icon: Lucide, hue: Hue, size: f32) -> Chip {
    Chip {
        icon,
        hue,
        size,
        on: false,
    }
}

#[derive(IntoElement)]
pub struct Chip {
    icon: Lucide,
    hue: Hue,
    size: f32,
    on: bool,
}

impl Chip {
    /// It lies on something [`chosen`], which may have the colour of the
    /// icon.
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
}

impl RenderOnce for Chip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let l = theme::look(cx);
        let style = l.cfg.icons.as_str();
        // Rounder looks have rounder icons.
        let round = (f32::from(l.radius()) / 18.).min(1.2) * 0.32;
        let full = self.on && l.cfg.selected == "full";
        let color = match style {
            _ if full => theme::hex(l.c.on_accent),
            "solid" => self.hue.on_fill(cx),
            _ => self.hue.icon(cx),
        };
        let share = if style == "line" { 0.72 } else { 0.58 };
        div()
            .size(px(self.size))
            .flex_shrink_0()
            .flex()
            .items_center()
            .justify_center()
            .rounded(px(self.size * round))
            .when(style == "solid" && !full, |d| d.bg(self.hue.fill(cx)))
            .when(style == "soft" && !full, |d| {
                d.bg(self
                    .hue
                    .fill(cx)
                    .opacity(if l.c.dark { 0.20 } else { 0.15 }))
            })
            .child(
                Icon::new(self.icon)
                    .with_size(px(self.size * share))
                    .text_color(color),
            )
    }
}

/// Marks the chosen one of several: lit, soft or full, as the look says.
pub fn chosen<E: Styled + ParentElement>(e: E, cx: &App) -> E {
    let l = theme::look(cx);
    let radius = l.small_radius();
    let e = e.relative().rounded(radius).border_1();
    match l.cfg.selected.as_str() {
        "full" => e
            .bg(l.gradient())
            .border_color(transparent_black())
            .text_color(theme::hex(l.c.on_accent)),
        "soft" => e
            .bg(l.soft_accent())
            .border_color(transparent_black())
            .text_color(cx.theme().foreground),
        _ => e
            .bg(l.soft_accent())
            .border_color(l.accent().opacity(0.55))
            .text_color(l.accent_text())
            .child(glow(
                radius,
                px(1.),
                12.,
                l.accent().opacity(if l.c.dark { 0.30 } else { 0.22 }),
            )),
    }
}

/// The room [`chosen`] takes, for the ones that are not.
pub fn not_chosen<E: Styled>(e: E, cx: &App) -> E {
    e.rounded(theme::look(cx).small_radius())
        .border_1()
        .border_color(transparent_black())
}

/// Text on a chosen row that is not its name.
pub fn chosen_muted(cx: &App) -> Hsla {
    let l = theme::look(cx);
    match l.cfg.selected.as_str() {
        "full" => theme::hex(l.c.on_accent).opacity(0.85),
        _ => cx.theme().muted_foreground,
    }
}

/// The title of a page.
pub fn title(text: impl Into<SharedString>, cx: &App) -> Div {
    let l = theme::look(cx);
    let size = f32::from(l.cfg.title_size) * f32::from(l.cfg.text_size) / 100.;
    div()
        .font_family(l.title_font())
        .font_weight(FontWeight::SEMIBOLD)
        .text_size(px(size))
        .line_height(relative(1.2))
        .child(text.into())
}

/// A number worth reading from across the room, with its unit.
pub fn big(value: impl Into<SharedString>, unit: &str, cx: &App) -> Div {
    let l = theme::look(cx);
    h_flex()
        .items_baseline()
        .gap_1()
        .child(
            div()
                .font_family(l.title_font())
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(theme::tabular())
                .text_size(rems(1.95))
                .line_height(relative(1.1))
                .child(value.into()),
        )
        .child(
            div()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child(unit.to_string()),
        )
}

fn explains(cx: &App) -> bool {
    cx.global::<crate::win::app::Keywright>()
        .settings
        .general
        .explain
}

/// An ⓘ that explains what stands next to it.
pub fn why(about: &str, text: &str, cx: &App) -> Stateful<Div> {
    let t = cx.theme();
    let shown: SharedString = text.to_string().into();
    div()
        .id(ElementId::Name(format!("why-{about}").into()))
        .role(Role::Image)
        .aria_label(text.to_string())
        .flex_shrink_0()
        .p_0p5()
        .text_color(t.muted_foreground.opacity(0.75))
        .hover(|d| d.text_color(t.primary))
        .child(Icon::new(Lucide::Info).with_size(px(14.)))
        .tooltip(move |window, cx| {
            let text = shown.clone();
            Tooltip::element(move |_, _| {
                div()
                    .max_w(px(320.))
                    .py_1()
                    .text_xs()
                    .whitespace_normal()
                    .child(text.clone())
            })
            .build(window, cx)
        })
}

/// A name with its explanation, in the open or behind an ⓘ.
fn named(name: Div, title: &str, desc: &str, cx: &App) -> Div {
    let line = h_flex()
        .gap_1()
        .items_center()
        .child(name.min_w_0().whitespace_normal().child(title.to_string()));
    if desc.is_empty() {
        line
    } else if explains(cx) {
        v_flex()
            .gap_0p5()
            .child(line)
            .child(muted(desc.to_string(), cx))
    } else if hints::panel() {
        line
    } else {
        line.child(why(title, desc, cx))
    }
}

/// Renders "Hyper + Shift + V" as key caps; a " · app.exe" suffix (a
/// shortcut limited to one app) is shown as plain text after them.
pub fn keys(label: &str, cx: &App) -> Div {
    let t = cx.theme();
    let l = theme::look(cx);
    let lit = l.lit();
    let radius = px((f32::from(l.radius()) * 0.35).clamp(2., 6.));
    let (label, app) = label.split_once(" · ").unwrap_or((label, ""));
    h_flex()
        .gap_1()
        .flex_shrink_0()
        .items_center()
        .children(label.split(" + ").map(|k| {
            div()
                .relative()
                .px_1p5()
                .py_0p5()
                .min_w(px(22.))
                .flex()
                .justify_center()
                .rounded(radius)
                .border_1()
                .text_xs()
                .line_height(relative(1.25))
                .font_weight(FontWeight::MEDIUM)
                .when(lit, |d| {
                    d.border_color(l.accent().opacity(0.50))
                        .bg(l.accent().opacity(if l.c.dark { 0.15 } else { 0.10 }))
                        .text_color(l.accent_text())
                        .child(glow(
                            radius,
                            px(1.),
                            6.,
                            l.accent().opacity(if l.c.dark { 0.24 } else { 0.16 }),
                        ))
                })
                .when(!lit, |d| {
                    d.border_b_2()
                        .border_color(t.border)
                        .bg(t.secondary)
                        .text_color(t.foreground)
                })
                .child(k.to_string())
        }))
        .when(!app.is_empty(), |d| {
            d.child(
                div()
                    .text_xs()
                    .text_color(t.muted_foreground)
                    .child(format!("· {app}")),
            )
        })
}

/// A rounded surface that groups rows.
pub fn card(cx: &App) -> Div {
    let l = theme::look(cx);
    let bg = l.card();
    let solid = bg.a >= 1.;
    let dark = l.c.dark;
    v_flex()
        .relative()
        .w_full()
        .rounded(l.radius())
        .border_1()
        .border_color(l.edge())
        .bg(bg)
        .child(shine(l.radius(), cx))
        .when(solid, |d| {
            d.shadow(vec![
                BoxShadow::new(
                    px(0.),
                    px(2.),
                    black().opacity(if dark { 0.30 } else { 0.07 }),
                )
                .blur_radius(px(5.)),
            ])
        })
        // A glass card would show a normal shadow through itself.
        .when(!solid, |d| {
            d.child(glow(
                l.radius(),
                px(1.),
                16.,
                black().opacity(if dark { 0.22 } else { 0.07 }),
            ))
        })
}

/// The heading above a card.
pub fn group(title: &str, desc: Option<&str>, cx: &App) -> Div {
    let found = hints::aimed(title);
    let name = div().text_sm().font_weight(FontWeight::SEMIBOLD);
    named(
        name.when(found, |d| d.text_color(theme::look(cx).accent_text())),
        title,
        desc.unwrap_or_default(),
        cx,
    )
    .relative()
    .w_full()
    .px_1()
    .when(found, |d| d.child(hints::marker()))
}

/// A control placed in a [`row`]. Controls that have no visible text of
/// their own (a switch) take the row title as their name for screen readers.
pub trait RowControl: IntoElement {
    fn named(self, _title: &str) -> Self {
        self
    }
}

impl RowControl for Switch {
    fn named(self, title: &str) -> Self {
        self.accessibility_label(title.to_string())
    }
}
impl RowControl for Div {}
impl RowControl for Stateful<Div> {}
impl RowControl for Button {}
impl RowControl for AnyElement {}

/// One setting: its name on the left, the control on the right; stacked
/// when `narrow` so nothing is ever cut. `desc` explains it.
pub fn row(
    title: &str,
    desc: &str,
    control: impl RowControl,
    narrow: bool,
    cx: &App,
) -> Stateful<Div> {
    let text = named(div().text_sm(), title, desc, cx);
    line(title, desc, text, control.named(title), narrow, cx)
}

/// A [`row`] whose second line is information, not an explanation: always
/// shown.
pub fn fact(
    title: &str,
    value: &str,
    control: impl RowControl,
    narrow: bool,
    cx: &App,
) -> Stateful<Div> {
    let text = v_flex()
        .gap_0p5()
        .child(div().text_sm().whitespace_normal().child(title.to_string()))
        .when(!value.is_empty(), |d| d.child(muted(value.to_string(), cx)));
    line(title, "", text, control.named(title), narrow, cx)
}

fn line(
    title: &str,
    desc: &str,
    text: Div,
    control: impl RowControl,
    narrow: bool,
    cx: &App,
) -> Stateful<Div> {
    let text = text.flex_1().min_w_0();
    // Beside a panel the row under the pointer is the one it explains.
    let told = hints::panel();
    let found = hints::aimed(title);
    let on = found || (told && hints::is(title, cx));
    let hint = (told && !desc.is_empty()).then(|| (title.to_string(), desc.to_string()));
    if let Some((title, desc)) = hint.as_ref().filter(|_| found) {
        hints::explain(title, desc);
    }
    let row = div()
        .w_full()
        .px_4()
        .py_2()
        .flex()
        .map(|d| if on { chosen(d, cx) } else { not_chosen(d, cx) });
    let row = if narrow {
        row.flex_col()
            .gap_2()
            .child(text)
            .child(h_flex().flex_wrap().gap_2().child(control))
    } else {
        row.flex_row()
            .items_center()
            .min_h(px(42.))
            .gap_4()
            .child(text)
            .child(
                div()
                    .flex_shrink_0()
                    .text_color(cx.theme().foreground)
                    .child(control),
            )
    };
    div()
        .id(ElementId::Name(format!("row-{title}").into()))
        .relative()
        .w_full()
        .px_1()
        .py_0p5()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.6))
        .child(row)
        .when(found, |d| d.child(hints::marker()))
        .when_some(hint, |d, (title, desc)| {
            d.on_hover(move |over, _, cx| {
                if *over && !hints::aiming() {
                    hints::set(&title, &desc, cx);
                }
            })
        })
}

/// A switch bound to a getter and a setter.
pub fn switch(
    id: impl Into<ElementId>,
    on: bool,
    set: impl Fn(bool, &mut App) + 'static,
) -> Switch {
    Switch::new(id)
        .checked(on)
        .on_click(move |v, _, cx| set(*v, cx))
}

/// Saves a number setting.
type SetNumber = std::rc::Rc<dyn Fn(i64, &mut App)>;

/// State behind a [`stepper`]: the text field and what to do with a value.
pub struct NumberField {
    input: Entity<InputState>,
    set: SetNumber,
    range: (i64, i64),
    shown: i64,
    _sub: Subscription,
}

impl NumberField {
    /// Reads the typed text; a valid number is clamped and saved, anything
    /// else puts the current value back.
    fn commit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let text = self.input.read(cx).value().to_string();
        let digits: String = text
            .trim()
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == '-')
            .collect();
        let value = match digits.parse::<i64>() {
            Ok(v) => v.clamp(self.range.0, self.range.1),
            Err(_) => self.shown,
        };
        self.input
            .update(cx, |s, cx| s.set_value(value.to_string(), window, cx));
        if value != self.shown {
            self.shown = value;
            let set = self.set.clone();
            cx.defer(move |cx| set(value, cx));
        }
    }
}

/// − [value] + with limits. The value can also be typed: Enter or leaving
/// the field saves it, clamped to the limits.
#[allow(clippy::too_many_arguments)]
pub fn stepper(
    id: &'static str,
    value: i64,
    (min, max, step): (i64, i64, i64),
    suffix: &str,
    set: impl Fn(i64, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let set: SetNumber = std::rc::Rc::new(set);
    let field = window.use_keyed_state(SharedString::from(format!("num-{id}")), cx, {
        let set = set.clone();
        move |window, cx| {
            let input = cx.new(|cx| InputState::new(window, cx));
            input.update(cx, |s, cx| s.set_value(value.to_string(), window, cx));
            let sub = cx.subscribe_in(
                &input,
                window,
                |this: &mut NumberField, _, ev, window, cx| {
                    if matches!(ev, InputEvent::PressEnter { .. } | InputEvent::Blur) {
                        this.commit(window, cx);
                    }
                },
            );
            NumberField {
                input,
                set,
                range: (min, max),
                shown: value,
                _sub: sub,
            }
        }
    });
    // Keep the field in step with the setting (changed by −/+, a profile,
    // or the file), unless the user is typing in it.
    let input = field.read(cx).input.clone();
    let typing = input.read(cx).focus_handle(cx).is_focused(window);
    let stale = field.read(cx).shown != value;
    field.update(cx, |f, _| {
        f.set = set.clone();
        f.range = (min, max);
        f.shown = value;
    });
    if stale && !typing {
        input.update(cx, |s, cx| s.set_value(value.to_string(), window, cx));
    }
    let (down, up) = (set.clone(), set);
    let kw = cx.global::<crate::win::app::Keywright>();
    let (less, more) = (kw.tr("Decrease", "Diminuir"), kw.tr("Increase", "Aumentar"));
    let t = cx.theme();
    h_flex()
        .gap_1()
        .items_center()
        .child(
            Button::new((id, 0usize))
                .ghost()
                .small()
                .label("−")
                .accessibility_label(less)
                .disabled(value <= min)
                .on_click(move |_, _, cx| down((value - step).max(min), cx)),
        )
        .child(
            div()
                .w(px(72.))
                .child(Input::new(&input).small().text_center()),
        )
        .when(!suffix.trim().is_empty(), |d| {
            d.child(
                div()
                    .text_sm()
                    .text_color(t.muted_foreground)
                    .child(suffix.trim().to_string()),
            )
        })
        .child(
            Button::new((id, 1usize))
                .ghost()
                .small()
                .label("+")
                .accessibility_label(more)
                .disabled(value >= max)
                .on_click(move |_, _, cx| up((value + step).min(max), cx)),
        )
}

/// What a [`slider`] does with a value: the value, and whether the user let
/// go of the knob.
type Slide = std::rc::Rc<dyn Fn(f32, bool, &mut App)>;

pub struct SlideField {
    state: Entity<SliderState>,
    set: Slide,
    shown: f32,
    _sub: Subscription,
}

/// The state of a slider that lives as long as its window shows it. `set`
/// runs while it moves; a value changed elsewhere moves the knob.
pub fn slide_state(
    id: impl std::fmt::Display,
    value: f32,
    (min, max): (f32, f32),
    set: impl Fn(f32, bool, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Entity<SliderState> {
    let set: Slide = std::rc::Rc::new(set);
    let field = window.use_keyed_state(SharedString::from(format!("slide-{id}")), cx, {
        let set = set.clone();
        move |_, cx| {
            let state = cx.new(|_| {
                SliderState::new()
                    .min(min)
                    .max(max)
                    .step(1.)
                    .default_value(value)
            });
            let sub = cx.subscribe(&state, |this: &mut SlideField, _, ev, cx| {
                let (v, done) = match ev {
                    SliderEvent::Change(v) => (v, false),
                    SliderEvent::Release(v) => (v, true),
                };
                let SliderValue::Single(v) = *v else { return };
                this.shown = v;
                let set = this.set.clone();
                cx.defer(move |cx| set(v, done, cx));
            });
            SlideField {
                state,
                set,
                shown: value,
                _sub: sub,
            }
        }
    });
    let state = field.read(cx).state.clone();
    let stale = (field.read(cx).shown - value).abs() > 0.5;
    field.update(cx, |f, _| {
        f.set = set;
        f.shown = value;
    });
    if stale {
        state.update(cx, |s, cx| s.set_value(value, window, cx));
    }
    state
}

/// A slider with its value next to it. `set` runs while it moves.
pub fn slider(
    id: &'static str,
    value: f32,
    range: (f32, f32),
    suffix: &str,
    set: impl Fn(f32, bool, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let state = slide_state(id, value, range, set, window, cx);
    h_flex()
        .gap_3()
        .items_center()
        .child(div().w(px(150.)).child(Slider::new(&state)))
        .child(
            div()
                .w(px(52.))
                .text_right()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .font_features(theme::tabular())
                .child(format!("{}{suffix}", value.round())),
        )
}

/// A few choices side by side.
pub fn segments(
    id: &'static str,
    list: &[(&'static str, &'static str)],
    now: &str,
    cx: &App,
    pick: impl Fn(&'static str, &mut App) + 'static,
) -> Div {
    let items: Vec<(&'static str, Option<Lucide>, &'static str)> =
        list.iter().map(|(v, l)| (*v, None, *l)).collect();
    let now = list
        .iter()
        .map(|x| x.0)
        .find(|v| *v == now)
        .unwrap_or_default();
    tabs(id, &items, now, cx, move |v, _, cx| pick(v, cx))
}

/// A button showing the current choice; clicking lists the options.
pub fn choice(
    id: impl Into<ElementId>,
    options: Vec<(String, String)>,
    current: &str,
    pick: impl Fn(String, &mut App) + 'static,
) -> AnyElement {
    choice_button(id, options, current, pick, false)
}

/// A [`choice`] that takes the remaining width of a row and cuts a long
/// label with "…" instead of pushing the row's other text onto new lines.
pub fn choice_fill(
    id: impl Into<ElementId>,
    options: Vec<(String, String)>,
    current: &str,
    pick: impl Fn(String, &mut App) + 'static,
) -> AnyElement {
    div()
        .flex_1()
        .min_w_0()
        .child(choice_button(id, options, current, pick, true))
        .into_any_element()
}

fn choice_button(
    id: impl Into<ElementId>,
    options: Vec<(String, String)>,
    current: &str,
    pick: impl Fn(String, &mut App) + 'static,
    full: bool,
) -> AnyElement {
    let label = options
        .iter()
        .find(|(v, _)| v == current)
        .map_or_else(|| current.to_string(), |(_, l)| l.clone());
    let pick = std::rc::Rc::new(pick);
    let current = current.to_string();
    Button::new(id)
        .outline()
        .small()
        .label(label)
        .when(full, |b| b.w_full())
        .dropdown_caret(true)
        .dropdown_menu(move |mut menu, _, _| {
            menu = menu.max_h(px(360.)).scrollable(true);
            for (value, label) in &options {
                let pick = pick.clone();
                let v = value.clone();
                menu = menu.item(
                    PopupMenuItem::new(label.clone())
                        .checked(*value == current)
                        .on_click(move |_, _, cx| pick(v.clone(), cx)),
                );
            }
            menu
        })
        .into_any_element()
}

/// Static choice lists: (value, English, Portuguese).
pub fn options(pt: bool, list: &[(&str, &str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(v, en, p)| (v.to_string(), if pt { p } else { en }.to_string()))
        .collect()
}

pub enum Tone {
    Info,
    Warning,
    Danger,
    Success,
}

/// A coloured note with an icon.
pub fn note(text: &str, tone: Tone, cx: &App) -> Div {
    let t = cx.theme();
    let (color, icon) = match tone {
        Tone::Info => (t.info, Lucide::Info),
        Tone::Warning => (t.warning, Lucide::TriangleAlert),
        Tone::Danger => (t.danger, Lucide::TriangleAlert),
        Tone::Success => (t.success, Lucide::CircleCheck),
    };
    h_flex()
        .w_full()
        .items_start()
        .gap_2()
        .px_3()
        .py_2()
        .rounded(theme::look(cx).small_radius())
        .border_1()
        .border_color(color.opacity(0.30))
        .bg(color.opacity(0.12))
        .child(Icon::new(icon).text_color(color).mt_0p5())
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_xs()
                .whitespace_normal()
                .child(text.to_string()),
        )
}

/// Muted helper text.
pub fn muted(text: impl Into<SharedString>, cx: &App) -> Div {
    div()
        .text_xs()
        .text_color(cx.theme().muted_foreground)
        .whitespace_normal()
        .child(text.into())
}

/// Tabs between the pages of one section, or the tools of one window.
pub fn tabs<T: Copy + PartialEq + 'static>(
    id: &'static str,
    items: &[(T, Option<Lucide>, &'static str)],
    now: T,
    cx: &App,
    pick: impl Fn(T, &mut Window, &mut App) + 'static,
) -> Div {
    let t = cx.theme();
    let pick = std::rc::Rc::new(pick);
    let mut bar = h_flex()
        .flex_wrap()
        .gap_0p5()
        .p_0p5()
        .rounded(theme::look(cx).small_radius() + px(3.))
        .bg(t.secondary);
    for (i, (value, icon, label)) in items.iter().enumerate() {
        let (value, pick) = (*value, pick.clone());
        let active = value == now;
        bar = bar.child(
            h_flex()
                .id((id, i))
                .role(Role::Tab)
                .aria_label(*label)
                .aria_selected(active)
                .gap_1p5()
                .px_3()
                .py_1()
                .text_sm()
                .cursor_pointer()
                .map(|d| {
                    if active {
                        chosen(d, cx).font_weight(FontWeight::MEDIUM)
                    } else {
                        not_chosen(d, cx)
                            .text_color(t.muted_foreground)
                            .hover(|d| d.text_color(t.foreground))
                    }
                })
                .when_some(*icon, |d, icon| d.child(Icon::new(icon).small()))
                .child(*label)
                .on_click(move |_, window, cx| pick(value, window, cx)),
        );
    }
    h_flex().child(bar)
}

/// A scrollbar over the right edge of a list.
pub fn bar<H: ScrollbarHandle + Clone>(id: &'static str, h: &H) -> Div {
    div()
        .absolute()
        .top_0()
        .right_0()
        .bottom_0()
        .w(px(12.))
        .child(Scrollbar::vertical(h).id(id))
}

/// The logo: the keycap of the app icon, in the colours of the look.
pub fn logo(size: f32) -> Logo {
    Logo(size)
}

#[derive(IntoElement)]
pub struct Logo(f32);

impl RenderOnce for Logo {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let l = theme::look(cx);
        let size = self.0;
        div()
            .size(px(size))
            .flex_shrink_0()
            .rounded(px(size * 0.24))
            .bg(theme::hex(keywright_core::color::mix(
                l.c.accent, 0x000000, 0.35,
            )))
            .child(
                div()
                    .w_full()
                    .h(px((size * 0.87).round()))
                    .rounded(px(size * 0.24))
                    .bg(l.gradient())
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_color(theme::hex(l.c.on_accent))
                    .font_weight(FontWeight::BOLD)
                    .text_size(px(size * 0.58))
                    .child("K"),
            )
    }
}
