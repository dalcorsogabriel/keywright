//! The Appearance page: ready-made styles first, then every choice behind
//! them. All of it shows at once, on the page itself.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::color::{self, FROM_WINDOWS};
use keywright_core::look::{
    self, ACCENTS, LookCfg, OwnStyle, PALETTES, PRESETS, colours, parse_hex, text_on, to_hex,
};

use super::{SettingsView, pt, st, tr};
use crate::ui::assets::Lucide;
use crate::ui::theme::{self, hex};
use crate::ui::widgets::{self, Tone, card, group, row};
use crate::win::{app, system};

/// A colour the user can set freely.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Slot {
    Main,
    Second,
}

fn set_look(cx: &mut App, f: impl FnOnce(&mut LookCfg)) {
    app::update_settings(cx, |s| f(&mut s.look));
}

/// While a knob moves the look only shows; letting go keeps it.
fn slide(done: bool, cx: &mut App, f: impl FnOnce(&mut LookCfg)) {
    app::preview_look(cx, f);
    if done {
        app::save_settings(cx);
    }
}

/// A round button that stands for a colour.
fn dot(
    id: (&'static str, usize),
    name: &str,
    on: bool,
    fill: Background,
    cx: &App,
) -> Stateful<Div> {
    let t = cx.theme();
    let tip: SharedString = name.to_string().into();
    div()
        .id(id)
        .role(Role::RadioButton)
        .aria_label(name.to_string())
        .aria_selected(on)
        .flex_shrink_0()
        .p(px(3.))
        .rounded_full()
        .border_2()
        .border_color(if on {
            t.foreground
        } else {
            transparent_black()
        })
        .cursor_pointer()
        .when(!on, |d| d.hover(|d| d.border_color(t.border)))
        .child(
            div()
                .size(px(20.))
                .rounded_full()
                .bg(fill)
                .border_1()
                .border_color(t.foreground.opacity(0.18))
                .flex()
                .items_center()
                .justify_center(),
        )
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(tip.clone()).build(window, cx)
        })
}

/// The app in miniature, in the colours of a style.
fn sample(l: &LookCfg, dark: bool) -> Div {
    let c = colours(l, dark, system::accent_colour());
    let r = f32::from(l.corners) * 0.32;
    let text = hex(c.text);
    let block = |w: f32, h: f32, bg: Hsla| div().w(px(w)).h(px(h)).rounded(px(2.)).bg(bg);
    div()
        .relative()
        .w_full()
        .h(px(66.))
        .rounded(px(8.))
        .overflow_hidden()
        .bg(hex(c.window))
        .when(l.pattern == "aurora", |d| {
            d.bg(linear_gradient(
                120.,
                linear_color_stop(hex(color::mix(c.window, c.accent, 0.42)), 0.),
                linear_color_stop(hex(color::mix(c.window, c.second, 0.30)), 1.),
            ))
        })
        .when(l.pattern == "horizon", |d| {
            d.bg(linear_gradient(
                0.,
                linear_color_stop(hex(color::mix(c.window, c.accent, 0.40)), 0.),
                linear_color_stop(hex(c.window), 1.),
            ))
        })
        .child(
            h_flex()
                .size_full()
                .p_2()
                .gap_1p5()
                .items_start()
                .child(
                    v_flex()
                        .w(px(24.))
                        .h_full()
                        .p_1()
                        .gap_1()
                        .rounded(px(r))
                        .bg(hex(c.card).opacity(0.75))
                        .child(block(16., 4., hex(c.accent)))
                        .child(block(16., 4., text.opacity(0.25)))
                        .child(block(16., 4., text.opacity(0.25))),
                )
                .child(
                    v_flex()
                        .flex_1()
                        .h_full()
                        .p_1p5()
                        .gap_1()
                        .rounded(px(r))
                        .bg(hex(c.card).opacity(0.80))
                        .border_1()
                        .border_color(text.opacity(0.10))
                        .child(block(38., 5., text.opacity(0.75)))
                        .child(block(54., 3., text.opacity(0.30)))
                        .child(div().flex_1())
                        .child(
                            div()
                                .w(px(34.))
                                .h(px(11.))
                                .rounded(px((r * 0.7).min(5.)))
                                .bg(theme::gradient(c.accent, c.second)),
                        ),
                ),
        )
}

/// A style to choose: its picture and its name, with a small menu when it is
/// the user's own.
fn tile(
    id: (&'static str, usize),
    name: &str,
    on: bool,
    picture: Div,
    menu: Option<AnyElement>,
    cx: &App,
) -> Stateful<Div> {
    v_flex()
        .id(id)
        .role(Role::RadioButton)
        .aria_label(name.to_string())
        .aria_selected(on)
        .flex_1()
        .min_w_0()
        .p_1p5()
        .gap_1p5()
        .cursor_pointer()
        .map(|d| {
            if on {
                widgets::chosen(d, cx).font_weight(FontWeight::SEMIBOLD)
            } else {
                widgets::not_chosen(d, cx).hover(|d| d.bg(cx.theme().list_hover))
            }
        })
        .child(picture)
        .child(
            h_flex()
                .px_1()
                .h(px(22.))
                .gap_1()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .truncate()
                        .child(name.to_string()),
                )
                .children(menu.map(|m| {
                    // The menu is not a click on the style.
                    div()
                        .id(("style-menu", id.1))
                        .occlude()
                        .flex_shrink_0()
                        .on_click(|_, _, cx| cx.stop_propagation())
                        .child(m)
                })),
        )
}

/// What can be done with a style of the user.
fn style_menu(menu: PopupMenu, name: &str, view: WeakEntity<SettingsView>, cx: &App) -> PopupMenu {
    let p = pt(cx);
    let own = |name: &str| {
        let name = name.to_string();
        move |s: &mut keywright_core::settings::Settings, f: &dyn Fn(&mut OwnStyle)| {
            if let Some(x) = s.styles.iter_mut().find(|x| x.name == name) {
                f(x);
            }
        }
    };
    let update = own(name);
    let (rename, copy, delete) = (name.to_string(), name.to_string(), name.to_string());
    menu.item(
        PopupMenuItem::new(tr(
            p,
            "Update with what is set now",
            "Atualizar com o que está agora",
        ))
        .icon(Lucide::RefreshCw)
        .on_click(move |_, _, cx| {
            app::update_settings(cx, |s| {
                let code = s.look.code(&s.general.theme);
                update(s, &|x| x.code = code.clone());
            })
        }),
    )
    .item(
        PopupMenuItem::new(tr(p, "Change the name", "Mudar o nome"))
            .icon(Lucide::Pencil)
            .on_click(move |_, window, cx| {
                let _ = view.update(cx, |this, cx| this.name_style(&rename, window, cx));
            }),
    )
    .item(
        PopupMenuItem::new(tr(p, "Copy to share", "Copiar para compartilhar"))
            .icon(Lucide::Copy)
            .on_click(move |_, _, cx| {
                let code = st(cx)
                    .styles
                    .iter()
                    .find(|x| x.name == copy)
                    .map(|x| x.code.clone());
                if let Some(code) = code {
                    crate::ui::menus::copy_text(code, cx);
                }
            }),
    )
    .separator()
    .item(
        PopupMenuItem::new(tr(p, "Delete", "Apagar"))
            .icon(Lucide::Trash)
            .on_click(move |_, _, cx| {
                app::update_settings(cx, |s| s.styles.retain(|x| x.name != delete))
            }),
    )
}

impl SettingsView {
    /// The code of a colour was typed.
    pub(super) fn look_typed(&mut self, cx: &mut Context<Self>) {
        let Some(slot) = self.look_edit else { return };
        let Some(c) = parse_hex(&self.look_hex.read(cx).value()) else {
            return;
        };
        let now = st(cx).look.clone();
        let old = match slot {
            Slot::Main => &now.accent,
            Slot::Second => &now.second,
        };
        if parse_hex(old) != Some(c) {
            cx.defer(move |cx| set_look(cx, |l| put(l, slot, c)));
        }
    }

    fn edit_colour(&mut self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) {
        self.look_edit = if self.look_edit == Some(slot) {
            None
        } else {
            Some(slot)
        };
        let c = theme::look(cx).c.clone();
        let now = match slot {
            Slot::Main => parse_hex(&st(cx).look.accent).unwrap_or(c.accent),
            Slot::Second => parse_hex(&st(cx).look.second).unwrap_or(c.second),
        };
        self.look_hex
            .update(cx, |f, cx| f.set_value(to_hex(now), window, cx));
        cx.notify();
    }

    /// Any colour: hue, strength, lightness, or its code.
    fn colour_editor(&mut self, slot: Slot, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let l = st(cx).look.clone();
        let c = theme::look(cx).c.clone();
        let now = match slot {
            Slot::Main => parse_hex(&l.accent).unwrap_or(c.accent),
            Slot::Second => parse_hex(&l.second).unwrap_or(c.second),
        };
        // A grey has no hue and black no strength: what the sliders said last
        // is kept, so that going there and back returns the same colour.
        let (h, s, v) = match self.look_hsl {
            Some((h, s, v)) if color::from_hsl(h, s, v) == now => (h, s, v),
            _ => color::hsl(now),
        };
        let me = cx.weak_entity();
        let set = move |h: f32, s: f32, v: f32, done: bool, cx: &mut App| {
            let c = color::from_hsl(h, s, v);
            slide(done, cx, |l| put(l, slot, c));
            let _ = me.update(cx, |this, cx| {
                this.look_hsl = Some((h, s, v));
                cx.notify();
            });
        };
        let set = std::rc::Rc::new(set);
        let (a, b, d) = (set.clone(), set.clone(), set);
        let strip = h_flex()
            .w(px(150.))
            .h(px(6.))
            .rounded_full()
            .overflow_hidden()
            .children((0..24).map(|i| {
                div()
                    .flex_1()
                    .h_full()
                    .bg(hex(color::from_hsl(i as f32 * 15., 0.85, 0.55)))
            }));
        let ids = match slot {
            Slot::Main => ["look-h1", "look-s1", "look-l1"],
            Slot::Second => ["look-h2", "look-s2", "look-l2"],
        };
        let line = |name: &'static str, control: Div| {
            h_flex()
                .gap_3()
                .items_center()
                .child(div().w(px(92.)).text_sm().child(name))
                .child(control)
        };
        // The field follows the sliders, unless someone is typing in it.
        let typing = self.look_hex.read(cx).focus_handle(cx).is_focused(window);
        if !typing && parse_hex(&self.look_hex.read(cx).value()) != Some(now) {
            self.look_hex
                .update(cx, |f, cx| f.set_value(to_hex(now), window, cx));
        }
        h_flex()
            .w_full()
            .px_5()
            .py_3()
            .gap_5()
            .items_center()
            .flex_wrap()
            .border_b_1()
            .border_color(cx.theme().border.opacity(0.6))
            .child(
                div()
                    .size(px(64.))
                    .flex_shrink_0()
                    .rounded(theme::look(cx).radius())
                    .bg(hex(now)),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(line(
                        tr(p, "Hue", "Tom"),
                        v_flex().gap_0p5().child(strip).child(widgets::slider(
                            ids[0],
                            h,
                            (0., 359.),
                            "°",
                            move |x, done, cx| a(x, s.max(0.35), v.clamp(0.25, 0.85), done, cx),
                            window,
                            cx,
                        )),
                    ))
                    .child(line(
                        tr(p, "Strength", "Intensidade"),
                        widgets::slider(
                            ids[1],
                            s * 100.,
                            (0., 100.),
                            "%",
                            move |x, done, cx| b(h, x / 100., v, done, cx),
                            window,
                            cx,
                        ),
                    ))
                    .child(line(
                        tr(p, "Lightness", "Claridade"),
                        widgets::slider(
                            ids[2],
                            v * 100.,
                            (0., 100.),
                            "%",
                            move |x, done, cx| d(h, s, x / 100., done, cx),
                            window,
                            cx,
                        ),
                    )),
            )
            .child(
                v_flex()
                    .gap_1()
                    .child(widgets::muted(tr(p, "Code", "Código"), cx))
                    .child(div().w(px(104.)).child(Input::new(&self.look_hex).small())),
            )
    }

    /// Puts a style on, and keeps what was there to go back to.
    fn wear(&mut self, look: LookCfg, mode: String, cx: &mut Context<Self>) {
        let s = st(cx);
        self.look_before = Some((s.look.clone(), s.general.theme.clone()));
        self.look_edit = None;
        cx.defer(move |cx| {
            app::update_settings(cx, |s| {
                s.look = look;
                s.general.theme = mode;
            })
        });
        cx.notify();
    }

    /// Opens the field for the name of a new style, or of one that has a
    /// name already.
    fn name_style(&mut self, old: &str, window: &mut Window, cx: &mut Context<Self>) {
        let shown = if old.is_empty() {
            look::free_name(tr(pt(cx), "My style", "Meu estilo"), &st(cx).styles)
        } else {
            old.to_string()
        };
        self.style_edit = Some(old.to_string());
        self.style_name.update(cx, |f, cx| {
            f.set_value(shown, window, cx);
            f.focus(window, cx);
            f.select_all(window, cx);
        });
        cx.notify();
    }

    /// Saves the name typed: a new style from what the page shows now, or a
    /// new name for an old one.
    pub(super) fn keep_style(&mut self, cx: &mut Context<Self>) {
        let p = pt(cx);
        let Some(old) = self.style_edit.clone() else {
            return;
        };
        let name = look::style_name(&self.style_name.read(cx).value());
        if name.is_empty() {
            self.say(tr(p, "Type a name.", "Digite um nome."), Tone::Danger, cx);
            return;
        }
        let list = &st(cx).styles;
        let taken = list.iter().any(|s| s.called(&name) && s.name != old);
        if taken {
            self.say(
                tr(
                    p,
                    "You already have a style with that name.",
                    "Você já tem um estilo com esse nome.",
                ),
                Tone::Danger,
                cx,
            );
            return;
        }
        if old.is_empty() && list.len() >= look::MAX_STYLES {
            self.say(
                tr(
                    p,
                    "No room for more styles: delete one first.",
                    "Não cabem mais estilos: apague um antes.",
                ),
                Tone::Danger,
                cx,
            );
            return;
        }
        self.style_edit = None;
        self.status = None;
        cx.defer(move |cx| {
            app::update_settings(cx, |s| {
                if old.is_empty() {
                    let new = OwnStyle::new(&name, &s.look, &s.general.theme);
                    s.styles.push(new);
                } else if let Some(x) = s.styles.iter_mut().find(|x| x.name == old) {
                    x.name = name;
                }
            })
        });
        cx.notify();
    }

    /// The styles to choose from: the ready-made ones, then the user's own.
    fn styles(&mut self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let s = st(cx);
        let (now, mode) = (s.look.clone(), s.general.theme.clone());
        let own = s.styles.clone();
        let system_dark = cx.theme().is_dark();
        let is_dark = |mode: &str| match mode {
            "light" => false,
            "dark" => true,
            _ => system_dark,
        };
        let mut tiles: Vec<AnyElement> = Vec::new();
        for (i, x) in PRESETS.iter().enumerate() {
            let look = x.look(&now);
            let tile = tile(
                ("style", i),
                if p { x.pt } else { x.en },
                x.is(&now, &mode),
                sample(&look, is_dark(x.mode)),
                None,
                cx,
            );
            tiles.push(
                tile.on_click(
                    cx.listener(move |this, _, _, cx| this.wear(look.clone(), x.mode.into(), cx)),
                )
                .into_any_element(),
            );
        }
        for (i, x) in own.iter().enumerate() {
            let Some((look, m)) = x.look() else { continue };
            let menu = Button::new(("style-more", i))
                .ghost()
                .xsmall()
                .icon(IconName::Ellipsis)
                .accessibility_label(tr(p, "Change this style", "Mudar este estilo"))
                .dropdown_menu({
                    let (name, me) = (x.name.clone(), cx.weak_entity());
                    move |menu, _, cx| style_menu(menu, &name, me.clone(), cx)
                })
                .into_any_element();
            let on = x.is(&now, &mode);
            let tile = tile(
                ("own-style", i),
                &x.name,
                on,
                sample(&look, is_dark(&m)),
                Some(menu),
                cx,
            );
            let (name, me) = (x.name.clone(), cx.weak_entity());
            tiles.push(
                tile.on_click(
                    cx.listener(move |this, _, _, cx| this.wear(look.clone(), m.clone(), cx)),
                )
                .context_menu(move |menu, _, cx| style_menu(menu, &name, me.clone(), cx))
                .into_any_element(),
            );
        }
        let t = cx.theme().clone();
        let label = tr(p, "Save as my style", "Salvar como meu");
        tiles.push(
            v_flex()
                .id("style-new")
                .role(Role::Button)
                .aria_label(label)
                .flex_1()
                .min_w_0()
                .min_h(px(100.))
                .m_1p5()
                .gap_2()
                .items_center()
                .justify_center()
                .rounded(px(8.))
                .border_1()
                .border_dashed()
                .border_color(t.muted_foreground.opacity(0.5))
                .text_color(t.muted_foreground)
                .cursor_pointer()
                .hover(|d| d.border_color(t.primary).text_color(t.foreground))
                .child(Icon::new(Lucide::Plus).with_size(px(18.)))
                .child(div().px_2().text_sm().text_center().child(label))
                .on_click(cx.listener(|this, _, window, cx| this.name_style("", window, cx)))
                .into_any_element(),
        );
        let form = self.style_edit.clone().map(|old| {
            h_flex()
                .gap_2()
                .flex_wrap()
                .items_center()
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.))
                        .max_w(px(320.))
                        .child(Input::new(&self.style_name).small()),
                )
                .child(
                    Button::new("style-keep")
                        .primary()
                        .small()
                        .label(if old.is_empty() {
                            tr(p, "Save style", "Salvar estilo")
                        } else {
                            tr(p, "Save name", "Salvar nome")
                        })
                        .on_click(cx.listener(|this, _, _, cx| this.keep_style(cx))),
                )
                .child(
                    Button::new("style-cancel")
                        .ghost()
                        .small()
                        .label(tr(p, "Cancel", "Cancelar"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.style_edit = None;
                            cx.notify();
                        })),
                )
        });
        v_flex()
            .gap_2p5()
            .child(super::home::grid(tiles, if narrow { 2 } else { 4 }))
            .children(form)
    }

    pub(super) fn look(
        &mut self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let l = st(cx).look.clone();
        let mode = st(cx).general.theme.clone();
        let c = theme::look(cx).c.clone();
        let clear = theme::look(cx).clear;

        // --- Colours ---
        let palettes = h_flex().flex_wrap().justify_end().max_w(px(380.)).children(
            PALETTES.iter().enumerate().map(|(i, x)| {
                let [w, card, _] = if c.dark { x.dark } else { x.light };
                let fill = linear_gradient(
                    135.,
                    linear_color_stop(hex(w), 0.5),
                    linear_color_stop(hex(card), 0.5),
                );
                dot(
                    ("back", i),
                    if p { x.pt } else { x.en },
                    l.background == x.id,
                    fill,
                    cx,
                )
                .on_click(move |_, _, cx| set_look(cx, |l| l.background = x.id.into()))
            }),
        );
        let own = !ACCENTS.iter().any(|a| to_hex(*a) == l.accent) && l.accent != FROM_WINDOWS;
        let windows = system::accent_colour().unwrap_or(0x0078D4);
        let accents = h_flex()
            .flex_wrap()
            .justify_end()
            .max_w(px(380.))
            .children(ACCENTS.iter().enumerate().map(|(i, a)| {
                let code = to_hex(*a);
                dot(("accent", i), &code, l.accent == code, hex(*a).into(), cx)
                    .on_click(move |_, _, cx| set_look(cx, |l| l.accent = to_hex(*a)))
            }))
            .child(
                dot(
                    ("accent-own", 0),
                    tr(p, "Same as Windows", "Igual ao Windows"),
                    l.accent == FROM_WINDOWS,
                    hex(windows).into(),
                    cx,
                )
                .relative()
                .child(over(Lucide::AppWindow, text_on(windows)))
                .on_click(|_, _, cx| set_look(cx, |l| l.accent = FROM_WINDOWS.into())),
            )
            .child(
                dot(
                    ("accent-own", 1),
                    tr(p, "Any colour", "Qualquer cor"),
                    own,
                    if own {
                        hex(c.accent).into()
                    } else {
                        linear_gradient(
                            135.,
                            linear_color_stop(hex(0xE8457C), 0.),
                            linear_color_stop(hex(0x1FB6D6), 1.),
                        )
                    },
                    cx,
                )
                .relative()
                .child(over(
                    Lucide::Pencil,
                    if own { c.on_accent } else { 0xFFFFFF },
                ))
                .on_click(
                    cx.listener(|this, _, window, cx| this.edit_colour(Slot::Main, window, cx)),
                ),
            );
        let mine = l.second.starts_with('#');
        let seconds =
            h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(widgets::segments(
                    "look-second",
                    &[
                        ("none", tr(p, "None", "Sem")),
                        ("near", tr(p, "Near", "Vizinha")),
                        ("opposite", tr(p, "Opposite", "Oposta")),
                        ("own", tr(p, "Mine", "Minha")),
                    ],
                    if mine { "own" } else { &l.second },
                    cx,
                    {
                        let second = c.second;
                        move |v, cx| {
                            set_look(cx, |l| {
                                l.second = if v == "own" { to_hex(second) } else { v.into() }
                            })
                        }
                    },
                ))
                .when(mine, |d| {
                    d.child(
                        dot(
                            ("second-own", 0),
                            tr(p, "Change the colour", "Mudar a cor"),
                            self.look_edit == Some(Slot::Second),
                            hex(parse_hex(&l.second).unwrap_or(c.second)).into(),
                            cx,
                        )
                        .relative()
                        .child(over(Lucide::Pencil, text_on(c.second)))
                        .on_click(cx.listener(|this, _, window, cx| {
                            this.edit_colour(Slot::Second, window, cx)
                        })),
                    )
                });
        let editing = self.look_edit;
        let main_editor =
            (editing == Some(Slot::Main)).then(|| self.colour_editor(Slot::Main, window, cx));
        let second_editor = (editing == Some(Slot::Second) && mine)
            .then(|| self.colour_editor(Slot::Second, window, cx));
        let colours_card = card(cx)
            .child(row(
                tr(p, "Mode", "Modo"),
                "",
                widgets::segments(
                    "look-mode",
                    &[
                        ("dark", tr(p, "Dark", "Escuro")),
                        ("light", tr(p, "Light", "Claro")),
                        ("system", tr(p, "As in Windows", "Como no Windows")),
                    ],
                    &mode,
                    cx,
                    |v, cx| app::update_settings(cx, |s| s.general.theme = v.into()),
                ),
                narrow,
                cx,
            ))
            .child(row(tr(p, "Background", "Fundo"), "", palettes, narrow, cx))
            .child(row(
                tr(p, "Main colour", "Cor principal"),
                "",
                accents,
                narrow,
                cx,
            ))
            .children(main_editor)
            .child(row(
                tr(p, "Second colour", "Segunda cor"),
                tr(
                    p,
                    "The other end of the gradient on buttons, switches and the background.",
                    "A outra ponta do degradê dos botões, das chaves e do fundo.",
                ),
                seconds,
                narrow,
                cx,
            ))
            .children(second_editor)
            .child(row(
                tr(p, "Colour of each part", "Cor de cada parte"),
                tr(
                    p,
                    "The colour of the icons: sound, network, macros…",
                    "A cor dos ícones: som, rede, macros…",
                ),
                widgets::segments(
                    "look-parts",
                    &[
                        ("gradient", tr(p, "Gradient", "Degradê")),
                        ("each", tr(p, "One each", "Uma para cada")),
                        ("accent", tr(p, "The main one", "A principal")),
                    ],
                    &l.modules,
                    cx,
                    |v, cx| set_look(cx, |l| l.modules = v.into()),
                ),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Tint of the background", "Cor no fundo"),
                tr(
                    p,
                    "How much the main colour paints the background.",
                    "Quanto a cor principal pinta o fundo.",
                ),
                widgets::slider(
                    "look-tint",
                    f32::from(l.tint),
                    (0., 100.),
                    "%",
                    |v, done, cx| slide(done, cx, |l| l.tint = v as u8),
                    window,
                    cx,
                ),
                narrow,
                cx,
            ));

        // --- Letter ---
        let names = theme::fonts(cx);
        let fonts: Vec<(String, String)> = names.iter().map(|f| (f.clone(), f.clone())).collect();
        let mut titles = fonts.clone();
        titles.insert(
            0,
            (
                String::new(),
                tr(p, "Same as the text", "Igual ao texto").into(),
            ),
        );
        let letter_card = card(cx)
            .child(row(
                tr(p, "Text", "Texto"),
                tr(
                    p,
                    "Figtree and Sora come with Keywright; the rest is what this PC has.",
                    "Figtree e Sora vêm com o Keywright; o resto é o que este PC tem.",
                ),
                widgets::choice("look-font", fonts, &l.font, |v, cx| {
                    set_look(cx, |l| l.font = v)
                }),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Titles", "Títulos"),
                "",
                widgets::choice("look-tfont", titles, &l.title_font, |v, cx| {
                    set_look(cx, |l| l.title_font = v)
                }),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Size of the text", "Tamanho do texto"),
                "",
                widgets::slider(
                    "look-size",
                    f32::from(l.text_size),
                    (90., 125.),
                    "%",
                    // The slider itself grows with the text: only when done.
                    |v, done, cx| {
                        if done {
                            set_look(cx, |l| l.text_size = v as u8)
                        }
                    },
                    window,
                    cx,
                ),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Size of the titles", "Tamanho dos títulos"),
                "",
                widgets::slider(
                    "look-tsize",
                    f32::from(l.title_size),
                    (18., 40.),
                    " px",
                    |v, done, cx| slide(done, cx, |l| l.title_size = v as u8),
                    window,
                    cx,
                ),
                narrow,
                cx,
            ));

        // --- Material and light ---
        let blocked = l.material != "solid" && !system::transparency();
        let light_card = card(cx)
            .child(row(
                tr(p, "Material", "Material"),
                tr(
                    p,
                    "Glass blurs what is behind the window; Mica takes the colours of the wallpaper.",
                    "O vidro desfoca o que está atrás da janela; o Mica usa as cores do papel de parede.",
                ),
                widgets::segments(
                    "look-material",
                    &[
                        ("glass", tr(p, "Glass", "Vidro")),
                        ("mica", "Mica"),
                        ("solid", tr(p, "Solid", "Sólido")),
                    ],
                    &l.material,
                    cx,
                    |v, cx| set_look(cx, |l| l.material = v.into()),
                ),
                narrow,
                cx,
            ))
            .when(blocked, |d| {
                d.child(div().px_4().py_2().child(widgets::note(
                    tr(
                        p,
                        "Windows has transparency effects off, so windows stay solid.",
                        "O Windows está com os efeitos de transparência desligados, então as janelas ficam sólidas.",
                    ),
                    Tone::Info,
                    cx,
                )))
            })
            .when(clear, |d| {
                d.child(row(
                    tr(p, "Shows through", "Transparência"),
                    "",
                    widgets::slider(
                        "look-through",
                        f32::from(l.see_through),
                        (0., 60.),
                        "%",
                        |v, done, cx| slide(done, cx, |l| l.see_through = v as u8),
                        window,
                        cx,
                    ),
                    narrow,
                    cx,
                ))
            })
            .child(row(
                tr(p, "Drawing behind", "Desenho no fundo"),
                "",
                widgets::segments(
                    "look-pattern",
                    &[
                        ("aurora", "Aurora"),
                        ("horizon", tr(p, "Horizon", "Horizonte")),
                        ("grid", tr(p, "Grid", "Grade")),
                        ("none", tr(p, "None", "Nenhum")),
                    ],
                    &l.pattern,
                    cx,
                    |v, cx| set_look(cx, |l| l.pattern = v.into()),
                ),
                narrow,
                cx,
            ))
            .when(l.pattern != "none", |d| {
                d.child(row(
                    tr(p, "Strength of the drawing", "Força do desenho"),
                    "",
                    widgets::slider(
                        "look-strength",
                        f32::from(l.strength),
                        (10., 100.),
                        "%",
                        |v, done, cx| slide(done, cx, |l| l.strength = v as u8),
                        window,
                        cx,
                    ),
                    narrow,
                    cx,
                ))
            })
            .child(row(
                tr(p, "Corners", "Cantos"),
                "",
                widgets::slider(
                    "look-corners",
                    f32::from(l.corners),
                    (0., 28.),
                    " px",
                    |v, done, cx| slide(done, cx, |l| l.corners = v as u8),
                    window,
                    cx,
                ),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Movement", "Movimento"),
                tr(
                    p,
                    "Windows' own switch for animation effects also counts.",
                    "A chave de efeitos de animação do Windows também vale.",
                ),
                widgets::segments(
                    "look-motion",
                    &[
                        ("fluid", tr(p, "Fluid", "Fluido")),
                        ("subtle", tr(p, "Subtle", "Discreto")),
                        ("none", tr(p, "None", "Nenhum")),
                    ],
                    &l.motion,
                    cx,
                    |v, cx| set_look(cx, |l| l.motion = v.into()),
                ),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Light that follows the mouse", "Luz que segue o mouse"),
                "",
                widgets::switch("look-light", l.pointer_light, |v, cx| {
                    set_look(cx, |l| l.pointer_light = v)
                }),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Edges of the screen light up with Hyper", "Borda da tela acende com o Hyper"),
                tr(
                    p,
                    "While Hyper is held. Not over full-screen apps.",
                    "Enquanto o Hyper está apertado. Não aparece sobre apps em tela cheia.",
                ),
                widgets::switch("look-edge", l.edge_light, |v, cx| {
                    set_look(cx, |l| l.edge_light = v)
                }),
                narrow,
                cx,
            ));

        // --- Details ---
        let detail_card = card(cx)
            .child(row(
                tr(p, "Menu", "Menu"),
                "",
                widgets::segments(
                    "look-menu",
                    &[
                        ("left", tr(p, "Left", "Esquerda")),
                        ("icons", tr(p, "Only icons", "Só ícones")),
                        ("right", tr(p, "Right", "Direita")),
                    ],
                    &l.menu,
                    cx,
                    |v, cx| set_look(cx, |l| l.menu = v.into()),
                ),
                narrow,
                cx,
            ))
            .child(row(
                tr(
                    p,
                    "Drawing beside the settings",
                    "Desenho ao lado das opções",
                ),
                tr(
                    p,
                    "Shows what the option under the mouse does. Without it the options take the whole width, and what each one does is behind its ⓘ.",
                    "Mostra o que faz a opção que está debaixo do mouse. Sem ele as opções usam a largura toda, e o que cada uma faz fica no ⓘ dela.",
                ),
                widgets::switch("look-panel", l.side_panel, |v, cx| {
                    set_look(cx, |l| l.side_panel = v)
                }),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Volume and other messages", "Volume e outros avisos"),
                "",
                widgets::segments(
                    "look-notices",
                    &[
                        ("top", tr(p, "Top of the screen", "No alto")),
                        ("bottom", tr(p, "Bottom", "Embaixo")),
                    ],
                    &l.notices,
                    cx,
                    |v, cx| {
                        set_look(cx, |l| l.notices = v.into());
                        cx.defer(|cx| {
                            let t = cx.global::<app::Keywright>().tr("Here", "Aqui");
                            crate::ui::osd::level(0.6, t, cx)
                        });
                    },
                ),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Icons", "Ícones"),
                "",
                widgets::segments(
                    "look-icons",
                    &[
                        ("soft", tr(p, "Soft", "Suaves")),
                        ("solid", tr(p, "Solid", "Cheios")),
                        ("line", tr(p, "Only the line", "Só o traço")),
                    ],
                    &l.icons,
                    cx,
                    |v, cx| set_look(cx, |l| l.icons = v.into()),
                ),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Chosen item", "Item escolhido"),
                "",
                widgets::segments(
                    "look-chosen",
                    &[
                        ("lit", tr(p, "Lit", "Aceso")),
                        ("soft", tr(p, "Soft", "Suave")),
                        ("full", tr(p, "Full", "Cheio")),
                    ],
                    &l.selected,
                    cx,
                    |v, cx| set_look(cx, |l| l.selected = v.into()),
                ),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Charts", "Gráficos"),
                "",
                widgets::segments(
                    "look-charts",
                    &[
                        ("area", tr(p, "Area", "Área")),
                        ("line", tr(p, "Line", "Linha")),
                        ("bars", tr(p, "Bars", "Barras")),
                    ],
                    &l.charts,
                    cx,
                    |v, cx| set_look(cx, |l| l.charts = v.into()),
                ),
                narrow,
                cx,
            ));

        // --- Keep, share, start over ---
        let code = l.code(&mode);
        let share = h_flex()
            .gap_2()
            .flex_wrap()
            .child(
                Button::new("look-copy")
                    .outline()
                    .small()
                    .icon(Lucide::Copy)
                    .label(tr(p, "Copy this style", "Copiar este estilo"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        crate::ui::menus::copy_text(code.clone(), cx);
                        let p = pt(cx);
                        this.say(
                            tr(
                                p,
                                "Copied as one line of text. Paste it on another PC, or send it to someone.",
                                "Copiado como uma linha de texto. Cole em outro PC, ou mande para alguém.",
                            ),
                            Tone::Success,
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("look-paste")
                    .outline()
                    .small()
                    .icon(Lucide::ClipboardPaste)
                    .label(tr(p, "Use a copied style", "Usar um estilo copiado"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let p = pt(cx);
                        let text = cx
                            .read_from_clipboard()
                            .and_then(|c| c.text())
                            .unwrap_or_default();
                        match LookCfg::from_code(&text) {
                            Some((look, mode)) => {
                                this.wear(look, mode, cx);
                                this.say(tr(p, "Style applied.", "Estilo aplicado."), Tone::Success, cx);
                            }
                            None => this.say(
                                tr(
                                    p,
                                    "There is no style in the clipboard. It starts with keywright-look.",
                                    "Não há um estilo na área de transferência. Ele começa com keywright-look.",
                                ),
                                Tone::Warning,
                                cx,
                            ),
                        }
                    })),
            )
            .child(
                Button::new("look-reset")
                    .ghost()
                    .small()
                    .icon(Lucide::RotateCcw)
                    .label(tr(p, "Back to the original", "Voltar ao original"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let mode = keywright_core::settings::General::default().theme;
                        this.wear(LookCfg::default(), mode, cx);
                    })),
            )
            .when_some(self.look_before.clone(), |d, (look, was)| {
                // Gone once it is the same again.
                d.when(look != l || was != mode, |d| {
                    d.child(
                        Button::new("look-undo")
                            .primary()
                            .small()
                            .icon(Lucide::RotateCcw)
                            .label(tr(p, "Undo the change of style", "Desfazer a troca de estilo"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.wear(look.clone(), was.clone(), cx);
                                this.look_before = None;
                            })),
                    )
                })
            });

        let styles = self.styles(narrow, cx);
        let part =
            |title: &str, body: Div| v_flex().gap_2().child(group(title, None, cx)).child(body);
        v_flex()
            .gap_5()
            .child(part(tr(p, "Styles", "Estilos"), styles))
            .child(share)
            .child(part(tr(p, "Colours", "Cores"), colours_card))
            .child(part(tr(p, "Letter", "Letra"), letter_card))
            .child(part(
                tr(p, "Material and light", "Material e luz"),
                light_card,
            ))
            .child(part(tr(p, "Details", "Detalhes"), detail_card))
    }
}

fn put(l: &mut LookCfg, slot: Slot, c: u32) {
    match slot {
        Slot::Main => l.accent = to_hex(c),
        Slot::Second => l.second = to_hex(c),
    }
}

/// A small icon in the middle of a [`dot`].
fn over(icon: Lucide, color: u32) -> Div {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .child(Icon::new(icon).with_size(px(11.)).text_color(hex(color)))
}
