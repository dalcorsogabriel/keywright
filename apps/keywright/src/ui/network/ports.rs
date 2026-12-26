//! The ports programs of this PC listen on, and a test of chosen ports of
//! another one.

use std::net::IpAddr;

use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::tooltip::Tooltip;
use keywright_core::net::{self as model, Fault, matches};
use keywright_core::tools;

use super::*;
use crate::win::{probe, shell};

/// Ports of one test. A tool to check a service, not to sweep a network.
const MAX_PORTS: usize = 64;

#[derive(Default)]
pub(super) struct Scan {
    host: String,
    ip: Option<IpAddr>,
    running: bool,
    turn: u64,
    error: Option<String>,
    results: Vec<(u16, Result<u32, Fault>)>,
}

type Found = Result<(IpAddr, Vec<(u16, Result<u32, Fault>)>), Fault>;

impl NetworkView {
    pub(super) fn shown_ports(&self, cx: &App) -> Vec<Listener> {
        let q = Self::text(&self.fields.filter, cx).to_lowercase();
        self.listeners
            .iter()
            .filter(|l| {
                matches(l, &q)
                    || model::service(l.port).is_some_and(|s| s.to_lowercase().contains(&q))
            })
            .cloned()
            .collect()
    }

    pub(super) fn scan_ports(&mut self, cx: &mut Context<Self>) {
        let p = pt(cx);
        let host = Self::text(&self.fields.port_host, cx);
        let list = Self::text(&self.fields.port_list, cx);
        cx.notify();
        // "host:22" works too.
        let parsed = tools::host_port(&host);
        let ports = match (&parsed, list.is_empty()) {
            (Some((_, Some(p))), true) => Some(vec![*p]),
            (_, true) => Some(vec![22, 80, 443]),
            _ => tools::ports(&list, MAX_PORTS),
        };
        let (Some((host, _)), Some(ports)) = (parsed, ports) else {
            self.problem = Some(if p {
                format!("Digite um servidor e até {MAX_PORTS} portas, como 22, 80, 8000-8010.")
            } else {
                format!("Type a host and up to {MAX_PORTS} ports, such as 22, 80, 8000-8010.")
            });
            return;
        };
        self.problem = None;
        let turn = self.scan.turn + 1;
        self.scan = Scan {
            host: host.clone(),
            running: true,
            turn,
            ..Scan::default()
        };
        let (tx, rx) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let _ = tx.send(test(&host, &ports));
        });
        cx.spawn(async move |this, cx| {
            let Ok(found) = rx.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.scan.turn != turn {
                    return;
                }
                this.scan.running = false;
                match found {
                    Ok((ip, results)) => {
                        this.scan.ip = Some(ip);
                        this.scan.results = results;
                    }
                    Err(e) => this.scan.error = Some(e.text(pt(cx))),
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn ports_tab(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = pt(cx);
        let t = cx.theme().clone();
        let shown = self.shown_ports(cx);
        let open = shown.iter().filter(|l| l.is_public()).count();
        let count = if p {
            format!(
                "{} portas · {open} abertas para outros aparelhos",
                shown.len()
            )
        } else {
            format!("{} ports · {open} open to other devices", shown.len())
        };
        let head = h_flex()
            .px_3()
            .py_1p5()
            .gap_2()
            .text_xs()
            .text_color(t.muted_foreground)
            .border_b_1()
            .border_color(t.border)
            .child(div().w(px(36.)).child(tr(p, "Type", "Tipo")))
            .child(div().w(px(56.)).child(tr(p, "Port", "Porta")))
            .child(div().w(px(110.)).child(tr(p, "Usually", "Costuma ser")))
            .when(!narrow, |d| {
                d.child(div().w(px(180.)).child(tr(p, "Address", "Endereço")))
            })
            .child(div().flex_1().child(tr(p, "Program", "Programa")));
        let n = shown.len();
        let rows = uniform_list(
            "net-ports",
            n,
            cx.processor(move |this, range: std::ops::Range<usize>, _, cx| {
                range
                    .filter_map(|i| Some(this.port_row(i, shown.get(i)?, narrow, cx)))
                    .collect()
            }),
        )
        .track_scroll(&self.port_scroll)
        .size_full()
        .p_1()
        .pr_4();
        v_flex()
            .flex_1()
            .min_h_0()
            .p_3()
            .gap_3()
            .child(self.port_test(cx))
            .child(
                widgets::card(cx)
                    .flex_1()
                    .min_h(px(140.))
                    .child(
                        h_flex()
                            .px_3()
                            .py_2()
                            .gap_3()
                            .child(
                                div()
                                    .text_sm()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(tr(p, "This PC", "Este PC")),
                            )
                            .child(div().flex_1().min_w_0().child(widgets::muted(count, cx)))
                            .child(
                                div().w(px(200.)).child(
                                    Input::new(&self.fields.filter)
                                        .small()
                                        .prefix(Icon::new(IconName::Search).small()),
                                ),
                            )
                            .child(
                                Button::new("ports-refresh")
                                    .ghost()
                                    .small()
                                    .icon(Lucide::RefreshCw)
                                    .accessibility_label(tr(p, "Refresh", "Atualizar"))
                                    .tooltip(tr(p, "Refresh (Ctrl+R)", "Atualizar (Ctrl+R)"))
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.refresh();
                                        cx.notify();
                                    })),
                            ),
                    )
                    .child(head)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_h_0()
                            .child(rows)
                            .child(widgets::bar("net-ports-bar", &self.port_scroll)),
                    ),
            )
            .into_any_element()
    }

    /// Ports of another host.
    fn port_test(&self, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let t = cx.theme();
        let s = &self.scan;
        let form = h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w(px(180.))
                    .child(Input::new(&self.fields.port_host)),
            )
            .child(div().w(px(220.)).child(Input::new(&self.fields.port_list)))
            .child(
                Button::new("ports-go")
                    .primary()
                    .loading(s.running)
                    .label(tr(p, "Test", "Testar"))
                    .on_click(cx.listener(|this, _, _, cx| this.scan_ports(cx))),
            )
            .child(widgets::why(
                "ports",
                tr(
                    p,
                    "Opens a connection to each port and closes it. Only test what is yours or what you may test.",
                    "Abre uma conexão em cada porta e fecha. Teste só o que é seu ou o que você tem permissão para testar.",
                ),
                cx,
            ));
        let mut out = v_flex().gap_2().child(form).children(self.problem_line(cx));
        if let Some(e) = &s.error {
            out = out.child(widgets::note(
                &format!("{}: {e}", s.host),
                widgets::Tone::Danger,
                cx,
            ));
        }
        if s.results.is_empty() {
            return out;
        }
        let who = match s.ip {
            Some(ip) if ip.to_string() != s.host => format!("{} · {ip}", s.host),
            _ => s.host.clone(),
        };
        out.child(
            h_flex()
                .flex_wrap()
                .gap_2()
                .child(div().pr_1().text_sm().child(who))
                .children(s.results.iter().map(|(port, r)| {
                    let (mark, color, text) = match r {
                        Ok(ms) => ("✓", t.success, format!("{ms} ms")),
                        Err(e) => ("✗", t.muted_foreground, e.text(p)),
                    };
                    h_flex()
                        .gap_1p5()
                        .px_2()
                        .py_1()
                        .rounded(crate::ui::theme::look(cx).small_radius())
                        .bg(color.opacity(0.12))
                        .text_xs()
                        .child(div().text_color(color).child(mark))
                        .child(
                            div().font_weight(FontWeight::SEMIBOLD).child(
                                match model::service(*port) {
                                    Some(n) => format!("{port} {n}"),
                                    None => port.to_string(),
                                },
                            ),
                        )
                        .child(div().text_color(t.muted_foreground).child(text))
                })),
        )
    }

    fn port_row(&self, i: usize, l: &Listener, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let t = cx.theme();
        let p = pt(cx);
        let active = i == self.port_selected;
        let own = l.clone();
        let scope = if l.is_public() {
            tr(p, "Open to other devices", "Aberta para outros aparelhos")
        } else {
            tr(p, "This PC only", "Só este PC")
        };
        h_flex()
            .id(("port", i))
            .w_full()
            .h(px(28.))
            .px_2()
            .gap_2()
            .map(|d| {
                if active {
                    widgets::chosen(d, cx)
                } else {
                    widgets::not_chosen(d, cx).hover(|d| d.bg(t.list_hover))
                }
            })
            .child(div().w(px(36.)).text_xs().child(l.proto.label()))
            .child(div().w(px(56.)).child(mono(l.port.to_string())))
            .child(
                div()
                    .w(px(110.))
                    .text_xs()
                    .truncate()
                    .text_color(t.muted_foreground)
                    .child(model::service(l.port).unwrap_or("")),
            )
            .when(!narrow, |d| {
                d.child(
                    div()
                        .id(("ep", i))
                        .w(px(180.))
                        .min_w_0()
                        .truncate()
                        .when(!l.is_public(), |d| d.text_color(t.muted_foreground))
                        .child(mono(l.endpoint()))
                        .tooltip(move |window, cx| Tooltip::new(scope).build(window, cx)),
                )
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_sm()
                    .child(if l.process.is_empty() {
                        format!("pid {}", l.pid)
                    } else {
                        format!("{} · {}", l.process, l.pid)
                    }),
            )
            .on_click(cx.listener(move |this, _, _, cx| {
                this.port_selected = i;
                cx.notify();
            }))
            .context_menu(move |menu, _, _| port_menu(menu, &own, p))
            .into_any_element()
    }
}

/// Every port, sixteen at a time.
fn test(host: &str, ports: &[u16]) -> Found {
    let ip = probe::resolve(host)?
        .first()
        .copied()
        .ok_or(Fault::NoName)?;
    let mut out = Vec::with_capacity(ports.len());
    for part in ports.chunks(16) {
        std::thread::scope(|s| {
            let jobs: Vec<_> = part
                .iter()
                .map(|p| {
                    let p = *p;
                    (
                        p,
                        s.spawn(move || probe::port(ip, p, Duration::from_secs(3))),
                    )
                })
                .collect();
            out.extend(
                jobs.into_iter()
                    .map(|(p, j)| (p, j.join().unwrap_or(Err(Fault::TimedOut)))),
            );
        });
    }
    Ok((ip, out))
}

fn port_menu(mut menu: PopupMenu, l: &Listener, p: bool) -> PopupMenu {
    let (port, endpoint, process, pid) =
        (l.port.to_string(), l.endpoint(), l.process.clone(), l.pid);
    if let Some(url) = l.local_url() {
        menu = menu
            .item(
                PopupMenuItem::new(format!("{} {url}", tr(p, "Open", "Abrir")))
                    .icon(Lucide::Globe)
                    .on_click(move |_, _, _| shell::open_str(&url)),
            )
            .separator();
    }
    menu = menu
        .item(
            PopupMenuItem::new(tr(p, "Copy port", "Copiar porta"))
                .icon(IconName::Copy)
                .on_click(move |_, _, cx| copy_text(port.clone(), cx)),
        )
        .item(
            PopupMenuItem::new(tr(p, "Copy address and port", "Copiar endereço e porta"))
                .on_click(move |_, _, cx| copy_text(endpoint.clone(), cx)),
        );
    if !process.is_empty() {
        let name = process.clone();
        menu = menu.item(
            PopupMenuItem::new(tr(p, "Copy program name", "Copiar nome do programa"))
                .on_click(move |_, _, cx| copy_text(name.clone(), cx)),
        );
    }
    if let Some(path) = keywright_input_win::winutil::process_path(pid) {
        menu = menu.separator().item(
            PopupMenuItem::new(tr(
                p,
                "Show the program file",
                "Mostrar o arquivo do programa",
            ))
            .icon(IconName::FolderOpen)
            .on_click(move |_, _, _| shell::reveal(&path)),
        );
    }
    menu
}
