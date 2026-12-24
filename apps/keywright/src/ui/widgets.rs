//! Small building blocks shared by the windows: setting rows that never cut
//! their text (they stack when the window is narrow), key chips, cards,
//! steppers and choice menus. Explanations wait behind an ⓘ next to the
//! name they explain (D-046), unless the settings ask for them in the open.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::{Scrollbar, ScrollbarHandle};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::assets::Lucide;
use super::theme::Hue;

/// The icon of a part of the app: white on its own colour.
pub fn chip(icon: Lucide, hue: Hue, size: f32) -> Div {
    div()
        .size(px(size))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded(px(size * 0.3))
        .bg(hue.color())
        .child(
            Icon::new(icon)
                .with_size(px(size * 0.56))
                .text_color(white()),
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
    } else {
        line.child(why(title, desc, cx))
    }
}

/// Renders "Hyper + Shift + V" as key caps; a " · app.exe" suffix (a
/// shortcut limited to one app) is shown as plain text after them.
pub fn keys(label: &str, cx: &App) -> Div {
    let t = cx.theme();
    let (label, app) = label.split_once(" · ").unwrap_or((label, ""));
    h_flex()
        .gap_1()
        .flex_shrink_0()
        .items_center()
        .children(label.split(" + ").map(|k| {
            div()
                .px_1p5()
                .py_0p5()
                .min_w(px(22.))
                .flex()
                .justify_center()
                .rounded(px(5.))
                .border_1()
                .border_b_2()
                .border_color(t.border)
                .bg(t.secondary)
                .text_xs()
                .font_weight(FontWeight::MEDIUM)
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
    let t = cx.theme();
    v_flex()
        .w_full()
        .rounded(px(12.))
        .border_1()
        .border_color(t.border)
        .bg(t.background.opacity(0.92))
        .overflow_hidden()
}

/// The heading above a card.
pub fn group(title: &str, desc: Option<&str>, cx: &App) -> Div {
    named(
        div().text_sm().font_weight(FontWeight::SEMIBOLD),
        title,
        desc.unwrap_or_default(),
        cx,
    )
    .w_full()
    .px_1()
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
pub fn row(title: &str, desc: &str, control: impl RowControl, narrow: bool, cx: &App) -> Div {
    let text = named(div().text_sm(), title, desc, cx);
    line(text, control.named(title), narrow, cx)
}

/// A [`row`] whose second line is information, not an explanation: always
/// shown.
pub fn fact(title: &str, value: &str, control: impl RowControl, narrow: bool, cx: &App) -> Div {
    let text = v_flex()
        .gap_0p5()
        .child(div().text_sm().whitespace_normal().child(title.to_string()))
        .when(!value.is_empty(), |d| d.child(muted(value.to_string(), cx)));
    line(text, control.named(title), narrow, cx)
}

fn line(text: Div, control: impl RowControl, narrow: bool, cx: &App) -> Div {
    let text = text.flex_1().min_w_0();
    let base = div()
        .w_full()
        .px_4()
        .py_2p5()
        .border_b_1()
        .border_color(cx.theme().border.opacity(0.7));
    if narrow {
        base.flex()
            .flex_col()
            .gap_2()
            .child(text)
            .child(h_flex().flex_wrap().gap_2().child(control))
    } else {
        base.flex()
            .flex_row()
            .items_center()
            .min_h(px(46.))
            .gap_4()
            .child(text)
            .child(div().flex_shrink_0().child(control))
    }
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
        .rounded(px(10.))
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
        .rounded(px(10.))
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
                .rounded(px(8.))
                .text_sm()
                .cursor_pointer()
                .when(active, |d| {
                    d.bg(t.background)
                        .shadow_sm()
                        .font_weight(FontWeight::MEDIUM)
                })
                .when(!active, |d| {
                    d.text_color(t.muted_foreground)
                        .hover(|d| d.text_color(t.foreground))
                })
                .when_some(*icon, |d, icon| {
                    d.child(
                        Icon::new(icon)
                            .small()
                            .when(active, |i| i.text_color(t.primary)),
                    )
                })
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

/// The logo: a blue keycap with a white K, as in the app icon.
pub fn logo(size: f32) -> Div {
    use keywright_core::icon::KEY;
    let color = |(r, g, b): (u8, u8, u8)| rgb(u32::from_be_bytes([0, r, g, b]));
    div()
        .size(px(size))
        .flex_shrink_0()
        .rounded(px(size * 0.24))
        .bg(color(KEY.1))
        .child(
            div()
                .w_full()
                .h(px((size * 0.87).round()))
                .rounded(px(size * 0.24))
                .bg(color(KEY.0))
                .flex()
                .items_center()
                .justify_center()
                .text_color(white())
                .font_weight(FontWeight::BOLD)
                .text_size(px(size * 0.58))
                .child("K"),
        )
}
