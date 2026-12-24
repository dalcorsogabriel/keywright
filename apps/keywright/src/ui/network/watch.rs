//! Servers being watched: is each one up, since when, how fast.

use gpui_kit::component::switch::Switch;
use keywright_core::settings::MAX_WATCHED;
use keywright_core::watch::{self as model, Item, duration};

use super::*;
use crate::win::app::{self, now_secs};

impl NetworkView {
    pub(super) fn add_watched(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let p = pt(cx);
        let target = Self::text(&self.fields.watch_target, cx);
        let name = Self::text(&self.fields.watch_name, cx);
        cx.notify();
        if model::target(&target).is_none() {
            self.problem = Some(
                tr(
                    p,
                    "Type a host (nas.local), a port (nas.local:22) or a page (https://example.com).",
                    "Digite um servidor (nas.local), uma porta (nas.local:22) ou uma página (https://exemplo.com).",
                )
                .to_string(),
            );
            return;
        }
        let items = &cx.global::<Keywright>().settings.network.watch.items;
        if items.iter().any(|i| i.target == target) || items.len() >= MAX_WATCHED {
            self.problem = Some(if p {
                format!("Já está na lista, ou a lista está cheia ({MAX_WATCHED}).")
            } else {
                format!("Already in the list, or the list is full ({MAX_WATCHED}).")
            });
            return;
        }
        self.problem = None;
        app::update_settings(cx, move |s| {
            let w = &mut s.network.watch;
            // Adding the first one says it all; later the switch decides.
            w.enabled |= w.items.is_empty();
            w.items.push(Item { name, target });
        });
        for f in [&self.fields.watch_name, &self.fields.watch_target] {
            f.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }

    pub(super) fn watch_tab(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = pt(cx);
        let cfg = cx.global::<Keywright>().settings.network.watch.clone();
        let every = [15u32, 30, 60, 300, 900, 1800, 3600]
            .into_iter()
            .chain(std::iter::once(cfg.every))
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|s| {
                let every = tr(p, "every", "a cada");
                (s.to_string(), format!("{every} {}", interval(s)))
            })
            .collect();
        let top = h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .child(div().w(px(170.)).child(Input::new(&self.fields.watch_name)))
            .child(
                div()
                    .flex_1()
                    .min_w(px(200.))
                    .child(Input::new(&self.fields.watch_target)),
            )
            .child(
                Button::new("watch-add")
                    .primary()
                    .icon(Lucide::Plus)
                    .label(tr(p, "Add", "Adicionar"))
                    .on_click(cx.listener(|this, _, window, cx| this.add_watched(window, cx))),
            );
        let body = v_flex().child(top).children(self.problem_line(cx));
        if cfg.items.is_empty() {
            return scrolled(
                "net-watch",
                body.child(empty(
                    Lucide::Radar,
                    tr(
                        p,
                        "Get a Windows notification when a server, a port or a site goes down, and when it is back. Add only what is yours or what you may test.",
                        "Receba um aviso do Windows quando um servidor, uma porta ou um site cair, e quando voltar. Adicione só o que é seu ou o que você pode testar.",
                    ),
                    cx,
                )),
            );
        }
        let st = cx.global::<Keywright>();
        let up = cfg
            .items
            .iter()
            .filter(|i| {
                st.watch
                    .state(&i.target)
                    .is_some_and(|s| s.up == Some(true))
            })
            .count();
        let about = if !cfg.enabled {
            tr(p, "Off", "Desligado").to_string()
        } else if st.watch.offline {
            tr(
                p,
                "This PC is offline; nothing is counted.",
                "Este PC está sem rede; nada é contado.",
            )
            .to_string()
        } else if p {
            format!("{up} de {} respondendo", cfg.items.len())
        } else {
            format!("{up} of {} up", cfg.items.len())
        };
        let bar = h_flex()
            .gap_3()
            .items_center()
            .child(
                Switch::new("watch-on")
                    .checked(cfg.enabled)
                    .accessibility_label(tr(p, "Watch these servers", "Vigiar estes servidores"))
                    .on_click(|v, _, cx| {
                        let v = *v;
                        app::update_settings(cx, move |s| s.network.watch.enabled = v)
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(about),
            )
            .child(widgets::choice(
                "watch-every",
                every,
                &cfg.every.to_string(),
                |v, cx| {
                    if let Ok(n) = v.parse() {
                        app::update_settings(cx, move |s| s.network.watch.every = n);
                    }
                },
            ));
        let rows: Vec<AnyElement> = cfg
            .items
            .iter()
            .enumerate()
            .map(|(i, item)| row(i, item, cfg.enabled, narrow, cx).into_any_element())
            .collect();
        scrolled(
            "net-watch",
            body.child(bar).child(widgets::card(cx).children(rows)),
        )
    }
}

fn interval(secs: u32) -> String {
    match secs {
        3600.. => format!("{} h", secs / 3600),
        s if s >= 60 && s.is_multiple_of(60) => format!("{} min", s / 60),
        s => format!("{s} s"),
    }
}

fn row(i: usize, item: &Item, on: bool, narrow: bool, cx: &App) -> impl IntoElement + use<> {
    let p = pt(cx);
    let t = cx.theme();
    let state = cx.global::<Keywright>().watch.state(&item.target);
    let up = state.and_then(|s| s.up).filter(|_| on);
    let (icon, color, word) = match up {
        Some(true) => (Lucide::CircleCheck, t.success, tr(p, "Up", "No ar")),
        Some(false) => (Lucide::TriangleAlert, t.danger, tr(p, "Down", "Fora do ar")),
        None if on => (
            Lucide::Circle,
            t.muted_foreground,
            tr(p, "Testing…", "Testando…"),
        ),
        None => (
            Lucide::Circle,
            t.muted_foreground,
            tr(p, "Off", "Desligado"),
        ),
    };
    let mut line = vec![word.to_string()];
    if let Some(s) = state.filter(|_| up.is_some()) {
        line[0] = format!(
            "{word} {} {}",
            tr(p, "for", "há"),
            duration(now_secs().saturating_sub(s.since))
        );
        match &s.last {
            Some(Ok(ms)) => line.push(format!("{ms} ms")),
            Some(Err(e)) => line.push(e.text(p)),
            None => {}
        }
        if s.checks > 1 {
            let share = keywright_core::route::percent(s.uptime());
            line.push(if p {
                format!("{share} de {} testes", s.checks)
            } else {
                format!("{share} of {} tests", s.checks)
            });
        }
    }
    let marks: Vec<Hsla> = state
        .map(|s| {
            s.recent
                .iter()
                .map(|r| if r.is_some() { t.success } else { t.danger })
                .collect()
        })
        .unwrap_or_default();
    let gone = item.target.clone();
    let named = !item.name.is_empty();
    h_flex()
        .px_4()
        .py_2p5()
        .gap_3()
        .border_b_1()
        .border_color(t.border.opacity(0.7))
        .child(Icon::new(icon).text_color(color))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    h_flex()
                        .gap_2()
                        .child(div().text_sm().truncate().child(item.label().to_string()))
                        .when(named, |d| {
                            d.child(
                                div()
                                    .min_w_0()
                                    .truncate()
                                    .text_xs()
                                    .text_color(t.muted_foreground)
                                    .child(item.target.clone()),
                            )
                        }),
                )
                .child(widgets::muted(line.join(" · "), cx)),
        )
        .when(!narrow, |d| {
            // The last tests, oldest first.
            d.child(
                h_flex().flex_none().gap(px(2.)).children(
                    marks
                        .into_iter()
                        .map(|c| div().w(px(3.)).h(px(16.)).rounded(px(1.)).bg(c)),
                ),
            )
        })
        .child(
            Button::new(("watch-del", i))
                .ghost()
                .small()
                .icon(Lucide::Trash)
                .accessibility_label(tr(p, "Remove", "Remover"))
                .tooltip(tr(p, "Remove", "Remover"))
                .on_click(move |_, _, cx| {
                    let gone = gone.clone();
                    app::update_settings(cx, move |s| {
                        s.network.watch.items.retain(|x| x.target != gone)
                    })
                }),
        )
}
