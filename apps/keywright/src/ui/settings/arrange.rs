//! Choosing what the Home page shows: the blocks with their order and
//! width, a small drawing of the result, and the commands of the Commands
//! block.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::actions;
use keywright_core::home::{self, Block, HomeCfg, MAX_COMMANDS, Place, Room, Size};

use super::extras::action_options;
use super::home::lay;
use super::{SettingsView, pt, st, tr};
use crate::ui::assets::Lucide;
use crate::ui::palette::action_icon;
use crate::ui::theme::{self, Hue};
use crate::ui::widgets::{self, card, group, row};
use crate::win::app::{self, Keywright};

/// A block on its way to another place.
struct Carried(Block);

/// What the pointer carries.
struct Label(&'static str, Lucide, Hue);

impl Render for Label {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        h_flex()
            .gap_2()
            .px_3()
            .py_1p5()
            .items_center()
            .text_sm()
            .text_color(cx.theme().foreground)
            .rounded(theme::look(cx).small_radius())
            .border_1()
            .border_color(theme::look(cx).accent())
            .bg(theme::look(cx).popup())
            .child(widgets::chip(self.1, self.2, 22.))
            .child(self.0)
    }
}

pub(super) fn name(b: Block, p: bool) -> &'static str {
    match b {
        Block::Internet => "Internet",
        Block::Copies => tr(p, "Latest copies", "Últimas cópias"),
        Block::Sound => tr(p, "Sound", "Som"),
        Block::Macros => "Macros",
        Block::Windows => tr(p, "Windows", "Janelas"),
        Block::Shelf => tr(p, "Shelf", "Prateleira"),
        Block::Pc => tr(p, "This PC", "Este PC"),
        Block::Servers => tr(p, "Servers", "Servidores"),
        Block::Commands => tr(p, "Commands", "Comandos"),
    }
}

pub(super) fn icon(b: Block) -> (Lucide, Hue) {
    match b {
        Block::Internet => (Lucide::Globe, Hue::Network),
        Block::Copies => (Lucide::Clipboard, Hue::Text),
        Block::Sound => (Lucide::Volume2, Hue::Sound),
        Block::Macros => (Lucide::Play, Hue::Macros),
        Block::Windows => (Lucide::AppWindow, Hue::Windows),
        Block::Shelf => (Lucide::Layers, Hue::Files),
        Block::Pc => (Lucide::Monitor, Hue::Pc),
        Block::Servers => (Lucide::Radar, Hue::Network),
        Block::Commands => (Lucide::Command, Hue::Keyboard),
    }
}

/// Changes the list of blocks and keeps it.
fn change(cx: &mut App, f: impl FnOnce(&mut Vec<Place>)) {
    app::update_settings(cx, |s| {
        let mut places = home::read(&s.home.blocks);
        f(&mut places);
        s.home.blocks = home::write(&places);
    });
}

fn small(id: &'static str, icon: Lucide, label: String) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .icon(icon)
        .accessibility_label(label.clone())
        .tooltip(label)
}

impl SettingsView {
    /// The button beside the title of the page.
    pub(super) fn arrange_button(&self, compact: bool, cx: &mut Context<Self>) -> Button {
        let p = pt(cx);
        let on = self.arranging;
        let what = tr(
            p,
            "Choose what this page shows",
            "Escolher o que aparece nesta página",
        );
        Button::new("home-arrange")
            .small()
            .map(|b| {
                if on {
                    b.primary()
                        .icon(Lucide::CircleCheck)
                        .label(tr(p, "Done", "Pronto"))
                } else {
                    b.ghost()
                        .icon(Lucide::LayoutGrid)
                        .tooltip(what)
                        .map(|b| match compact {
                            true => b.accessibility_label(what),
                            false => b.label(tr(p, "Customize", "Personalizar")),
                        })
                }
            })
            .on_click(cx.listener(|this, _, _, cx| {
                this.arranging = !this.arranging;
                this.turns += 1;
                this.scroll_top();
                cx.notify();
            }))
    }

    pub(super) fn arrange(&mut self, narrow: bool, cx: &mut Context<Self>) -> Div {
        // Nothing of the page is on screen: nothing is read for it.
        self.live = None;
        let p = pt(cx);
        let cfg = st(cx).home.clone();
        let places = home::read(&cfg.blocks);
        let last = places.len() - 1;
        let rows: Vec<AnyElement> = places
            .iter()
            .enumerate()
            .map(|(i, x)| {
                let up = (i > 0).then(|| places[i - 1].block);
                let down = (i < last).then(|| places[i + 1].block);
                self.block_row(*x, up, down, narrow, cx).into_any_element()
            })
            .collect();
        let list = card(cx).py_1().children(rows);
        let blocks = v_flex()
            .gap_2()
            .child(group(
                tr(p, "Blocks", "Blocos"),
                Some(tr(
                    p,
                    "Drag a block, or use its arrows, to change the order.",
                    "Arraste um bloco, ou use as setas dele, para mudar a ordem.",
                )),
                cx,
            ))
            .child(
                h_flex()
                    .gap_4()
                    .items_start()
                    .child(div().flex_1().min_w_0().child(list))
                    .when(self.room >= 700., |d| {
                        d.child(
                            div()
                                .flex_none()
                                .w(px(236.))
                                .child(preview(&cfg, &places, cx)),
                        )
                    }),
            );
        let rest = card(cx)
            .child(row(
                tr(p, "Hyper key line", "Linha da tecla Hyper"),
                tr(
                    p,
                    "The line at the top with the Hyper key, the commands and all the shortcuts.",
                    "A linha de cima com a tecla Hyper, os comandos e todos os atalhos.",
                ),
                widgets::switch("home-hyper-line", cfg.hyper_line, |v, cx| {
                    app::update_settings(cx, |s| s.home.hyper_line = v)
                }),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Switches of every part", "Chaves de cada parte"),
                tr(
                    p,
                    "The list at the bottom that turns each part of the app on and off.",
                    "A lista de baixo que liga e desliga cada parte do app.",
                ),
                widgets::switch("home-switches", cfg.switches, |v, cx| {
                    app::update_settings(cx, |s| s.home.switches = v)
                }),
                narrow,
                cx,
            ));
        let commands = places
            .iter()
            .any(|x| x.block == Block::Commands && x.on)
            .then(|| self.pick_commands(&cfg, cx));
        v_flex()
            .gap_5()
            .child(blocks)
            .children(commands)
            .child(
                v_flex()
                    .gap_2()
                    .child(group(
                        tr(p, "Above and below", "Em cima e embaixo"),
                        None,
                        cx,
                    ))
                    .child(rest),
            )
            .when(cfg != HomeCfg::default(), |d| {
                d.child(
                    h_flex().child(
                        Button::new("home-reset")
                            .ghost()
                            .small()
                            .icon(Lucide::RotateCcw)
                            .label(tr(p, "Restore defaults", "Restaurar padrão"))
                            .on_click(|_, _, cx| {
                                app::update_settings(cx, |s| s.home = HomeCfg::default())
                            }),
                    ),
                )
            })
    }

    fn block_row(
        &self,
        x: Place,
        up: Option<Block>,
        down: Option<Block>,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let p = pt(cx);
        let t = cx.theme().clone();
        let b = x.block;
        let title = name(b, p);
        let (sign, hue) = icon(b);
        let sizes = [
            ("small", tr(p, "Small", "Pequeno")),
            ("medium", tr(p, "Medium", "Médio")),
            ("wide", tr(p, "Wide", "Largo")),
        ];
        let step = |id: &'static str, icon: Lucide, to: Option<Block>, label: String| {
            small(id, icon, label)
                .disabled(to.is_none())
                .on_click(move |_, _, cx| {
                    if let Some(to) = to {
                        change(cx, |list| home::move_to(list, b, to));
                    }
                })
        };
        let up_label = format!("{title}: {}", tr(p, "move up", "subir"));
        let down_label = format!("{title}: {}", tr(p, "move down", "descer"));
        let size = widgets::segments("size", &sizes, x.size.id(), cx, move |v, cx| {
            if let Some(size) = Size::from_id(v) {
                change(cx, |list| {
                    if let Some(x) = list.iter_mut().find(|x| x.block == b) {
                        x.size = size;
                    }
                })
            }
        });
        let show = widgets::switch("on", x.on, move |v, cx| {
            change(cx, |list| {
                if let Some(x) = list.iter_mut().find(|x| x.block == b) {
                    x.on = v;
                }
            })
        })
        .accessibility_label(title);
        let accent = theme::look(cx).accent();
        let head = h_flex()
            .flex_1()
            .min_w_0()
            .gap_2p5()
            .items_center()
            .child(widgets::chip(sign, hue, 25.))
            .child(div().min_w_0().truncate().text_sm().child(title))
            .when(!x.on, |d| d.opacity(0.55));
        // Named by what it is, not by where: the focus goes with it.
        h_flex()
            .id(SharedString::from(format!("place-{}", b.id())))
            .mx_1()
            .px_3()
            .py_1p5()
            .gap_2()
            .min_h(px(44.))
            .items_center()
            .rounded(theme::look(cx).small_radius())
            .cursor(CursorStyle::OpenHand)
            .hover(|d| d.bg(t.list_hover))
            .child(head)
            .when(x.on && !narrow, |d| d.child(size))
            .child(
                h_flex()
                    .flex_none()
                    .child(step("up", Lucide::ArrowUp, up, up_label))
                    .child(step("down", Lucide::ArrowDown, down, down_label)),
            )
            .child(show)
            .on_drag(Carried(b), move |_, _, _, cx| {
                cx.new(|_| Label(title, sign, hue))
            })
            .drag_over::<Carried>(move |d, c, _, _| {
                if c.0 == b {
                    d
                } else {
                    d.bg(accent.opacity(0.18))
                }
            })
            .on_drop(move |c: &Carried, _, cx| {
                let from = c.0;
                change(cx, |list| home::move_to(list, from, b));
            })
    }

    /// The commands of the Commands block, each with a way to remove it.
    fn pick_commands(&self, cfg: &HomeCfg, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let t = cx.theme().clone();
        let k = cx.global::<Keywright>();
        let remove = tr(p, "Remove", "Remover");
        let chips: Vec<AnyElement> = cfg
            .commands
            .iter()
            .enumerate()
            .map(|(i, id)| {
                let label = k.action_label(id);
                let gone = id.clone();
                h_flex()
                    .gap_1p5()
                    .pl_2p5()
                    .pr_1()
                    .py_0p5()
                    .items_center()
                    .text_sm()
                    .rounded(theme::look(cx).small_radius())
                    .bg(t.secondary)
                    .child(action_icon(id).with_size(px(14.)))
                    .child(label.clone())
                    .child(
                        Button::new(("home-cmd-del", i))
                            .ghost()
                            .xsmall()
                            .icon(Lucide::Close)
                            .accessibility_label(format!("{remove}: {label}"))
                            .on_click(move |_, _, cx| {
                                let gone = gone.clone();
                                app::update_settings(cx, |s| s.home.commands.retain(|c| *c != gone))
                            }),
                    )
                    .into_any_element()
            })
            .collect();
        let empty = chips.is_empty();
        let full = cfg.commands.len() >= MAX_COMMANDS;
        let options: Vec<(String, String)> = action_options(cx)
            .into_iter()
            .filter(|(id, _)| fits(id) && !cfg.commands.contains(id))
            .collect();
        let body = card(cx).child(
            h_flex()
                .p_3()
                .gap_2()
                .flex_wrap()
                .items_center()
                .children(chips)
                .when(!full, |d| {
                    d.child(widgets::choice(
                        "home-cmd-add",
                        options,
                        tr(p, "Add a command", "Adicionar um comando"),
                        |v, cx| app::update_settings(cx, |s| s.home.commands.push(v)),
                    ))
                })
                .when(empty, |d| {
                    d.child(widgets::muted(
                        tr(
                            p,
                            "None chosen: the block shows the ones you use most.",
                            "Nenhum escolhido: o bloco mostra os que você mais usa.",
                        ),
                        cx,
                    ))
                }),
        );
        v_flex()
            .gap_2()
            .child(group(
                tr(p, "Commands on this page", "Comandos nesta página"),
                None,
                cx,
            ))
            .child(body)
    }
}

/// Commands about the window in front would find Keywright's own.
pub(super) fn fits(id: &str) -> bool {
    !actions::acts_behind_popup(id)
        && !matches!(id, "ring.open" | "core.quit")
        && (actions::find(id).is_some() || id.contains(':'))
}

/// The page in small: what goes where.
fn preview(cfg: &HomeCfg, places: &[Place], cx: &App) -> Div {
    let l = theme::look(cx);
    let accent = l.accent();
    let bar = |w: f32| {
        div()
            .h(px(6.))
            .w(relative(w))
            .rounded(px(3.))
            .bg(cx.theme().muted_foreground.opacity(0.35))
    };
    let cell = |b: Block| {
        h_flex()
            .size_full()
            .min_h(px(30.))
            .justify_center()
            .items_center()
            .rounded(px(6.))
            .border_1()
            .border_color(accent.opacity(0.40))
            .bg(accent.opacity(0.13))
            .child(
                Icon::new(icon(b).0)
                    .with_size(px(14.))
                    .text_color(l.accent_text()),
            )
            .into_any_element()
    };
    let nothing = places.iter().all(|x| !x.on) && !cfg.hyper_line && !cfg.switches;
    card(cx)
        .p_3()
        .gap_2()
        .child(bar(0.30))
        .when(cfg.hyper_line, |d| {
            d.child(h_flex().justify_between().child(bar(0.25)).child(bar(0.35)))
        })
        .child(lay(&home::rows(places, Room::Wide), px(5.), cell))
        .when(cfg.switches, |d| {
            d.child(
                h_flex().gap(px(5.)).children(
                    (0..4).map(|_| div().flex_1().h(px(10.)).rounded(px(3.)).bg(l.quiet())),
                ),
            )
        })
        .when(nothing, |d| d.min_h(px(90.)))
}
