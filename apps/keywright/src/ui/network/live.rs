//! The live route (what traceroute and MTR show) and the live ping.

use std::collections::VecDeque;

use gpui_kit::component::Disableable as _;
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use keywright_core::route::{Finding, Hop, RECENT, Route, Stats, judge, millis, percent};
use keywright_core::tools;
use keywright_core::watch::Item;

use super::*;
use crate::ui::chart;
use crate::ui::theme::hex;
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
        self.rested.retain(|t| *t != Tab::Route);
        self.hop = None;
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
        self.rested.retain(|t| *t != Tab::Ping);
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

    pub(super) fn route_tab(
        &self,
        narrow: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = pt(cx);
        let as_table = cx.global::<Keywright>().settings.network.route_table;
        let running = self.route.as_ref().is_some_and(|(_, l)| l.running());
        let owners = cx.global::<Keywright>().settings.network.owners;
        let copy = self
            .route
            .as_ref()
            .map(|(h, l)| l.read(|r| r.route.text(h)));
        let rest = vec![
            widgets::segments(
                "route-view",
                &[
                    ("path", tr(p, "Path", "Caminho")),
                    ("table", tr(p, "Table", "Tabela")),
                ],
                if as_table { "table" } else { "path" },
                cx,
                |v, cx| app::update_settings(cx, |s| s.network.route_table = v == "table"),
            )
            .into_any_element(),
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
        let body = v_flex()
            .child(bar)
            .children(self.problem_line(cx))
            .children(self.rested_line(cx));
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
        let body = body.child(verdict(host, ip, &route, finding, cx));
        if as_table {
            return scrolled(
                "net-route",
                body.child(self.table(&route, finding, narrow, cx)),
            );
        }
        // The hop to look at: the chosen one, where it gets worse, the host.
        let chosen = self
            .hop
            .and_then(|ttl| route.hops.iter().position(|h| h.ttl == ttl))
            .or(match finding {
                Finding::Loss(i, _) | Finding::Slow(i, _) => Some(i),
                _ => route.hops.iter().rposition(|h| h.addr.is_some()),
            });
        let details = chosen
            .and_then(|i| route.hops.get(i))
            .map(|h| self.hop_card(h, narrow, cx));
        scrolled(
            "net-route",
            body.child(self.path(&route, finding, chosen, window, cx))
                .children(details),
        )
    }

    /// The way as a line of stops, in as many rows as it needs.
    fn path(
        &self,
        route: &Route,
        finding: Finding,
        chosen: Option<usize>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let l = theme::look(cx);
        let t = cx.theme().clone();
        let room =
            f32::from(window.viewport_size().width) - if self.host.is_some() { 250. } else { 60. };
        // In one row while the names still have room.
        let all = route.hops.len() + 1;
        let per_row = if room / all as f32 >= 86. {
            all.max(((room / 124.) as usize).max(3))
        } else {
            ((room / 104.) as usize).clamp(3, 11)
        };
        let bad = hex(l.c.bad);
        let line = l.accent().opacity(0.55);
        let total = route.hops.len();
        let done = route.reached.is_some();
        // The delay each stop adds to the last one that answered.
        let mut before = 0f32;
        let mut stops: Vec<AnyElement> = Vec::new();
        stops.push(
            stop_shape(
                Icon::new(Lucide::Monitor)
                    .with_size(px(18.))
                    .into_any_element(),
                Shape {
                    fill: l.quiet().into(),
                    edge: l.edge(),
                    ink: t.foreground,
                    left: None,
                    right: Some((line, false)),
                },
                "",
                tr(p, "This PC", "Este PC").to_string(),
                String::new(),
                t.muted_foreground,
                &t,
            )
            .into_any_element(),
        );
        for (i, h) in route.hops.iter().enumerate() {
            let s = &h.stats;
            let silent = h.addr.is_none();
            let hurt = matches!(finding, Finding::Loss(first, _) if i >= first) && !silent;
            let slow = matches!(finding, Finding::Slow(at, _) if at == i);
            let last = i + 1 == total;
            let on = chosen == Some(i);
            let more = s.avg().map(|a| {
                let more = a - before;
                before = before.max(a);
                more
            });
            let color = if hurt {
                bad
            } else if slow {
                t.warning
            } else {
                l.accent()
            };
            let icon = if last && done {
                Icon::new(Lucide::Server)
                    .with_size(px(18.))
                    .into_any_element()
            } else {
                div().child(h.ttl.to_string()).into_any_element()
            };
            // The piece of line that brings here tells where it gets worse.
            let arriving = if hurt { bad } else { line };
            let leaving = match finding {
                Finding::Loss(first, _) if i + 1 >= first => bad,
                _ => line,
            };
            let name = match (&h.name, h.addr) {
                (Some(n), _) if !n.is_empty() => n.split('.').next().unwrap_or(n).to_string(),
                (_, Some(ip)) => ip.to_string(),
                _ => tr(p, "silent", "calado").to_string(),
            };
            let under = if silent {
                String::new()
            } else if s.loss() > 0. {
                format!("{} ms · {}", millis(s.avg()), percent(s.loss()))
            } else {
                format!("{} ms", millis(s.avg()))
            };
            let above = match more {
                Some(m) if m >= 0.95 => format!("+{m:.0} ms"),
                _ => String::new(),
            };
            let shape = Shape {
                fill: if on {
                    l.gradient()
                } else if silent {
                    transparent_black().into()
                } else {
                    color.opacity(0.20).into()
                },
                edge: if silent {
                    t.muted_foreground.opacity(0.5)
                } else {
                    color
                },
                ink: if on { hex(l.c.on_accent) } else { t.foreground },
                left: Some((arriving, hurt)),
                right: (!last || !done).then_some((leaving, leaving == bad || last)),
            };
            let (ttl, me, menu_for) = (h.ttl, cx.weak_entity(), h.clone());
            let label = format!("{} {}: {name}, {under}", tr(p, "Hop", "Salto"), h.ttl);
            stops.push(
                stop_shape(
                    icon,
                    shape,
                    &above,
                    name,
                    under,
                    if hurt && s.loss() > 0. {
                        bad
                    } else {
                        t.muted_foreground
                    },
                    &t,
                )
                .id(("stop", i))
                .role(Role::Button)
                .aria_label(label)
                .cursor_pointer()
                .rounded(l.small_radius())
                .when(on, |d| d.bg(l.soft_accent()))
                .when(!on, |d| d.hover(|d| d.bg(t.list_hover)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.hop = Some(ttl);
                    cx.notify();
                }))
                .context_menu(move |menu, _, cx| hop_menu(menu, &menu_for, me.clone(), cx))
                .into_any_element(),
            );
        }
        let mut rows = v_flex().p_3().gap_3();
        let mut stops = stops.into_iter().peekable();
        while stops.peek().is_some() {
            let row: Vec<AnyElement> = stops.by_ref().take(per_row).collect();
            let blank = per_row.saturating_sub(row.len());
            let short = total < per_row;
            rows = rows.child(
                h_flex()
                    .items_start()
                    .children(row.into_iter().map(|e| div().flex_1().min_w_0().child(e)))
                    .when(!short, |d| {
                        d.children((0..blank).map(|_| div().flex_1().min_w_0()))
                    }),
            );
        }
        widgets::card(cx).child(rows)
    }

    /// Everything about one hop, and what to do with it.
    fn hop_card(&self, h: &Hop, narrow: bool, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let t = cx.theme().clone();
        let s = &h.stats;
        let head = format!("{} {}", tr(p, "Hop", "Salto"), h.ttl);
        let Some(ip) = h.addr else {
            return widgets::card(cx).p_4().gap_1().child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(format!("{head} · {}", tr(p, "does not answer", "não responde"))),
            ).child(widgets::muted(
                tr(
                    p,
                    "Many routers ignore these probes. It matters only when the ones after it lose packets too.",
                    "Muitos roteadores ignoram essas sondas. Só importa quando os seguintes também perdem pacotes.",
                ),
                cx,
            ));
        };
        let name = h.name.clone().filter(|n| !n.is_empty());
        let mut under: Vec<String> = Vec::new();
        if name.is_some() {
            under.push(ip.to_string());
        }
        under.extend(h.owner.clone().filter(|o| !o.is_empty()));
        if !h.others.is_empty() {
            let more: Vec<String> = h.others.iter().map(ToString::to_string).collect();
            under.push(format!("{} {}", tr(p, "also", "também"), more.join(", ")));
        }
        let title = name.unwrap_or_else(|| ip.to_string());
        let address = ip.to_string();
        let action = |id: &'static str, icon: Lucide, label: &'static str| {
            Button::new(id)
                .ghost()
                .small()
                .icon(icon)
                .accessibility_label(label)
                .tooltip(label)
        };
        let (a, b, c, d) = (
            address.clone(),
            address.clone(),
            address.clone(),
            title.clone(),
        );
        let buttons =
            h_flex()
                .flex_shrink_0()
                .child(
                    action(
                        "hop-copy",
                        Lucide::Copy,
                        tr(p, "Copy the address", "Copiar o endereço"),
                    )
                    .on_click(move |_, _, cx| copy_text(address.clone(), cx)),
                )
                .child(
                    action(
                        "hop-ping",
                        Lucide::Activity,
                        tr(p, "Ping only this one", "Ping só neste"),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.use_host(Tab::Ping, &a, window, cx)
                    })),
                )
                .child(
                    action(
                        "hop-dns",
                        Lucide::Globe,
                        tr(p, "Ask DNS about it", "Consultar no DNS"),
                    )
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.use_host(Tab::Dns, &b, window, cx)
                    })),
                )
                .child(
                    action("hop-watch", Lucide::Radar, tr(p, "Watch it", "Vigiar"))
                        .on_click(move |_, _, cx| watch_host(&d, &c, cx)),
                );
        let some = |v: u32| (s.received > 0).then_some(v as f32);
        let value = |label: &'static str, v: String, color: Hsla| {
            v_flex()
                .min_w(px(58.))
                .child(widgets::muted(label, cx))
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(theme::tabular())
                        .text_color(color)
                        .child(v),
                )
        };
        let ink = t.foreground;
        let ms = |v: Option<f32>| match v {
            Some(_) => format!("{} ms", millis(v)),
            None => millis(None),
        };
        let values = h_flex()
            .flex_wrap()
            .gap_x_5()
            .gap_y_2()
            .child(value(
                tr(p, "Now", "Agora"),
                ms(s.last.map(|v| v as f32)),
                ink,
            ))
            .child(value(tr(p, "Average", "Média"), ms(s.avg()), ink))
            .child(value(tr(p, "Best", "Melhor"), ms(some(s.min)), ink))
            .child(value(tr(p, "Worst", "Pior"), ms(some(s.max)), ink))
            .child(value("Jitter", ms(s.jitter()), ink))
            .child(value(
                tr(p, "Lost", "Perda"),
                format!("{} ({}/{})", percent(s.loss()), s.sent - s.received, s.sent),
                if s.loss() > 0. { t.danger } else { ink },
            ));
        widgets::card(cx)
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .gap_3()
                    .items_center()
                    .child(widgets::chip(Lucide::Route, Hue::Network, 32.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(format!("{head} · {title}")),
                            )
                            .when(!under.is_empty(), |d| {
                                d.child(widgets::muted(under.join("  ·  "), cx).truncate())
                            }),
                    )
                    .child(buttons),
            )
            .child(values)
            .child(history(
                s,
                if narrow { RECENT / 2 } else { RECENT },
                120.,
                cx,
            ))
    }

    /// Goes to another tool with a host from this one, and starts it.
    fn use_host(&mut self, tab: Tab, host: &str, window: &mut Window, cx: &mut Context<Self>) {
        self.fields
            .host
            .update(cx, |f, cx| f.set_value(host.to_string(), window, cx));
        self.pick(tab, window, cx);
        self.start(host, cx);
    }

    // --- Ping --------------------------------------------------------------

    pub(super) fn ping_tab(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = pt(cx);
        let running = self.ping.as_ref().is_some_and(|(_, l)| l.running());
        let bar = host_bar(&self.fields.host, self.go(running, cx), Vec::new());
        let body = v_flex()
            .child(bar)
            .children(self.problem_line(cx))
            .children(self.rested_line(cx));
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
            .child(widgets::card(cx).p_4().child(history(
                &stats,
                if narrow { RECENT / 2 } else { RECENT },
                170.,
                cx,
            ))),
        )
    }

    fn table(&self, route: &Route, finding: Finding, narrow: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.theme().clone();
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
        let me = cx.weak_entity();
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
                let (me, menu_for) = (me.clone(), h.clone());
                h_flex()
                    .id(("hop-row", i))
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
                    .context_menu(move |menu, _, cx| hop_menu(menu, &menu_for, me.clone(), cx))
            }))
    }
}

/// How a stop of the path looks.
struct Shape {
    fill: Background,
    edge: Hsla,
    ink: Hsla,
    /// The pieces of line before and after it: colour, and dashed.
    left: Option<(Hsla, bool)>,
    right: Option<(Hsla, bool)>,
}

/// A circle on a line, what the stop adds above it, its name below.
fn stop_shape(
    icon: AnyElement,
    shape: Shape,
    above: &str,
    name: String,
    under: String,
    under_color: Hsla,
    t: &gpui_kit::component::Theme,
) -> Div {
    const SIZE: f32 = 42.;
    let piece = |c: Hsla, dashed: bool| {
        div()
            .absolute()
            .top(px(SIZE / 2. - 1.))
            .h(px(0.))
            .border_t_2()
            .border_color(c)
            .when(dashed, |d| d.border_dashed())
    };
    let half = relative(0.5);
    v_flex()
        .w_full()
        .px_1()
        .py_1p5()
        .gap_1()
        .items_center()
        .child(
            div()
                .h(px(16.))
                .text_xs()
                .font_features(theme::tabular())
                .text_color(t.muted_foreground)
                .child(above.to_string()),
        )
        .child(
            div()
                .relative()
                .w_full()
                .h(px(SIZE))
                .flex()
                .justify_center()
                .children(
                    shape.left.map(|(c, dashed)| {
                        piece(c, dashed).left(px(-4.)).w(half).pr(px(SIZE / 2.))
                    }),
                )
                .children(
                    shape
                        .right
                        .map(|(c, dashed)| piece(c, dashed).right(px(-4.)).w(half)),
                )
                .child(
                    div()
                        .relative()
                        .size(px(SIZE))
                        .rounded_full()
                        // Hides the line behind a see-through circle.
                        .bg(t.background)
                        .child(
                            div()
                                .size_full()
                                .rounded_full()
                                .border_2()
                                .border_color(shape.edge)
                                .bg(shape.fill)
                                .text_color(shape.ink)
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(icon),
                        ),
                ),
        )
        .child(
            div()
                .w_full()
                .text_xs()
                .text_center()
                .truncate()
                .font_weight(FontWeight::MEDIUM)
                .child(name),
        )
        .child(
            div()
                .w_full()
                .h(px(16.))
                .text_xs()
                .text_center()
                .truncate()
                .font_features(theme::tabular())
                .text_color(under_color)
                .child(under),
        )
}

/// Right click on a hop.
fn hop_menu(
    menu: PopupMenu,
    h: &Hop,
    view: WeakEntity<NetworkView>,
    cx: &mut Context<PopupMenu>,
) -> PopupMenu {
    let p = pt(cx);
    let Some(ip) = h.addr.map(|a| a.to_string()) else {
        return menu;
    };
    let name = h.name.clone().filter(|n| !n.is_empty());
    let go = |tab: Tab, host: String| {
        let view = view.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let _ = view.update(cx, |v, cx| v.use_host(tab, &host, window, cx));
        }
    };
    let copy = ip.clone();
    let (watched, label) = (ip.clone(), name.clone().unwrap_or_else(|| ip.clone()));
    let mut menu = menu.item(
        PopupMenuItem::new(tr(p, "Copy the address", "Copiar o endereço"))
            .icon(Lucide::Copy)
            .on_click(move |_, _, cx| copy_text(copy.clone(), cx)),
    );
    if let Some(n) = name {
        menu = menu.item(
            PopupMenuItem::new(tr(p, "Copy the name", "Copiar o nome"))
                .on_click(move |_, _, cx| copy_text(n.clone(), cx)),
        );
    }
    menu.separator()
        .item(
            PopupMenuItem::new(tr(p, "Ping only this one", "Ping só neste"))
                .icon(Lucide::Activity)
                .on_click(go(Tab::Ping, ip.clone())),
        )
        .item(
            PopupMenuItem::new(tr(p, "Ask DNS about it", "Consultar no DNS"))
                .icon(Lucide::Globe)
                .on_click(go(Tab::Dns, ip)),
        )
        .item(
            PopupMenuItem::new(tr(p, "Watch it", "Vigiar"))
                .icon(Lucide::Radar)
                .on_click(move |_, _, cx| watch_host(&label, &watched, cx)),
        )
}

/// Puts an address among the watched servers, and says so.
fn watch_host(name: &str, address: &str, cx: &mut App) {
    let p = pt(cx);
    let w = &cx.global::<Keywright>().settings.network.watch;
    let known = w.items.iter().any(|i| i.target == address);
    let full = w.items.len() >= keywright_core::settings::MAX_WATCHED;
    let said = if known {
        tr(p, "Already being watched", "Já está sendo vigiado")
    } else if full {
        tr(
            p,
            "The list of servers is full",
            "A lista de servidores está cheia",
        )
    } else {
        let item = Item {
            name: if name == address {
                String::new()
            } else {
                name.to_string()
            },
            target: address.to_string(),
        };
        app::update_settings(cx, |s| {
            let w = &mut s.network.watch;
            w.enabled |= w.items.is_empty();
            w.items.push(item);
        });
        tr(
            p,
            "Added to the watched servers",
            "Adicionado aos servidores vigiados",
        )
    };
    crate::ui::osd::show(said, cx);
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
        .rounded(crate::ui::theme::look(cx).radius())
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

/// The last probes of one hop. Every hop uses the same scale.
fn small_chart(samples: &VecDeque<Option<u32>>, top: u32, cx: &App) -> Div {
    let data = samples.iter().map(|v| v.map(|x| x as f32)).collect();
    chart::draw(data, SMALL, top as f32, cx).h(px(20.))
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

/// The last probes, one a second, with the scale and what each one was
/// under the pointer.
fn history(stats: &Stats, slots: usize, height: f32, cx: &App) -> Div {
    let t = cx.theme();
    let p = pt(cx);
    let n = stats.recent.len().min(slots);
    let data: Vec<Option<f32>> = stats
        .recent
        .iter()
        .skip(stats.recent.len() - n)
        .map(|v| v.map(|x| x as f32))
        .collect();
    let top = chart::nice(data.iter().flatten().copied().fold(1., f32::max));
    let any_lost = data.iter().any(Option::is_none);
    let texts = (0..slots).map(|i| {
        // The newest at the right end; empty slots wait on the left.
        let sample = (i + n)
            .checked_sub(slots)
            .and_then(|k| data.get(k))
            .copied();
        let ago = slots - 1 - i;
        let slot = div().id(("probe", i)).flex_1().h_full().rounded(px(2.));
        let Some(v) = sample else {
            return slot.into_any_element();
        };
        let text = match v {
            Some(ms) => format!("{} ms · -{ago} s", millis(Some(ms))),
            None => format!("{} · -{ago} s", tr(p, "lost", "perdido")),
        };
        slot.hover(|d| d.bg(t.foreground.opacity(0.14)))
            .tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
            .into_any_element()
    });
    let label = |s: String| {
        div()
            .text_xs()
            .font_features(theme::tabular())
            .text_color(t.muted_foreground)
            .child(s)
    };
    let guide = |at: f32| {
        div()
            .absolute()
            .left_0()
            .right_0()
            .top(relative(at))
            .h(px(1.))
            .bg(t.border)
    };
    let picture = chart::draw(data.clone(), slots, top, cx)
        .h(px(height))
        .child(guide(0.))
        .child(guide(0.5))
        .child(guide(1.))
        .child(
            div()
                .absolute()
                .inset_0()
                .flex()
                .children(texts.collect::<Vec<_>>()),
        );
    v_flex()
        .w_full()
        .gap_1()
        .child(
            h_flex()
                .child(div().flex_1().child(label(format!("{top:.0} ms"))))
                .when(any_lost, |d| {
                    d.child(
                        h_flex()
                            .gap_1()
                            .items_center()
                            .child(div().w(px(3.)).h(px(10.)).rounded(px(1.)).bg(t.danger))
                            .child(label(tr(p, "lost", "perdido").to_string())),
                    )
                }),
        )
        .child(picture)
        .child(
            h_flex()
                .child(div().flex_1().child(label(if slots < 60 {
                    format!("-{slots} s")
                } else if p {
                    format!("{} min atrás", slots / 60)
                } else {
                    format!("{} min ago", slots / 60)
                })))
                .child(label(tr(p, "now", "agora").to_string())),
        )
}
