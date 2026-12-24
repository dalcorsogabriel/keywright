//! Network window: this PC's addresses and the ports programs listen on.
//! Everything is read locally; the public IP is the one exception, and it
//! is fetched only when the user presses its button (D-035). The check tab
//! ("is it the internet or is it me?") also runs only on request (D-038).

use std::net::IpAddr;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::net::{Adapter, Kind, Listener, matches};

use super::menus::copy_text;
use super::{Nav, Navigable, Popup};
use crate::ui::assets::Lucide;
use crate::win::app::{self, Keywright, PublicIp};
use crate::win::tasks::{self, Check};
use crate::win::{net, shell};
use keywright_core::diag;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Addresses,
    Ports,
    Check,
}

pub struct NetworkView {
    tab: Tab,
    host: String,
    adapters: Vec<Adapter>,
    listeners: Vec<Listener>,
    filter: Entity<InputState>,
    selected: usize,
    _subs: Vec<Subscription>,
}

impl NetworkView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let st = cx.global::<Keywright>();
        let placeholder = st.tr(
            "Filter: adapter, address, port or program…",
            "Filtrar: adaptador, endereço, porta ou programa…",
        );
        let filter = cx.new(|cx| InputState::new(window, cx).placeholder(placeholder));
        let subs = vec![
            cx.subscribe_in(&filter, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.selected = 0;
                    cx.notify();
                }
            }),
            super::intercept(window, cx),
            // "Check the connection" while the window is open.
            cx.observe_global::<Keywright>(|this: &mut Self, cx| {
                if cx.global::<Keywright>().check_tab {
                    cx.global_mut::<Keywright>().check_tab = false;
                    this.tab = Tab::Check;
                }
                cx.notify();
            }),
        ];
        let check = std::mem::take(&mut cx.global_mut::<Keywright>().check_tab);
        filter.update(cx, |i, cx| i.focus(window, cx));
        let mut v = NetworkView {
            tab: if check { Tab::Check } else { Tab::Addresses },
            host: net::host_name(),
            adapters: Vec::new(),
            listeners: Vec::new(),
            filter,
            selected: 0,
            _subs: subs,
        };
        v.refresh();
        v
    }

    fn refresh(&mut self) {
        self.adapters = net::adapters();
        self.listeners = net::listeners();
    }

    fn query(&self, cx: &App) -> String {
        self.filter.read(cx).value().trim().to_lowercase()
    }

    fn visible(&self, cx: &App) -> Vec<Listener> {
        let q = self.query(cx);
        self.listeners
            .iter()
            .filter(|l| matches(l, &q))
            .cloned()
            .collect()
    }

    fn switch(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = tab;
        self.selected = 0;
        self.filter.update(cx, |i, cx| i.focus(window, cx));
        cx.notify();
    }
}

impl Navigable for NetworkView {
    fn nav(&mut self, nav: Nav, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match nav {
            Nav::Escape => cx.defer(|cx| super::close(Popup::Network, cx)),
            Nav::Tab { .. } => {
                let next = match self.tab {
                    Tab::Addresses => Tab::Ports,
                    Tab::Ports => Tab::Check,
                    Tab::Check => Tab::Addresses,
                };
                self.switch(next, window, cx);
            }
            Nav::Up | Nav::Down if self.tab == Tab::Ports => {
                let n = self.visible(cx).len();
                self.selected = super::step(self.selected, n, nav == Nav::Down);
                cx.notify();
            }
            Nav::Ctrl('c') | Nav::Enter { .. } if self.tab == Tab::Ports => {
                if let Some(l) = self.visible(cx).get(self.selected) {
                    let text = l.endpoint();
                    cx.defer(move |cx| copy_text(text, cx));
                }
            }
            Nav::Enter { .. } | Nav::Ctrl('r') if self.tab == Tab::Check => {
                cx.defer(tasks::start_check);
            }
            Nav::Ctrl('r') => {
                self.refresh();
                cx.notify();
            }
            _ => return false,
        }
        true
    }
}

fn kind_icon(k: Kind) -> Icon {
    match k {
        Kind::WiFi => Lucide::Wifi.into(),
        Kind::Ethernet => Lucide::EthernetPort.into(),
        _ => Lucide::Network.into(),
    }
}

impl NetworkView {
    fn addresses(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let pt = cx.global::<Keywright>().pt();
        let tr = move |en: &'static str, p: &'static str| if pt { p } else { en };
        let q = self.query(cx);
        let shown: Vec<&Adapter> = self
            .adapters
            .iter()
            .filter(|a| adapter_text(a).to_lowercase().contains(&q))
            .collect();
        let mut list = v_flex().gap_2().p_2().child(public_ip_row("net-pub", cx));
        if shown.is_empty() {
            return list
                .child(
                    div()
                        .p_2()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(tr(
                            "No network adapter matches.",
                            "Nenhum adaptador corresponde.",
                        )),
                )
                .into_any_element();
        }
        for (i, a) in shown.into_iter().enumerate() {
            // One line per value; a click copies it.
            let line = |id: (&'static str, usize), label: &str, value: String| {
                let copy = value.clone();
                h_flex()
                    .id(id)
                    .gap_2()
                    .px_1()
                    .rounded(px(4.))
                    .hover(|d| d.bg(theme.list_hover))
                    .cursor_pointer()
                    .child(
                        div()
                            .flex_none()
                            .w(px(84.))
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(label.to_string()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .font_family("Cascadia Mono")
                            .child(value),
                    )
                    .on_click(move |_, _, cx| copy_text(copy.clone(), cx))
            };
            let mut card = v_flex()
                .id(("adapter", i))
                .gap_0p5()
                .p_2()
                .rounded(px(6.))
                .border_1()
                .border_color(theme.border)
                .child(
                    h_flex()
                        .gap_2()
                        .child(kind_icon(a.kind).text_color(theme.muted_foreground))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(a.name.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(if a.up {
                                    theme.success
                                } else {
                                    theme.muted_foreground
                                })
                                .child(if a.up {
                                    format!("● {}", tr("Connected", "Conectado"))
                                } else {
                                    format!("○ {}", tr("Disconnected", "Desconectado"))
                                }),
                        ),
                )
                .child(
                    div()
                        .text_xs()
                        .truncate()
                        .text_color(theme.muted_foreground)
                        .child(format!("{} · {}", a.kind.label(pt), a.description)),
                );
            for (j, (ip, prefix)) in a.addresses.iter().enumerate() {
                let label = if ip.is_ipv4() { "IPv4" } else { "IPv6" };
                card = card.child(line(("ip", i * 100 + j), label, format!("{ip}/{prefix}")));
            }
            for (j, g) in a.gateways.iter().enumerate() {
                card = card.child(line(
                    ("gw", i * 100 + j),
                    tr("Gateway", "Gateway"),
                    g.to_string(),
                ));
            }
            if !a.dns.is_empty() {
                let dns: Vec<String> = a.dns.iter().map(IpAddr::to_string).collect();
                card = card.child(line(("dns", i), "DNS", dns.join(", ")));
            }
            if !a.mac.is_empty() {
                card = card.child(line(("mac", i), "MAC", a.mac.clone()));
            }
            let details = adapter_text(a);
            let main = a.main_ip().map(|ip| ip.to_string());
            list = list.child(card.context_menu(move |mut menu, _, _| {
                if let Some(ip) = main.clone() {
                    menu = menu.item(
                        PopupMenuItem::new(tr("Copy IP address", "Copiar endereço IP"))
                            .icon(IconName::Copy)
                            .on_click(move |_, _, cx| copy_text(ip.clone(), cx)),
                    );
                }
                let d = details.clone();
                menu.item(
                    PopupMenuItem::new(tr("Copy all details", "Copiar todos os detalhes"))
                        .on_click(move |_, _, cx| copy_text(d.clone(), cx)),
                )
                .separator()
                .item(
                    PopupMenuItem::new(tr(
                        "Windows network settings",
                        "Configurações de rede do Windows",
                    ))
                    .on_click(|_, _, _| shell::open_str("ms-settings:network")),
                )
            }));
        }
        div()
            .id("net-addresses")
            .flex_1()
            .overflow_y_scroll()
            .child(list)
            .into_any_element()
    }

    fn ports(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let pt = cx.global::<Keywright>().pt();
        let tr = move |en: &'static str, p: &'static str| if pt { p } else { en };
        let visible = self.visible(cx);
        let mono = |s: String| div().font_family("Cascadia Mono").text_sm().child(s);
        let header = h_flex()
            .px_3()
            .py_1()
            .gap_2()
            .text_xs()
            .text_color(theme.muted_foreground)
            .border_b_1()
            .border_color(theme.border)
            .child(div().w(px(40.)).child(tr("Type", "Tipo")))
            .child(div().w(px(64.)).child(tr("Port", "Porta")))
            .child(div().w(px(170.)).child(tr("Address", "Endereço")))
            .child(div().flex_1().child(tr("Program", "Programa")));
        let rows: Vec<AnyElement> = visible
            .iter()
            .enumerate()
            .map(|(i, l)| {
                let active = i == self.selected;
                let l2 = l.clone();
                let scope = if l.is_public() {
                    tr("All networks", "Todas as redes")
                } else {
                    tr("This PC only", "Só este PC")
                };
                h_flex()
                    .id(("port", i))
                    .px_3()
                    .py_0p5()
                    .gap_2()
                    .rounded(px(4.))
                    .when(active, |d| d.bg(theme.list_active))
                    .hover(|d| d.bg(theme.list_hover))
                    .child(div().w(px(40.)).text_xs().child(l.proto.label()))
                    .child(div().w(px(64.)).child(mono(l.port.to_string())))
                    .child(
                        div()
                            .id(("ep", i))
                            .w(px(170.))
                            .min_w_0()
                            .truncate()
                            .text_color(if l.is_public() {
                                theme.foreground
                            } else {
                                theme.muted_foreground
                            })
                            .child(mono(l.endpoint()))
                            .tooltip(move |window, cx| {
                                gpui_kit::component::tooltip::Tooltip::new(scope).build(window, cx)
                            }),
                    )
                    .child(div().flex_1().min_w_0().truncate().text_sm().child(
                        if l.process.is_empty() {
                            format!("pid {}", l.pid)
                        } else {
                            format!("{} · {}", l.process, l.pid)
                        },
                    ))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.selected = i;
                        cx.notify();
                    }))
                    .context_menu(move |menu, _, _| port_menu(menu, &l2, pt))
                    .into_any_element()
            })
            .collect();
        let open = visible.iter().filter(|l| l.is_public()).count();
        let summary = if pt {
            format!(
                "{} portas · {open} aceitam conexões de outros aparelhos",
                visible.len()
            )
        } else {
            format!(
                "{} ports · {open} accept connections from other devices",
                visible.len()
            )
        };
        v_flex()
            .flex_1()
            .min_h_0()
            .child(header)
            .child(
                v_flex()
                    .id("net-ports")
                    .flex_1()
                    .p_1()
                    .overflow_y_scroll()
                    .children(rows),
            )
            .child(
                div()
                    .px_3()
                    .py_1()
                    .text_xs()
                    .text_color(theme.muted_foreground)
                    .child(summary),
            )
            .into_any_element()
    }
}

impl NetworkView {
    fn check(&self, cx: &mut Context<Self>) -> AnyElement {
        let theme = cx.theme().clone();
        let st = cx.global::<Keywright>();
        let pt = st.pt();
        let tr = move |en: &'static str, p: &'static str| if pt { p } else { en };
        let running = matches!(st.check, Check::Running);
        let mut body = v_flex().gap_3().p_4();
        match &st.check {
            Check::Never => {
                body = body.child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(tr(
                    "Is it the internet or is it me?",
                    "É a internet ou sou eu?",
                )));
            }
            Check::Running => {
                body = body.child(div().text_lg().font_weight(FontWeight::SEMIBOLD).child(tr(
                    "Testing… (up to 10 seconds)",
                    "Testando… (até 10 segundos)",
                )));
            }
            Check::Done(when, probe) => {
                let v = diag::judge(probe);
                let (icon, color) = if v.is_good() {
                    (Lucide::CircleCheck, theme.success)
                } else {
                    (Lucide::TriangleAlert, theme.warning)
                };
                let lines = diag::lines(probe, pt);
                let mut copy = format!("{}\r\n{}\r\n", v.title(pt), v.advice(pt));
                for l in &lines {
                    copy.push_str(&format!("{}: {}\r\n", l.label, l.value));
                }
                body = body
                    .child(
                        h_flex()
                            .items_start()
                            .gap_3()
                            .child(Icon::new(icon).text_color(color))
                            .child(
                                v_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .gap_1()
                                    .child(
                                        div()
                                            .text_lg()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .whitespace_normal()
                                            .child(v.title(pt)),
                                    )
                                    .child(
                                        div()
                                            .text_sm()
                                            .whitespace_normal()
                                            .text_color(theme.muted_foreground)
                                            .child(v.advice(pt)),
                                    ),
                            ),
                    )
                    .child(
                        v_flex()
                            .rounded(px(6.))
                            .border_1()
                            .border_color(theme.border)
                            .children(lines.into_iter().map(|l| {
                                let (mark, color) = match l.ok {
                                    Some(true) => ("✓", theme.success),
                                    Some(false) => ("✗", theme.danger),
                                    None => ("–", theme.muted_foreground),
                                };
                                h_flex()
                                    .px_3()
                                    .py_1p5()
                                    .gap_2()
                                    .text_sm()
                                    .child(div().w(px(16.)).text_color(color).child(mark))
                                    .child(
                                        div()
                                            .w(px(110.))
                                            .flex_none()
                                            .text_color(theme.muted_foreground)
                                            .child(l.label),
                                    )
                                    .child(
                                        div().flex_1().min_w_0().whitespace_normal().child(l.value),
                                    )
                            })),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                Button::new("chk-copy")
                                    .ghost()
                                    .small()
                                    .icon(Lucide::Copy)
                                    .label(tr("Copy the result", "Copiar o resultado"))
                                    .on_click(move |_, _, cx| copy_text(copy.clone(), cx)),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(super::settings::ago(*when, pt)),
                            ),
                    );
            }
        }
        body = body
            .child(
                h_flex().child(
                    Button::new("chk-run")
                        .primary()
                        .small()
                        .loading(running)
                        .label(if matches!(st.check, Check::Never) {
                            tr("Test now", "Testar agora")
                        } else {
                            tr("Test again", "Testar de novo")
                        })
                        .on_click(|_, _, cx| cx.defer(tasks::start_check)),
                ),
            )
            .child(
                div()
                    .text_xs()
                    .whitespace_normal()
                    .text_color(theme.muted_foreground)
                    .child(tr(
                        "Tests your adapter and router, then 1.1.1.1 and www.msftconnecttest.com, only when you press the button. Nothing about you is sent.",
                        "Testa seu adaptador e roteador, depois o 1.1.1.1 e o www.msftconnecttest.com, só quando você aperta o botão. Nada sobre você é enviado.",
                    )),
            );
        div()
            .id("net-check")
            .flex_1()
            .overflow_y_scroll()
            .child(body)
            .into_any_element()
    }
}

fn port_menu(
    mut menu: gpui_kit::component::menu::PopupMenu,
    l: &Listener,
    pt: bool,
) -> gpui_kit::component::menu::PopupMenu {
    let tr = move |en: &'static str, p: &'static str| if pt { p } else { en };
    let (port, endpoint, process, pid) =
        (l.port.to_string(), l.endpoint(), l.process.clone(), l.pid);
    if let Some(url) = l.local_url() {
        menu = menu
            .item(
                PopupMenuItem::new(format!("{} {url}", tr("Open", "Abrir")))
                    .icon(Lucide::Globe)
                    .on_click(move |_, _, _| shell::open_str(&url)),
            )
            .separator();
    }
    menu = menu
        .item(
            PopupMenuItem::new(tr("Copy port", "Copiar porta"))
                .icon(IconName::Copy)
                .on_click(move |_, _, cx| copy_text(port.clone(), cx)),
        )
        .item(
            PopupMenuItem::new(tr("Copy address and port", "Copiar endereço e porta"))
                .on_click(move |_, _, cx| copy_text(endpoint.clone(), cx)),
        );
    if !process.is_empty() {
        let name = process.clone();
        menu = menu.item(
            PopupMenuItem::new(tr("Copy program name", "Copiar nome do programa"))
                .on_click(move |_, _, cx| copy_text(name.clone(), cx)),
        );
    }
    if let Some(path) = keywright_input_win::winutil::process_path(pid) {
        menu = menu.separator().item(
            PopupMenuItem::new(tr("Show the program file", "Mostrar o arquivo do programa"))
                .icon(IconName::FolderOpen)
                .on_click(move |_, _, _| shell::reveal(&path)),
        );
    }
    menu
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

impl Render for NetworkView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let pt = cx.global::<Keywright>().pt();
        let tr = move |en: &'static str, p: &'static str| if pt { p } else { en };
        let tab_button = |id: &'static str, label: &'static str, tab: Tab, now: Tab| {
            let b = Button::new(id).small().label(label);
            if tab == now { b.primary() } else { b.ghost() }
        };
        let body = match self.tab {
            Tab::Addresses => self.addresses(cx),
            Tab::Ports => self.ports(cx),
            Tab::Check => self.check(cx),
        };
        super::frame(cx)
            // A click gives the keys back to the filter, so Esc, Tab and the
            // arrows keep working.
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.filter.update(cx, |i, cx| i.focus(window, cx));
                }),
            )
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(Icon::new(Lucide::Network))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(tr("Network", "Rede")),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(self.host.clone()),
                    )
                    .child(
                        tab_button("tab-addr", tr("Addresses", "Endereços"), Tab::Addresses, self.tab)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.switch(Tab::Addresses, window, cx)
                            })),
                    )
                    .child(
                        tab_button("tab-ports", tr("Open ports", "Portas abertas"), Tab::Ports, self.tab)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.switch(Tab::Ports, window, cx)
                            })),
                    )
                    .child(
                        tab_button("tab-check", tr("Test", "Testar"), Tab::Check, self.tab)
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.switch(Tab::Check, window, cx)
                            })),
                    )
                    .child(
                        Button::new("net-refresh")
                            .ghost()
                            .small()
                            .icon(Lucide::RefreshCw)
                            .accessibility_label(tr("Refresh", "Atualizar"))
                            .tooltip(tr("Refresh (Ctrl+R)", "Atualizar (Ctrl+R)"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.refresh();
                                cx.notify();
                            })),
                    ),
            )
            .when(self.tab != Tab::Check, |d| {
                d.child(
                    div().p_2().border_b_1().border_color(theme.border).child(
                        Input::new(&self.filter)
                            .appearance(false)
                            .prefix(Icon::new(IconName::Search)),
                    ),
                )
            })
            .child(body)
            .child(
                h_flex()
                    .px_2()
                    .py_1()
                    .gap_1()
                    .border_t_1()
                    .border_color(theme.border)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(tr(
                                "Click a value to copy it · right-click for more · Tab switches",
                                "Clique num valor para copiar · botão direito para mais · Tab alterna",
                            )),
                    )
                    .child(
                        Button::new("flush-dns")
                            .ghost()
                            .xsmall()
                            .label(tr("Clear DNS cache", "Limpar cache DNS"))
                            .on_click(|_, _, cx| {
                                crate::win::app::run_action("system.flush_dns", cx).ok();
                            }),
                    )
                    .child(
                        Button::new("net-settings")
                            .ghost()
                            .xsmall()
                            .icon(IconName::Settings)
                            .accessibility_label(tr("Windows network settings", "Configurações de rede do Windows"))
                            .tooltip(tr("Windows network settings", "Configurações de rede do Windows"))
                            .on_click(|_, _, _| shell::open_str("ms-settings:network")),
                    ),
            )
    }
}

/// A regular window (title bar, resizable, stays open when it loses focus)
/// so it can sit beside other work.
fn options(cx: &App) -> WindowOptions {
    let title = cx
        .global::<Keywright>()
        .tr("Keywright: network and ports", "Keywright: rede e portas");
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(px(680.), px(560.)),
            cx,
        ))),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..Default::default()
        }),
        window_min_size: Some(size(px(380.), px(300.))),
        window_background: WindowBackgroundAppearance::MicaBackdrop,
        ..WindowOptions::default()
    }
}

/// Hotkey: opens the window, brings it forward, or closes it when it is
/// already in front.
pub fn toggle(cx: &mut App) {
    let front = cx
        .global::<Keywright>()
        .windows
        .get(&Popup::Network)
        .is_some_and(|h| {
            cx.active_window()
                .is_some_and(|a| a.window_id() == h.window_id())
        });
    if front {
        super::close(Popup::Network, cx);
    } else {
        show(cx);
    }
}

/// Opens the window or brings it forward.
pub fn show(cx: &mut App) {
    let options = options(cx);
    super::show(Popup::Network, options, cx, |window, cx| {
        cx.new(|cx| NetworkView::new(window, cx))
    });
}

/// "Public IP: 203.0.113.7 [Copy] [Refresh]", or a button to look it up.
/// Shared by the network window and the System settings page.
pub fn public_ip_row(id: &'static str, cx: &App) -> impl IntoElement + use<> {
    let theme = cx.theme().clone();
    let st = cx.global::<Keywright>();
    let pt = st.pt();
    let tr = move |en: &'static str, p: &'static str| if pt { p } else { en };
    let (value, muted) = match &st.public_ip {
        PublicIp::Unknown => (
            tr(
                "Not looked up: asks api.ipify.org, only when you press the button",
                "Não consultado: pergunta ao api.ipify.org, só quando você aperta o botão",
            )
            .to_string(),
            true,
        ),
        PublicIp::Loading => (tr("Looking up…", "Consultando…").to_string(), true),
        PublicIp::Known(ip) => (ip.clone(), false),
        PublicIp::Failed(e) => (format!("{} {e}", tr("Failed:", "Falhou:")), true),
    };
    let known = match &st.public_ip {
        PublicIp::Known(ip) => Some(ip.clone()),
        _ => None,
    };
    let loading = st.public_ip == PublicIp::Loading;
    let mut row = h_flex()
        .id(id)
        .gap_2()
        .p_2()
        .rounded(px(6.))
        .border_1()
        .border_color(theme.border)
        .child(Icon::new(Lucide::Globe).text_color(theme.muted_foreground))
        .child(
            div()
                .flex_none()
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD)
                .child(tr("Public IP", "IP público")),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .truncate()
                .when(muted, |d| d.text_xs().text_color(theme.muted_foreground))
                .when(!muted, |d| d.text_sm().font_family("Cascadia Mono"))
                .child(value),
        );
    if let Some(ip) = known {
        row = row.child(
            Button::new((id, 1usize))
                .small()
                .ghost()
                .icon(Lucide::Copy)
                .accessibility_label(tr("Copy", "Copiar"))
                .tooltip(tr("Copy", "Copiar"))
                .on_click(move |_, _, cx| copy_text(ip.clone(), cx)),
        );
    }
    row.child(
        Button::new((id, 2usize))
            .small()
            .when(st.public_ip == PublicIp::Unknown, |b| b.primary())
            .when(st.public_ip != PublicIp::Unknown, |b| b.ghost())
            .loading(loading)
            .label(if st.public_ip == PublicIp::Unknown {
                tr("Show", "Mostrar")
            } else {
                tr("Refresh", "Atualizar")
            })
            .on_click(|_, _, cx| app::fetch_public_ip(false, cx)),
    )
}
