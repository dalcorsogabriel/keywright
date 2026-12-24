//! This PC on the network: is it working, which addresses does it have.

use std::net::IpAddr;

use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use keywright_core::diag;
use keywright_core::net::Kind;

use super::*;
use crate::win::app::{self, PublicIp};
use crate::win::shell;
use crate::win::tasks::Check;

fn kind_icon(k: Kind) -> Lucide {
    match k {
        Kind::WiFi => Lucide::Wifi,
        Kind::Ethernet => Lucide::EthernetPort,
        _ => Lucide::Network,
    }
}

impl NetworkView {
    pub(super) fn overview(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = pt(cx);
        let mut cards: Vec<AnyElement> = self
            .adapters
            .iter()
            .enumerate()
            .map(|(i, a)| adapter(i, a, cx).into_any_element())
            .collect();
        // Next to the adapter in use, which comes first.
        cards.insert(cards.len().min(1), public_ip(cx).into_any_element());
        // Two columns, filled one card at a time; one when there is no room.
        let columns = if narrow { 1 } else { 2 };
        let mut lists: Vec<Vec<AnyElement>> = (0..columns).map(|_| Vec::new()).collect();
        for (i, c) in cards.into_iter().enumerate() {
            lists[i % columns].push(c);
        }
        let foot = h_flex()
            .gap_1()
            .flex_wrap()
            .child(div().flex_1().child(widgets::muted(
                format!(
                    "{} · {}",
                    self.host_name,
                    tr(
                        p,
                        "click a value to copy it",
                        "clique num valor para copiar"
                    )
                ),
                cx,
            )))
            .child(
                Button::new("net-flush")
                    .ghost()
                    .small()
                    .icon(Lucide::BrushCleaning)
                    .label(tr(p, "Clear DNS cache", "Limpar cache DNS"))
                    .on_click(|_, _, cx| {
                        cx.defer(|cx| {
                            app::run_reported(
                                "system.flush_dns",
                                keywright_core::usage::Via::Menu,
                                cx,
                            )
                        });
                    }),
            )
            .child(
                Button::new("net-ms")
                    .ghost()
                    .small()
                    .icon(IconName::Settings)
                    .label(tr(p, "Windows settings", "Configurações do Windows"))
                    .on_click(|_, _, _| shell::open_str("ms-settings:network")),
            )
            .child(
                Button::new("net-refresh")
                    .ghost()
                    .small()
                    .icon(Lucide::RefreshCw)
                    .accessibility_label(tr(p, "Refresh", "Atualizar"))
                    .tooltip(tr(p, "Refresh (Ctrl+R)", "Atualizar (Ctrl+R)"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.refresh();
                        cx.notify();
                    })),
            );
        scrolled(
            "net-overview",
            v_flex()
                .child(check(cx))
                .child(
                    h_flex().items_start().gap_3().children(
                        lists
                            .into_iter()
                            .map(|l| v_flex().flex_1().min_w_0().gap_3().children(l)),
                    ),
                )
                .child(foot),
        )
    }
}

/// "Is it the internet or is it me?"
fn check(cx: &App) -> Div {
    let t = cx.theme();
    let p = pt(cx);
    let st = cx.global::<Keywright>();
    let running = matches!(st.check, Check::Running);
    let (icon, color, title, line) = match &st.check {
        Check::Never => (
            Lucide::Stethoscope,
            t.primary,
            tr(
                p,
                "Is it the internet or is it me?",
                "É a internet ou sou eu?",
            ),
            String::new(),
        ),
        Check::Running => (
            Lucide::Stethoscope,
            t.primary,
            tr(p, "Testing…", "Testando…"),
            tr(p, "Up to 10 seconds.", "Até 10 segundos.").to_string(),
        ),
        Check::Done(when, probe) => {
            let v = diag::judge(probe);
            let (icon, color) = if v.is_good() {
                (Lucide::CircleCheck, t.success)
            } else {
                (Lucide::TriangleAlert, t.warning)
            };
            let ago = crate::ui::settings::ago(*when, p);
            let line = match v.advice(p) {
                "" => ago,
                advice => format!("{advice} · {ago}"),
            };
            (icon, color, v.title(p), line)
        }
    };
    let button = Button::new("chk-run")
        .primary()
        .small()
        .loading(running)
        .label(if matches!(st.check, Check::Done(..)) {
            tr(p, "Test again", "Testar de novo")
        } else {
            tr(p, "Test", "Testar")
        })
        .on_click(|_, _, cx| cx.defer(tasks::start_check));
    let head = h_flex()
        .p_4()
        .gap_3()
        .items_center()
        .child(Icon::new(icon).with_size(px(22.)).text_color(color))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(
                    h_flex()
                        .gap_1()
                        .child(
                            div()
                                .font_weight(FontWeight::SEMIBOLD)
                                .whitespace_normal()
                                .child(title),
                        )
                        .child(widgets::why(
                            "chk",
                            tr(
                                p,
                                "Tests your adapter and router, then 1.1.1.1 and www.msftconnecttest.com, only when you press the button. Nothing about you is sent.",
                                "Testa seu adaptador e roteador, depois o 1.1.1.1 e o www.msftconnecttest.com, só quando você aperta o botão. Nada sobre você é enviado.",
                            ),
                            cx,
                        )),
                )
                .when(!line.is_empty(), |d| d.child(widgets::muted(line, cx))),
        )
        .child(button);
    let mut c = widgets::card(cx).child(head);
    if let Check::Done(_, probe) = &st.check {
        let lines = diag::lines(probe, p);
        let mut copy = String::new();
        for l in &lines {
            copy.push_str(&format!("{}: {}\r\n", l.label, l.value));
        }
        // The links of the chain, from this PC to the web.
        c = c.child(
            div()
                .id("chk-lines")
                .flex()
                .flex_wrap()
                .border_t_1()
                .border_color(t.border)
                .cursor_pointer()
                .hover(|d| d.bg(t.list_hover))
                .children(lines.into_iter().map(|l| {
                    let (mark, color) = match l.ok {
                        Some(true) => ("✓", t.success),
                        Some(false) => ("✗", t.danger),
                        None => ("–", t.muted_foreground),
                    };
                    v_flex()
                        .flex_1()
                        .min_w(px(124.))
                        .px_4()
                        .py_2()
                        .child(
                            h_flex()
                                .gap_1()
                                .text_xs()
                                .text_color(t.muted_foreground)
                                .child(div().text_color(color).child(mark))
                                .child(l.label),
                        )
                        .child(div().text_sm().whitespace_normal().child(l.value))
                }))
                .on_click(move |_, _, cx| copy_text(copy.clone(), cx)),
        );
    }
    c
}

/// The address the internet sees, asked only when the user wants it.
fn public_ip(cx: &App) -> Div {
    let p = pt(cx);
    let now = &cx.global::<Keywright>().public_ip;
    let loading = *now == PublicIp::Loading;
    let line = match now {
        PublicIp::Known(ip) => copy_line("pub-ip", "IP", ip.clone(), cx).into_any_element(),
        PublicIp::Failed(e) => div()
            .px_2()
            .child(widgets::muted(e.clone(), cx))
            .into_any_element(),
        _ => div()
            .px_2()
            .child(widgets::muted(
                tr(p, "Not looked up yet.", "Ainda não consultado."),
                cx,
            ))
            .into_any_element(),
    };
    widgets::card(cx)
        .p_2()
        .gap_1()
        .child(
            card_title(Lucide::Globe, tr(p, "Public IP", "IP público"), cx)
                .child(widgets::why(
                    "pub",
                    tr(
                        p,
                        "Asks api.ipify.org for the address the internet sees, only when you press Show.",
                        "Pergunta ao api.ipify.org o endereço que a internet vê, só quando você aperta Mostrar.",
                    ),
                    cx,
                ))
                .child(div().flex_1())
                .child(
                    Button::new("pub-go")
                        .outline()
                        .xsmall()
                        .loading(loading)
                        .label(if matches!(now, PublicIp::Known(_)) {
                            tr(p, "Refresh", "Atualizar")
                        } else {
                            tr(p, "Show", "Mostrar")
                        })
                        .on_click(|_, _, cx| app::fetch_public_ip(false, cx)),
                ),
        )
        .child(line)
}

fn card_title(icon: Lucide, title: &str, cx: &App) -> Div {
    h_flex()
        .px_2()
        .py_1()
        .gap_2()
        .child(
            Icon::new(icon)
                .small()
                .text_color(cx.theme().muted_foreground),
        )
        .child(
            div()
                .min_w_0()
                .truncate()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(title.to_string()),
        )
}

fn adapter(i: usize, a: &Adapter, cx: &App) -> impl IntoElement + use<> {
    let t = cx.theme();
    let p = pt(cx);
    let (state, color) = if a.up {
        (tr(p, "Connected", "Conectado"), t.success)
    } else {
        (tr(p, "Disconnected", "Desconectado"), t.muted_foreground)
    };
    let mut c = widgets::card(cx).id(("adapter", i)).p_2().gap_0p5().child(
        card_title(kind_icon(a.kind), &a.name, cx)
            .child(div().flex_1())
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(color)
                    .child(format!("{} {state}", if a.up { "●" } else { "○" })),
            ),
    );
    for (j, (ip, prefix)) in a.addresses.iter().enumerate() {
        let label = if ip.is_ipv4() { "IPv4" } else { "IPv6" };
        c = c.child(copy_line(
            ("ip", i * 100 + j),
            label,
            format!("{ip}/{prefix}"),
            cx,
        ));
    }
    for (j, g) in a.gateways.iter().enumerate() {
        c = c.child(copy_line(("gw", i * 100 + j), "Gateway", g.to_string(), cx));
    }
    if !a.dns.is_empty() {
        let dns: Vec<String> = a.dns.iter().map(IpAddr::to_string).collect();
        c = c.child(copy_line(("dns", i), "DNS", dns.join(", "), cx));
    }
    if !a.mac.is_empty() {
        c = c.child(copy_line(("mac", i), "MAC", a.mac.clone(), cx));
    }
    let details = adapter_text(a);
    let main = a.main_ip().map(|ip| ip.to_string());
    c.context_menu(move |mut menu, _, _| {
        if let Some(ip) = main.clone() {
            menu = menu.item(
                PopupMenuItem::new(tr(p, "Copy IP address", "Copiar endereço IP"))
                    .icon(IconName::Copy)
                    .on_click(move |_, _, cx| copy_text(ip.clone(), cx)),
            );
        }
        let d = details.clone();
        menu.item(
            PopupMenuItem::new(tr(p, "Copy all details", "Copiar todos os detalhes"))
                .on_click(move |_, _, cx| copy_text(d.clone(), cx)),
        )
    })
}

/// Everything about one adapter as plain text.
fn adapter_text(a: &Adapter) -> String {
    let mut s = format!("{} ({})\r\n", a.name, a.description);
    for (ip, p) in &a.addresses {
        s.push_str(&format!(
            "{}: {ip}/{p}\r\n",
            if ip.is_ipv4() { "IPv4" } else { "IPv6" }
        ));
    }
    for g in &a.gateways {
        s.push_str(&format!("Gateway: {g}\r\n"));
    }
    if !a.dns.is_empty() {
        let dns: Vec<String> = a.dns.iter().map(IpAddr::to_string).collect();
        s.push_str(&format!("DNS: {}\r\n", dns.join(", ")));
    }
    if !a.mac.is_empty() {
        s.push_str(&format!("MAC: {}\r\n", a.mac));
    }
    s
}
