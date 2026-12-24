//! The live route (what traceroute and MTR show) and the live ping.

use std::collections::VecDeque;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::tooltip::Tooltip;
use keywright_core::route::{Finding, Hop, RECENT, Route, Stats, judge, millis, percent};
use keywright_core::tools;

use super::*;
use crate::win::{app, live};

/// Probes in the small chart of a hop.
const SMALL: usize = 40;

impl NetworkView {
    pub(super) fn start_route(&mut self, host: &str, cx: &mut Context<Self>) {
        let Some((host, _)) = tools::host_port(host) else {
            self.problem = Some(bad_host(cx));
            return;
        };
        let owners = cx.global::<Keywright>().settings.network.owners;
        let live = live::route(host.clone(), owners, self.changed.clone());
        self.route = Some((host, live));
    }

    pub(super) fn start_ping(&mut self, host: &str, cx: &mut Context<Self>) {
        let Some((host, port)) = tools::host_port(host) else {
            self.problem = Some(bad_host(cx));
            return;
        };
        let shown = match port {
            Some(p) if host.contains(':') => format!("[{host}]:{p}"),
            Some(p) => format!("{host}:{p}"),
            None => host.clone(),
        };
        let live = live::ping(host, port, self.changed.clone());
        self.ping = Some((shown, live));
    }

    /// Start, or stop while it runs.
    fn go(&self, running: bool, cx: &mut Context<Self>) -> Button {
        let p = pt(cx);
        Button::new("net-go")
            .when(running, |b| b.outline().label(tr(p, "Stop", "Parar")))
            .when(!running, |b| {
                b.primary()
                    .icon(Lucide::Play)
                    .label(tr(p, "Start", "Iniciar"))
            })
            .on_click(cx.listener(move |this, _, _, cx| {
                match (running, this.tab) {
                    (true, Tab::Route) => {
                        if let Some((_, l)) = &this.route {
                            l.stop();
                        }
                    }
                    (true, _) => {
                        if let Some((_, l)) = &this.ping {
                            l.stop();
                        }
                    }
                    (false, _) => {
                        let host = Self::text(&this.fields.host, cx);
                        this.start(&host, cx);
                    }
                }
                cx.notify();
            }))
    }

    // --- Route -------------------------------------------------------------

    pub(super) fn route_tab(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = pt(cx);
        let running = self.route.as_ref().is_some_and(|(_, l)| l.running());
        let owners = cx.global::<Keywright>().settings.network.owners;
        let copy = self
            .route
            .as_ref()
            .map(|(h, l)| l.read(|r| r.route.text(h)));
        let rest = vec![
            Button::new("route-copy")
                .ghost()
                .icon(Lucide::Copy)
                .accessibility_label(tr(p, "Copy as text", "Copiar como texto"))
                .tooltip(tr(p, "Copy as text", "Copiar como texto"))
                .disabled(copy.is_none())
                .on_click(move |_, _, cx| {
                    if let Some(t) = copy.clone() {
                        copy_text(t, cx);
                    }
                })
                .into_any_element(),
            h_flex()
                .gap_1p5()
                .items_center()
                .child(
                    widgets::switch("route-owners", owners, |v, cx| {
                        app::update_settings(cx, |s| s.network.owners = v)
                    })
                    .accessibility_label(tr(p, "Networks (AS)", "Redes (AS)")),
                )
                .child(div().text_sm().child(tr(p, "Networks (AS)", "Redes (AS)")))
                .child(widgets::why(
                    "owners",
                    tr(
                        p,
                        "Shows whose network each hop is in. The public addresses on the way are asked to Team Cymru's free service through your DNS. Applies from the next start.",
                        "Mostra de quem é a rede de cada salto. Os endereços públicos do caminho são consultados no serviço gratuito da Team Cymru pelo seu DNS. Vale a partir do próximo início.",
                    ),
                    cx,
                ))
                .into_any_element(),
        ];
        let bar = host_bar(&self.fields.host, self.go(running, cx), rest);
        let body = v_flex().child(bar).children(self.problem_line(cx));
        let Some((host, l)) = &self.route else {
            return scrolled(
                "net-route",
                body.child(empty(
                    Lucide::Route,
                    tr(
                        p,
                        "Every hop on the way to a host, measured once a second: where does it get slow, where do packets get lost?",
                        "Cada salto até um servidor, medido uma vez por segundo: onde fica lento, onde se perdem pacotes?",
                    ),
                    cx,
                )),
            );
        };
        let state = l.read(|r| {
            (
                r.ip,
                r.route.clone(),
                r.mapped,
                r.error.as_ref().map(|e| e.text(p)),
            )
        });
        let (ip, route, mapped, error) = state;
        if let Some(e) = error {
            return scrolled(
                "net-route",
                body.child(widgets::note(
                    &format!("{host}: {e}"),
                    widgets::Tone::Danger,
                    cx,
                )),
            );
        }
        let finding = if mapped {
            judge(&route)
        } else {
            Finding::Measuring
        };
        scrolled(
            "net-route",
            body.child(verdict(host, ip, &route, finding, cx))
                .child(table(&route, finding, narrow, cx)),
        )
    }

    // --- Ping --------------------------------------------------------------

    pub(super) fn ping_tab(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = pt(cx);
        let running = self.ping.as_ref().is_some_and(|(_, l)| l.running());
        let bar = host_bar(&self.fields.host, self.go(running, cx), Vec::new());
        let body = v_flex().child(bar).children(self.problem_line(cx));
        let Some((host, l)) = &self.ping else {
            return scrolled(
                "net-ping",
                body.child(empty(
                    Lucide::Activity,
                    tr(
                        p,
                        "Delay and loss, once a second. For a server that ignores ping, add a port: example.com:443.",
                        "Atraso e perda, uma vez por segundo. Se o servidor ignora ping, use uma porta: exemplo.com:443.",
                    ),
                    cx,
                )),
            );
        };
        let (ip, stats, error) =
            l.read(|s| (s.ip, s.stats.clone(), s.error.as_ref().map(|e| e.text(p))));
        if ip.is_none()
            && let Some(e) = error
        {
            return scrolled(
                "net-ping",
                body.child(widgets::note(
                    &format!("{host}: {e}"),
                    widgets::Tone::Danger,
                    cx,
                )),
            );
        }
        let t = cx.theme();
        let some = |v: u32| (stats.received > 0).then_some(v as f32);
        let ms = |v: Option<f32>| match v {
            Some(_) => format!("{} ms", millis(v)),
            None => millis(None),
        };
        let lost = stats.sent - stats.received;
        let loss_color = if lost == 0 { t.foreground } else { t.danger };
        let tiles = h_flex()
            .flex_wrap()
            .gap_2()
            .child(tile(
                tr(p, "Now", "Agora"),
                ms(stats.last.map(|v| v as f32)),
                t.foreground,
                cx,
            ))
            .child(tile(
                tr(p, "Average", "Média"),
                ms(stats.avg()),
                t.foreground,
                cx,
            ))
            .child(tile(
                tr(p, "Best", "Melhor"),
                ms(some(stats.min)),
                t.foreground,
                cx,
            ))
            .child(tile(
                tr(p, "Worst", "Pior"),
                ms(some(stats.max)),
                t.foreground,
                cx,
            ))
            .child(tile("Jitter", ms(stats.jitter()), t.foreground, cx))
            .child(tile(
                tr(p, "Lost", "Perda"),
                format!("{} ({lost}/{})", percent(stats.loss()), stats.sent),
                loss_color,
                cx,
            ));
        let who = match ip {
            Some(ip) if !host.contains(&ip.to_string()) => format!("{host}  ·  {ip}"),
            _ => host.clone(),
        };
        let text = format!(
            "{who}\r\n{}: {}\r\n{}: {}\r\nJitter: {}\r\n",
            tr(p, "Average", "Média"),
            ms(stats.avg()),
            tr(p, "Lost", "Perda"),
            percent(stats.loss()),
            ms(stats.jitter())
        );
        scrolled(
            "net-ping",
            body.child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(who),
                    )
                    .children(error.filter(|_| running).map(|e| {
                        h_flex()
                            .gap_1()
                            .text_sm()
                            .text_color(t.danger)
                            .child(Icon::new(Lucide::TriangleAlert).small())
                            .child(e)
                    }))
                    .child(
                        Button::new("ping-copy")
                            .ghost()
                            .small()
                            .icon(Lucide::Copy)
                            .accessibility_label(tr(p, "Copy", "Copiar"))
                            .tooltip(tr(p, "Copy", "Copiar"))
                            .on_click(move |_, _, cx| copy_text(text.clone(), cx)),
                    ),
            )
            .child(tiles)
            .child(chart(&stats, narrow, cx)),
        )
    }
}

fn bad_host(cx: &App) -> String {
    tr(
        pt(cx),
        "Type a name or an address, such as example.com or 192.0.2.1.",
        "Digite um nome ou endereço, como exemplo.com ou 192.0.2.1.",
    )
    .to_string()
}

/// The answer above the table: good, or where it gets worse.
fn verdict(
    host: &str,
    ip: Option<std::net::IpAddr>,
    route: &Route,
    finding: Finding,
    cx: &App,
) -> Div {
    let t = cx.theme();
    let p = pt(cx);
    let (icon, color) = match finding {
        Finding::Measuring => (Lucide::Activity, t.primary),
        Finding::Good => (Lucide::CircleCheck, t.success),
        Finding::Slow(..) | Finding::Silent(_) => (Lucide::TriangleAlert, t.warning),
        Finding::Loss(..) => (Lucide::TriangleAlert, t.danger),
    };
    let (title, line) = finding.text(route, p);
    let to = match ip {
        Some(ip) if ip.to_string() != host => format!("{host} · {ip}"),
        _ => host.to_string(),
    };
    let line = if line.is_empty() {
        to
    } else {
        format!("{to} · {line}")
    };
    h_flex()
        .w_full()
        .gap_3()
        .px_4()
        .py_3()
        .rounded(px(12.))
        .bg(color.opacity(0.12))
        .child(Icon::new(icon).with_size(px(20.)).text_color(color))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .whitespace_normal()
                        .child(title),
                )
                .child(widgets::muted(line, cx)),
        )
}

fn table(route: &Route, finding: Finding, narrow: bool, cx: &App) -> Div {
    let t = cx.theme();
    let p = pt(cx);
    let cell = |w: f32| div().flex_none().w(px(w)).text_right();
    let top = route
        .hops
        .iter()
        .flat_map(|h| h.stats.recent.iter().flatten())
        .copied()
        .max()
        .unwrap_or(1);
    let head = h_flex()
        .px_3()
        .py_1p5()
        .gap_2()
        .text_xs()
        .text_color(t.muted_foreground)
        .border_b_1()
        .border_color(t.border)
        .child(cell(20.).child("#"))
        .child(div().flex_1().min_w_0().child(tr(p, "Host", "Servidor")))
        .child(cell(46.).child(tr(p, "Loss", "Perda")))
        .child(cell(46.).child(tr(p, "Avg", "Média")))
        .when(!narrow, |d| {
            d.child(cell(46.).child(tr(p, "Best", "Melhor")))
                .child(cell(46.).child(tr(p, "Worst", "Pior")))
                .child(cell(46.).child("Jitter"))
        })
        .child(cell(46.).child(tr(p, "Now", "Agora")))
        .when(!narrow, |d| {
            d.child(
                div()
                    .flex_none()
                    .w(px(130.))
                    .pl_3()
                    .text_right()
                    .child(tr(p, "Latest", "Últimos")),
            )
        });
    let hurt = |i: usize| match finding {
        Finding::Loss(first, _) => i >= first,
        _ => false,
    };
    let slow = |i: usize| matches!(finding, Finding::Slow(at, _) if at == i);
    widgets::card(cx)
        .child(head)
        .children(route.hops.iter().enumerate().map(|(i, h)| {
            let s = &h.stats;
            let some = |v: u32| (s.received > 0).then_some(v as f32);
            let loss_color = if h.addr.is_none() || s.loss() == 0.0 {
                t.muted_foreground
            } else if hurt(i) {
                t.danger
            } else {
                t.foreground
            };
            h_flex()
                .px_3()
                .py_1p5()
                .gap_2()
                .text_sm()
                .border_b_1()
                .border_color(t.border.opacity(0.7))
                .when(
                    slow(i) || matches!(finding, Finding::Loss(f, _) if f == i),
                    |d| d.bg(t.warning.opacity(0.10)),
                )
                .child(
                    cell(20.)
                        .text_color(t.muted_foreground)
                        .child(h.ttl.to_string()),
                )
                .child(hop_name(h, i, cx))
                .child(cell(46.).text_color(loss_color).child(if h.addr.is_none() {
                    "–".to_string()
                } else {
                    percent(s.loss())
                }))
                .child(cell(46.).child(millis(s.avg())))
                .when(!narrow, |d| {
                    d.child(cell(46.).child(millis(some(s.min))))
                        .child(cell(46.).child(millis(some(s.max))))
                        .child(cell(46.).child(millis(s.jitter())))
                })
                .child(cell(46.).child(millis(s.last.map(|v| v as f32))))
                .when(!narrow, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .w(px(130.))
                            .pl_3()
                            .child(small_chart(&s.recent, top, cx)),
                    )
                })
        }))
}

/// Name above, address and network below; a click copies the address.
fn hop_name(h: &Hop, i: usize, cx: &App) -> AnyElement {
    let t = cx.theme();
    let p = pt(cx);
    let Some(ip) = h.addr else {
        return div()
            .flex_1()
            .min_w_0()
            .text_color(t.muted_foreground)
            .child(tr(p, "does not answer", "não responde"))
            .into_any_element();
    };
    let name = h.name.clone().filter(|n| !n.is_empty());
    let mut under: Vec<String> = Vec::new();
    if name.is_some() {
        under.push(ip.to_string());
    }
    under.extend(h.owner.clone().filter(|o| !o.is_empty()));
    if !h.others.is_empty() {
        under.push(format!("+{}", h.others.len()));
    }
    let address = ip.to_string();
    v_flex()
        .id(("hop", i))
        .flex_1()
        .min_w_0()
        .cursor_pointer()
        .child(
            div()
                .truncate()
                .child(name.unwrap_or_else(|| ip.to_string())),
        )
        .when(!under.is_empty(), |d| {
            d.child(
                div()
                    .text_xs()
                    .truncate()
                    .text_color(t.muted_foreground)
                    .child(under.join("  ·  ")),
            )
        })
        .on_click(move |_, _, cx| copy_text(address.clone(), cx))
        .into_any_element()
}

/// The last probes of one hop: a bar for each, and a full red one where a
/// probe got lost. Every hop uses the same scale.
fn small_chart(samples: &VecDeque<Option<u32>>, top: u32, cx: &App) -> impl IntoElement + use<> {
    let t = cx.theme();
    let (line, lost) = (t.primary, t.danger);
    let n = samples.len().min(SMALL);
    let data: Vec<Option<u32>> = samples.iter().skip(samples.len() - n).copied().collect();
    canvas(
        |_, _, _| (),
        move |b, (), window, _| {
            let step = b.size.width / SMALL as f32;
            for (i, v) in data.iter().enumerate() {
                let x = b.right() - step * (data.len() - i) as f32;
                let (h, color) = match v {
                    Some(ms) => (
                        (b.size.height * (*ms as f32 / top.max(1) as f32)).max(px(2.)),
                        line,
                    ),
                    None => (b.size.height, lost),
                };
                let bar = Bounds::new(
                    point(x, b.bottom() - h),
                    size((step - px(1.)).max(px(1.)), h),
                );
                window.paint_quad(fill(bar, color));
            }
        },
    )
    .w_full()
    .h(px(20.))
}

fn tile(label: &str, value: String, color: Hsla, cx: &App) -> Div {
    let t = cx.theme();
    widgets::card(cx)
        .flex_1()
        .min_w(px(110.))
        .px_3()
        .py_2()
        .child(
            div()
                .text_xs()
                .text_color(t.muted_foreground)
                .child(label.to_string()),
        )
        .child(
            div()
                .text_lg()
                .truncate()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(color)
                .child(value),
        )
}

/// The last two minutes, one bar a second; the value shows on hover.
fn chart(stats: &Stats, narrow: bool, cx: &App) -> Div {
    let t = cx.theme();
    let p = pt(cx);
    let slots = if narrow { RECENT / 2 } else { RECENT };
    let n = stats.recent.len().min(slots);
    let data: Vec<Option<u32>> = stats
        .recent
        .iter()
        .skip(stats.recent.len() - n)
        .copied()
        .collect();
    let top = nice(data.iter().flatten().copied().max().unwrap_or(1));
    let bars = (0..slots).map(|i| {
        // The newest at the right end; empty slots wait on the left.
        let sample = (i + n)
            .checked_sub(slots)
            .and_then(|k| data.get(k))
            .copied();
        let ago = slots - 1 - i;
        let slot = div()
            .id(("probe", i))
            .flex_1()
            .h_full()
            .px(px(0.5))
            .flex()
            .flex_col()
            .justify_end();
        let Some(v) = sample else {
            return slot.into_any_element();
        };
        let text = match v {
            Some(ms) => format!("{} ms · -{ago} s", millis(Some(ms as f32))),
            None => format!("{} · -{ago} s", tr(p, "lost", "perdido")),
        };
        let (h, color) = match v {
            Some(ms) => ((ms as f32 / top as f32).clamp(0.02, 1.0), t.primary),
            None => (1.0, t.danger),
        };
        slot.hover(|d| d.bg(t.secondary))
            .child(div().w_full().h(relative(h)).rounded_t(px(2.)).bg(color))
            .tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
            .into_any_element()
    });
    let label = |s: String| div().text_xs().text_color(t.muted_foreground).child(s);
    let legend = |color: Hsla, s: &str| {
        h_flex()
            .gap_1()
            .child(div().size(px(8.)).rounded(px(2.)).bg(color))
            .child(label(s.to_string()))
    };
    widgets::card(cx)
        .p_3()
        .gap_2()
        .child(
            h_flex()
                .gap_3()
                .child(div().flex_1().child(label(format!("{top} ms"))))
                .child(legend(t.primary, tr(p, "answer", "resposta")))
                .child(legend(t.danger, tr(p, "lost", "perdido"))),
        )
        .child(
            div()
                .flex()
                .w_full()
                .h(px(150.))
                .border_t_1()
                .border_b_1()
                .border_color(t.border)
                .children(bars),
        )
        .child(
            h_flex()
                .child(div().flex_1().child(label(if pt(cx) {
                    format!("{} min atrás", slots / 60)
                } else {
                    format!("{} min ago", slots / 60)
                })))
                .child(label(tr(p, "now", "agora").to_string())),
        )
}

/// A round number at or above `v`, for the top of the scale.
fn nice(v: u32) -> u32 {
    let mut unit = 1;
    loop {
        for step in [1, 2, 5] {
            if v <= step * unit {
                return (step * unit).max(5);
            }
        }
        unit *= 10;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn scale_ends_on_a_round_number() {
        for (v, top) in [(0, 5), (3, 5), (12, 20), (20, 20), (21, 50), (340, 500)] {
            assert_eq!(super::nice(v), top);
        }
        assert_eq!(super::nice(1999), 2000);
    }
}
