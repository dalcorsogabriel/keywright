//! The network toolbox: one window (and one page of the settings) with a
//! tab for each tool. Nothing here talks to the network by itself: every
//! measurement starts with a click or a command, and stops with the window
//! (D-035, D-038, D-048), or some minutes after it was minimized (D-055).

mod live;
mod lookup;
mod overview;
mod ports;
mod subnet;
mod watch;

use std::time::{Duration, Instant};

use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::net::{Adapter, Listener};
use keywright_core::rest::Rest;

use super::menus::copy_text;
use super::settings::{SettingsView, pt, tr};
use super::theme::{self, Hue};
use super::{Nav, Navigable, Popup, widgets};
use crate::ui::assets::Lucide;
use crate::win::app::Keywright;
use crate::win::live::{Live, PingState, RouteState};
use crate::win::{net, tasks};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Overview,
    Route,
    Ping,
    Dns,
    Ports,
    Watch,
    Subnet,
}

impl Tab {
    const ALL: [Tab; 7] = [
        Tab::Overview,
        Tab::Route,
        Tab::Ping,
        Tab::Dns,
        Tab::Ports,
        Tab::Watch,
        Tab::Subnet,
    ];

    fn label(self, p: bool) -> &'static str {
        match self {
            Tab::Overview => tr(p, "Overview", "Visão geral"),
            Tab::Route => tr(p, "Route", "Rota"),
            Tab::Ping => "Ping",
            Tab::Dns => "DNS",
            Tab::Ports => tr(p, "Ports", "Portas"),
            Tab::Watch => tr(p, "Watch", "Vigiar"),
            Tab::Subnet => tr(p, "Subnet", "Sub-rede"),
        }
    }
}

/// What the window should show next: a tool, and the host to start it with.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Goto {
    pub tab: Tab,
    pub host: Option<String>,
}

/// A text field that remembers what it is for.
struct Fields {
    /// Host of the route, the ping and the DNS question.
    host: Entity<InputState>,
    /// Filters the ports of this PC.
    filter: Entity<InputState>,
    port_host: Entity<InputState>,
    port_list: Entity<InputState>,
    dns_name: Entity<InputState>,
    dns_servers: Entity<InputState>,
    watch_name: Entity<InputState>,
    watch_target: Entity<InputState>,
    subnet: Entity<InputState>,
}

pub struct NetworkView {
    /// The settings window it is a page of; None = a window of its own.
    host: Option<WeakEntity<SettingsView>>,
    tab: Tab,
    host_name: String,
    adapters: Vec<Adapter>,
    /// Network generation the adapters were read at.
    generation: u64,
    listeners: Vec<Listener>,
    fields: Fields,
    route: Option<(String, Live<RouteState>)>,
    /// The hop whose details show, by its distance.
    hop: Option<u8>,
    ping: Option<(String, Live<PingState>)>,
    lookup: lookup::Lookup,
    scan: ports::Scan,
    port_selected: usize,
    port_scroll: UniformListScrollHandle,
    split: Option<u8>,
    split_scroll: UniformListScrollHandle,
    /// A message under the field that caused it.
    problem: Option<String>,
    changed: UnboundedSender<()>,
    /// The Win32 window this is drawn in.
    hwnd: isize,
    rest: Rest,
    /// Tools that stopped by themselves while nobody looked.
    rested: Vec<Tab>,
    _subs: Vec<Subscription>,
}

impl NetworkView {
    pub fn new(
        host: Option<WeakEntity<SettingsView>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let embedded = host.is_some();
        let p = pt(cx);
        let mut subs = Vec::new();
        let mut field = |hint: &'static str, cx: &mut Context<Self>| {
            let f = cx.new(|cx| InputState::new(window, cx).placeholder(hint));
            subs.push(cx.subscribe_in(
                &f,
                window,
                |this, f, ev: &InputEvent, window, cx| match ev {
                    InputEvent::Change => {
                        this.problem = None;
                        this.port_selected = 0;
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. } => this.enter(f, window, cx),
                    _ => {}
                },
            ));
            f
        };
        let fields = Fields {
            host: field(
                tr(p, "example.com or 192.0.2.1", "exemplo.com ou 192.0.2.1"),
                cx,
            ),
            filter: field(tr(p, "Port or program…", "Porta ou programa…"), cx),
            port_host: field(tr(p, "Host or address", "Servidor ou endereço"), cx),
            port_list: field(tr(p, "Ports: 22, 80, 443", "Portas: 22, 80, 443"), cx),
            dns_name: field(tr(p, "Name", "Nome"), cx),
            dns_servers: field(tr(p, "10.0.0.1, 10.0.0.2", "10.0.0.1, 10.0.0.2"), cx),
            watch_name: field(tr(p, "Name (optional)", "Nome (opcional)"), cx),
            watch_target: field(
                tr(
                    p,
                    "host, host:443 or https://…",
                    "host, host:443 ou https://…",
                ),
                cx,
            ),
            subnet: field("192.168.1.10/24", cx),
        };
        subs.push(cx.observe_global::<Keywright>(|this: &mut Self, cx| {
            this.follow(cx);
            cx.notify();
        }));
        if !embedded {
            subs.push(super::intercept(window, cx));
        }
        // Shows at once what happened while the window was out of sight.
        subs.push(cx.observe_window_activation(window, |_, _, cx| cx.notify()));
        // Measurements report as often as they like; two redraws a second are
        // plenty, and none while nobody can see them.
        let (changed, mut news) = unbounded();
        cx.spawn(async move |this, cx| {
            while news.next().await.is_some() {
                while news.try_recv().is_ok() {}
                if this.update(cx, |this, cx| this.news(cx)).is_err() {
                    return;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(500))
                    .await;
            }
        })
        .detach();
        let mut v = NetworkView {
            host,
            tab: Tab::Overview,
            host_name: net::host_name(),
            adapters: Vec::new(),
            generation: cx.global::<Keywright>().net_generation,
            listeners: Vec::new(),
            fields,
            route: None,
            hop: None,
            ping: None,
            lookup: lookup::Lookup::default(),
            scan: ports::Scan::default(),
            port_selected: 0,
            port_scroll: UniformListScrollHandle::new(),
            split: None,
            split_scroll: UniformListScrollHandle::new(),
            problem: None,
            changed,
            hwnd: super::hwnd_of(window).unwrap_or_default(),
            rest: Rest::default(),
            rested: Vec::new(),
            _subs: subs,
        };
        v.refresh();
        if !embedded {
            if let Some(to) = cx.global_mut::<Keywright>().network_goto.take() {
                v.tab = to.tab;
                if let Some(host) = to.host {
                    v.fields
                        .host
                        .update(cx, |f, cx| f.set_value(host.clone(), window, cx));
                    v.start(&host, cx);
                }
            }
            v.focus(window, cx);
        }
        v
    }

    /// A measurement has something new: shows it, or stops everything when
    /// the window has been out of sight for long.
    fn news(&mut self, cx: &mut Context<Self>) {
        let hidden = super::out_of_sight(self.hwnd);
        let minutes = cx.global::<Keywright>().settings.network.rest_minutes;
        if self.rest.due(hidden, minutes, Instant::now()) {
            let before = self.rested.len();
            if let Some((_, l)) = self.route.as_ref().filter(|(_, l)| l.running()) {
                l.stop();
                self.rested.push(Tab::Route);
            }
            if let Some((_, l)) = self.ping.as_ref().filter(|(_, l)| l.running()) {
                l.stop();
                self.rested.push(Tab::Ping);
            }
            if self.rested.len() > before {
                cx.global_mut::<Keywright>().log.line(&format!(
                    "network: stopped measuring, {minutes} min out of sight"
                ));
            }
        }
        if !hidden {
            cx.notify();
        }
    }

    /// Why a tool stands still, and how to go on.
    fn rested_line(&self, cx: &mut Context<Self>) -> Option<Div> {
        if !self.rested.contains(&self.tab) {
            return None;
        }
        let p = pt(cx);
        Some(
            h_flex()
                .gap_2()
                .items_center()
                .flex_wrap()
                .child(div().flex_1().min_w(px(220.)).child(widgets::note(
                    tr(
                        p,
                        "It stopped by itself: the window was minimized for a while. What it measured is still here.",
                        "Parou sozinho: a janela ficou minimizada por um tempo. O que foi medido continua aqui.",
                    ),
                    widgets::Tone::Info,
                    cx,
                )))
                .child(
                    Button::new("rest-again")
                        .primary()
                        .small()
                        .icon(Lucide::Play)
                        .label(tr(p, "Start again", "Iniciar de novo"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let old = match this.tab {
                                Tab::Route => this.route.as_ref().map(|(h, _)| h.clone()),
                                _ => this.ping.as_ref().map(|(h, _)| h.clone()),
                            };
                            if let Some(host) = old {
                                this.start(&host, cx);
                            }
                        })),
                )
                .child(
                    Button::new("rest-change")
                        .ghost()
                        .small()
                        .label(tr(p, "Change the time", "Mudar o tempo"))
                        .on_click(|_, _, cx| {
                            cx.defer(|cx| {
                                let _ = crate::win::app::run_action(
                                    "settings.page:general/Stop ping and route when minimized",
                                    cx,
                                );
                            })
                        }),
                ),
        )
    }

    /// Shows the tool another part of the app asked for. Only the window of
    /// its own listens, so the settings page does not take the request away.
    fn follow(&mut self, cx: &mut Context<Self>) {
        let generation = cx.global::<Keywright>().net_generation;
        if self.generation != generation {
            self.generation = generation;
            self.refresh();
        }
        if self.host.is_some() || cx.global::<Keywright>().network_goto.is_none() {
            return;
        }
        let Some(to) = cx.global_mut::<Keywright>().network_goto.take() else {
            return;
        };
        self.tab = to.tab;
        if let Some(host) = to.host {
            // The field needs the window, which may be busy: a moment.
            let field = self.fields.host.clone();
            let shown = host.clone();
            let me = cx.weak_entity();
            cx.defer(move |cx| {
                if let Some(w) = cx
                    .global::<Keywright>()
                    .windows
                    .get(&Popup::Network)
                    .copied()
                {
                    let _ = w.update(cx, |_, window, cx| {
                        field.update(cx, |f, cx| f.set_value(shown, window, cx));
                    });
                }
                let _ = me.update(cx, |this, cx| this.start(&host, cx));
            });
        }
    }

    fn refresh(&mut self) {
        self.adapters = net::adapters();
        self.listeners = net::listeners();
    }

    fn text(field: &Entity<InputState>, cx: &App) -> String {
        field.read(cx).value().trim().to_string()
    }

    /// Enter in one of the fields.
    fn enter(&mut self, f: &Entity<InputState>, window: &mut Window, cx: &mut Context<Self>) {
        let is = |x: &Entity<InputState>| x == f;
        if is(&self.fields.host) {
            let host = Self::text(f, cx);
            self.start(&host, cx);
        } else if is(&self.fields.port_host) || is(&self.fields.port_list) {
            self.scan_ports(cx);
        } else if is(&self.fields.watch_name) || is(&self.fields.watch_target) {
            self.add_watched(window, cx);
        } else if is(&self.fields.dns_name) || is(&self.fields.dns_servers) {
            self.add_dns(window, cx);
        }
    }

    /// Starts the tool of the current tab on `host`.
    fn start(&mut self, host: &str, cx: &mut Context<Self>) {
        self.problem = None;
        match self.tab {
            Tab::Route => self.start_route(host, cx),
            Tab::Dns => self.ask_dns(host, cx),
            _ => self.start_ping(host, cx),
        }
        cx.notify();
    }

    fn pick(&mut self, tab: Tab, window: &mut Window, cx: &mut Context<Self>) {
        self.tab = tab;
        self.problem = None;
        self.port_selected = 0;
        self.focus(window, cx);
        cx.notify();
    }

    /// The field of the tab gets the keys.
    fn focus(&self, window: &mut Window, cx: &mut Context<Self>) {
        let f = match self.tab {
            Tab::Overview | Tab::Ports => &self.fields.filter,
            Tab::Route | Tab::Ping | Tab::Dns => &self.fields.host,
            Tab::Watch => &self.fields.watch_target,
            Tab::Subnet => &self.fields.subnet,
        };
        f.update(cx, |i, cx| i.focus(window, cx));
    }

    fn problem_line(&self, cx: &App) -> Option<Div> {
        self.problem
            .as_ref()
            .map(|t| widgets::note(t, widgets::Tone::Warning, cx))
    }
}

impl Navigable for NetworkView {
    fn nav(&mut self, nav: Nav, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match nav {
            Nav::Escape => cx.defer(|cx| super::close(Popup::Network, cx)),
            // Ctrl+1..7, as in a browser. (Tab goes to the next field.)
            Nav::Ctrl(c) if c.is_ascii_digit() => {
                let n = c as usize - '0' as usize;
                let Some(tab) = n.checked_sub(1).and_then(|n| Tab::ALL.get(n)) else {
                    return false;
                };
                self.pick(*tab, window, cx);
            }
            Nav::Up | Nav::Down if self.tab == Tab::Ports => {
                let n = self.shown_ports(cx).len();
                self.port_selected = super::step(self.port_selected, n, nav == Nav::Down);
                self.port_scroll
                    .scroll_to_item(self.port_selected, ScrollStrategy::Nearest);
                cx.notify();
            }
            Nav::Enter { .. } if self.tab == Tab::Overview => cx.defer(tasks::start_check),
            Nav::Ctrl('r') => {
                self.refresh();
                cx.notify();
            }
            _ => return false,
        }
        true
    }
}

/// One line of a list: a label, a value, and a click that copies it.
fn copy_line(id: impl Into<ElementId>, label: &str, value: String, cx: &App) -> Stateful<Div> {
    let t = cx.theme();
    let copy = value.clone();
    h_flex()
        .id(id)
        .gap_2()
        .px_2()
        .py_0p5()
        .rounded(crate::ui::theme::look(cx).small_radius())
        .hover(|d| d.bg(t.list_hover))
        .cursor_pointer()
        .child(
            div()
                .flex_none()
                .w(px(76.))
                .text_xs()
                .text_color(t.muted_foreground)
                .child(label.to_string()),
        )
        .child(mono(value).flex_1().min_w_0().truncate())
        .on_click(move |_, _, cx| copy_text(copy.clone(), cx))
}

fn mono(text: impl Into<SharedString>) -> Div {
    div()
        .text_sm()
        .font_family("Cascadia Mono")
        .child(text.into())
}

/// The scrolling body of a tab.
fn scrolled(id: &'static str, body: Div) -> AnyElement {
    div()
        .id(id)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .child(body.px(px(SIDE)).pt_2().pb_6().gap_3())
        .into_any_element()
}

/// What an empty tool says before its first run.
fn empty(icon: Lucide, text: &str, cx: &App) -> Div {
    let t = cx.theme();
    v_flex()
        .w_full()
        .py_8()
        .gap_3()
        .items_center()
        .text_color(t.muted_foreground)
        .child(widgets::chip(icon, Hue::Network, 40.))
        .child(
            div()
                .max_w(px(420.))
                .text_sm()
                .text_center()
                .whitespace_normal()
                .child(text.to_string()),
        )
}

impl Render for NetworkView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pt(cx);
        let tabs: Vec<(Tab, Option<Lucide>, &'static str)> = Tab::ALL
            .into_iter()
            .map(|t| (t, None, t.label(p)))
            .collect();
        let me = cx.weak_entity();
        let bar = widgets::tabs("net-tab", &tabs, self.tab, cx, move |t, window, cx| {
            let _ = me.update(cx, |this, cx| this.pick(t, window, cx));
        });
        let embedded = self.host.is_some();
        let narrow = window.viewport_size().width < px(if embedded { 900. } else { 720. });
        let body = match self.tab {
            Tab::Overview => self.overview(narrow, cx),
            Tab::Route => self.route_tab(narrow, window, cx),
            Tab::Ping => self.ping_tab(narrow, cx),
            Tab::Dns => self.dns_tab(narrow, cx),
            Tab::Ports => self.ports_tab(narrow, cx),
            Tab::Watch => self.watch_tab(narrow, cx),
            Tab::Subnet => self.subnet_tab(narrow, cx),
        };
        let button = |id: &'static str, icon: Lucide, name: &'static str| {
            Button::new(id)
                .ghost()
                .small()
                .icon(icon)
                .accessibility_label(name)
                .tooltip(name)
        };
        let title = tr(p, "Network", "Rede");
        let head = h_flex()
            .flex_wrap()
            .px(px(SIDE))
            .pb_1()
            .gap_x_3()
            .gap_y_2()
            .items_center()
            .child(widgets::title(title, cx).flex_1())
            .child(bar)
            .when_some(self.host.clone(), |d, host| {
                d.child(
                    h_flex()
                        .child(
                            button(
                                "net-keys",
                                Lucide::Keyboard,
                                tr(p, "Shortcuts for these tools", "Atalhos destas ferramentas"),
                            )
                            .on_click(move |_, window, cx| {
                                let _ = host.update(cx, |s, cx| s.network_keys(window, cx));
                            }),
                        )
                        .child(
                            button(
                                "net-window",
                                Lucide::ExternalLink,
                                tr(p, "Open in a window of its own", "Abrir em janela própria"),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                let tab = this.tab;
                                cx.defer(move |cx| open(tab, None, cx));
                            })),
                        ),
                )
            });
        v_flex()
            .size_full()
            .text_color(cx.theme().foreground)
            .when(!embedded, |d| {
                d.child(super::title_bar(title, cx)).child(div().h_1())
            })
            .child(head)
            .child(super::backdrop::enter(
                SharedString::from(format!("net-{:?}", self.tab)),
                v_flex().flex_1().min_h_0().child(body),
                0,
                cx,
            ))
    }
}

/// Space at both sides of the page, as in the settings.
const SIDE: f32 = 22.;

/// The field shared by the host tools, with its button.
fn host_bar(field: &Entity<InputState>, button: Button, rest: Vec<AnyElement>) -> Div {
    h_flex()
        .w_full()
        .flex_wrap()
        .gap_2()
        .items_center()
        .child(
            div()
                .flex_1()
                .min_w(px(200.))
                .child(Input::new(field).prefix(Icon::new(IconName::Search).small())),
        )
        .child(button)
        .children(rest)
}

/// A regular window (title bar, resizable, stays open when it loses focus)
/// so it can sit beside other work.
fn options(cx: &App) -> WindowOptions {
    let title = cx
        .global::<Keywright>()
        .tr("Keywright: network", "Keywright: rede");
    let room = cx
        .primary_display()
        .map_or(size(px(1366.), px(728.)), |d| d.bounds().size);
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(
                px(940.).min(room.width - px(40.)),
                px(660.).min(room.height - px(90.)),
            ),
            cx,
        ))),
        titlebar: Some(super::own_title_bar(title)),
        window_min_size: Some(size(px(420.), px(320.))),
        window_background: theme::behind(cx),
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
        cx.new(|cx| NetworkView::new(None, window, cx))
    });
}

/// The tool of an action: `network.route` or `network.route:example.com`.
pub fn tool(id: &str) -> Option<Tab> {
    Some(match keywright_core::actions::split(id).0 {
        "network.route" => Tab::Route,
        "network.ping" => Tab::Ping,
        "network.dns" => Tab::Dns,
        "network.ports" => Tab::Ports,
        "network.watch" => Tab::Watch,
        "network.subnet" => Tab::Subnet,
        _ => return None,
    })
}

/// Opens one tool, and starts it when there is a host.
pub fn open(tab: Tab, host: Option<String>, cx: &mut App) {
    cx.global_mut::<Keywright>().network_goto = Some(Goto { tab, host });
    show(cx);
}
