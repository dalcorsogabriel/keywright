//! Command palette (Hyper+Space by default): every command, app shortcut,
//! installed app, macro, snippet and settings page in one search box, plus
//! a calculator ("12*7+3" → Enter copies 87) and small network tools
//! ("ping example.com", "port 443", "192.168.1.10/24"; D-038).

use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::actions::{ACTIONS, Group};
use keywright_core::clip::Content;
use keywright_core::look::PRESETS;
use keywright_core::net::Fault;
use keywright_core::tools::{self, Tool};
use keywright_core::{actions, calc, find, fuzzy};

use super::pictures;
use super::settings::Page;
use super::{Nav, Navigable, Popup, theme, widgets};
use crate::ui::assets::Lucide;
use crate::win::app::{self, Keywright};
use crate::win::{diag, net, probe, tasks};

#[derive(Clone)]
struct Entry {
    /// Action id run on Enter.
    action: String,
    label: String,
    detail: String,
    icon: Icon,
    keys: Option<String>,
    /// Lower rank sorts first when the query is empty.
    rank: u8,
}

pub struct Palette {
    input: Entity<InputState>,
    entries: Vec<Entry>,
    apps_seen: usize,
    shown: Vec<usize>,
    /// Calculator result for the current query.
    calc: Option<String>,
    /// Network tool typed in the box, and its answer.
    tool: Option<(Tool, Answer)>,
    selected: usize,
    scroll: ScrollHandle,
    _subs: Vec<Subscription>,
}

/// What a tool row shows.
#[derive(Clone, PartialEq)]
enum Answer {
    /// Waits for Enter: it uses the network.
    Ready,
    Running,
    Lines(Vec<String>),
}

/// Runs a tool. Blocking; called on a thread.
fn run_tool(t: &Tool, pt: bool) -> Vec<String> {
    let tr = |en: &'static str, p: &'static str| if pt { p } else { en };
    let failed = |e: Fault| vec![format!("{} {}", tr("Failed:", "Falhou:"), e.text(pt))];
    match t {
        Tool::Ping(h) => match probe::resolve(h) {
            Ok(list) => list
                .first()
                .map(|ip| format!("{ip}: {}", diag::pings(*ip, 4).text(pt)))
                .into_iter()
                .collect(),
            Err(e) => failed(e),
        },
        Tool::Route(_) => Vec::new(), // opens the network window
        Tool::Dns(h) => match probe::resolve(h) {
            Ok(list) => list.iter().map(ToString::to_string).collect(),
            Err(e) => failed(e),
        },
        Tool::Port { host: None, port } => {
            let hits: Vec<String> = net::listeners()
                .iter()
                .filter(|l| l.port == *port)
                .map(|l| {
                    format!(
                        "{} {} · {} ({})",
                        l.proto.label(),
                        l.endpoint(),
                        l.process,
                        l.pid
                    )
                })
                .collect();
            if hits.is_empty() {
                vec![
                    tr(
                        "Nothing uses it: the port is free",
                        "Ninguém usa: a porta está livre",
                    )
                    .into(),
                ]
            } else {
                hits
            }
        }
        Tool::Port {
            host: Some(h),
            port,
        } => match probe::resolve(h) {
            Ok(list) => {
                let mut why = String::new();
                for ip in list.into_iter().take(4) {
                    match probe::port(ip, *port, Duration::from_secs(3)) {
                        Ok(ms) => {
                            return vec![format!("{} · {ip} · {ms} ms", tr("Open", "Aberta"))];
                        }
                        Err(e) => why = format!("{ip}: {}", e.text(pt)),
                    }
                }
                vec![why]
            }
            Err(e) => failed(e),
        },
        Tool::Subnet(s) => s
            .lines(pt)
            .into_iter()
            .map(|(l, v)| format!("{l}: {v}"))
            .collect(),
    }
}

/// Icon of an action, by what it does.
pub fn action_icon(id: &str) -> Icon {
    match actions::split(id).0 {
        "launch" => Lucide::Rocket.into(),
        "macro.play" => Lucide::Play.into(),
        "snippet.insert" => Lucide::WandSparkles.into(),
        "profile.load" => Lucide::CircleUser.into(),
        "dns.set" => Lucide::Globe.into(),
        "desk.save" | "desk.restore" => Lucide::LayoutGrid.into(),
        "palette.open" => Lucide::Command.into(),
        "screen.copy_text" => Lucide::Type.into(),
        "shelf.toggle" => Lucide::Layers.into(),
        "everything.search" => Lucide::FolderSearch.into(),
        "queue.toggle" | "queue.paste_next" => Lucide::ListPlus.into(),
        "help.cheatsheet" => Lucide::Keyboard.into(),
        "look.toggle_mode" => Lucide::Sun.into(),
        "look.style" => IconName::Palette.into(),
        "settings.find" => Lucide::Search.into(),
        "core.toggle_pause" => Lucide::Pause.into(),
        "core.reload" | "app.check_updates" => Lucide::RefreshCw.into(),
        "core.quit" => Lucide::Power.into(),
        "clipboard.paste_plain" => Lucide::ClipboardPaste.into(),
        "clipboard.clear" => Lucide::Eraser.into(),
        "clipboard.toggle_capture" => Lucide::EyeOff.into(),
        "window.toggle_topmost" => Lucide::Pin.into(),
        "window.ghost" | "window.unghost_all" => Lucide::Eye.into(),
        "window.maximize_in_zone" | "window.almost_maximize" => Lucide::Maximize.into(),
        "window.zone_left" => Lucide::ArrowLeft.into(),
        "window.zone_right" => Lucide::ArrowRight.into(),
        "window.zone_up" => Lucide::ArrowUp.into(),
        "window.zone_down" => Lucide::ArrowDown.into(),
        "window.monitor_next" | "window.monitor_prev" => Lucide::Monitor.into(),
        "audio.mixer" => Lucide::SlidersHorizontal.into(),
        "audio.mute" | "audio.app_mute" => Lucide::VolumeX.into(),
        "audio.mic_mute" => Lucide::MicOff.into(),
        "audio.next_input" => Lucide::Mic.into(),
        "audio.next_output" | "audio.solo" => Lucide::Headphones.into(),
        "media.play_pause" | "macro.play_last" => Lucide::Play.into(),
        "macro.stop" => Lucide::Square.into(),
        "awake.toggle" => Lucide::Coffee.into(),
        "network.check" => Lucide::Stethoscope.into(),
        "network.route" => Lucide::Route.into(),
        "network.ping" => Lucide::Activity.into(),
        "network.dns" | "system.public_ip" => Lucide::Globe.into(),
        "network.watch" => Lucide::Radar.into(),
        "network.subnet" => Lucide::Calculator.into(),
        "power.next_plan" | "power.battery" => Lucide::Zap.into(),
        "system.clean_temp" => Lucide::BrushCleaning.into(),
        "system.empty_recycle_bin" => Lucide::Recycle.into(),
        "system.screen_off" => Lucide::MonitorOff.into(),
        "system.lock" => Lucide::Shield.into(),
        "log.open" => Lucide::FileText.into(),
        a => actions::find(a).map_or(Lucide::Command.into(), |i| group_icon(i.group)),
    }
}

fn group_icon(g: Group) -> Icon {
    match g {
        Group::General => IconName::Settings.into(),
        Group::Clipboard => Lucide::Clipboard.into(),
        Group::Windows => Lucide::AppWindow.into(),
        Group::Text => Lucide::Type.into(),
        Group::Audio => Lucide::Volume2.into(),
        Group::Macros => Lucide::Circle.into(),
        Group::Tools => Lucide::Wrench.into(),
        Group::Network => Lucide::Network.into(),
        Group::System => Lucide::Server.into(),
    }
}

fn build(cx: &App) -> Vec<Entry> {
    let st = cx.global::<Keywright>();
    let lang = st.lang;
    let pt = st.pt();
    let mut out = Vec::new();
    for l in &st.settings.launchers {
        let id = format!("launch:{}", l.id);
        out.push(Entry {
            keys: st.keys_label_for(&id),
            label: format!("{} {}", if pt { "Abrir" } else { "Open" }, l.name),
            detail: l.target.clone(),
            icon: Lucide::Rocket.into(),
            action: id,
            rank: 0,
        });
    }
    for a in ACTIONS {
        out.push(Entry {
            action: a.id.to_string(),
            label: a.label(lang).to_string(),
            detail: a.group.label(lang).to_string(),
            icon: action_icon(a.id),
            keys: st.keys_label_for(a.id),
            rank: 1,
        });
    }
    for m in &st.macros.macros {
        let id = format!("macro.play:{}", m.name);
        out.push(Entry {
            keys: st.keys_label_for(&id),
            label: format!(
                "{} {}",
                if pt { "Tocar macro" } else { "Play macro" },
                m.name
            ),
            detail: format!(
                "{} {} · {:.1} s",
                m.steps.len(),
                if pt { "passos" } else { "steps" },
                keywright_core::macros::duration_ms(m) as f32 / 1000.
            ),
            icon: Lucide::Play.into(),
            action: id,
            rank: 2,
        });
    }
    for s in st.snippets.iter().filter(|s| s.enabled) {
        let first: String = s
            .replace
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(60)
            .collect();
        out.push(Entry {
            action: format!("snippet.insert:{}", s.trigger),
            label: s.label.clone().filter(|l| !l.is_empty()).unwrap_or(first),
            detail: s.trigger.clone(),
            icon: Lucide::WandSparkles.into(),
            keys: None,
            rank: 3,
        });
    }
    for d in &st.desks.desks {
        let id = format!("desk.restore:{}", d.name);
        out.push(Entry {
            keys: st.keys_label_for(&id),
            label: st.action_label(&id),
            detail: d.summary(),
            icon: action_icon(&id),
            action: id,
            rank: 2,
        });
    }
    for choice in tasks::dns_choices(&st.settings) {
        let id = format!("dns.set:{choice}");
        out.push(Entry {
            keys: st.keys_label_for(&id),
            label: st.action_label(&id),
            detail: st
                .tr("asks for administrator", "pede administrador")
                .to_string(),
            icon: action_icon(&id),
            action: id,
            rank: 4,
        });
    }
    let current = &st.settings.general.profile;
    for name in crate::win::app::list_profiles(cx) {
        if name.eq_ignore_ascii_case(current) {
            continue;
        }
        let id = format!("profile.load:{name}");
        out.push(Entry {
            keys: st.keys_label_for(&id),
            label: st.action_label(&id),
            detail: if pt { "Perfil" } else { "Profile" }.to_string(),
            icon: Lucide::CircleUser.into(),
            action: id,
            rank: 2,
        });
    }
    for p in Page::ALL {
        out.push(Entry {
            action: format!("settings.page:{}", p.id()),
            label: format!(
                "{}: {}",
                if pt { "Configurações" } else { "Settings" },
                p.title(pt)
            ),
            detail: String::new(),
            icon: IconName::Settings2.into(),
            keys: None,
            rank: 4,
        });
    }
    // Every setting and style, only once something is typed.
    for e in find::ENTRIES.iter().filter(|e| !e.whole) {
        let Some(page) = Page::from_id(e.page) else {
            continue;
        };
        out.push(Entry {
            action: format!("settings.page:{}", e.place()),
            label: e.name(pt).to_string(),
            detail: super::settings::path(page, pt),
            icon: IconName::Settings2.into(),
            keys: None,
            rank: 5,
        });
    }
    let own = st.settings.styles.iter().map(|s| s.name.clone());
    for name in own.chain(PRESETS.iter().map(|x| x.id.to_string())) {
        let id = format!("look.style:{name}");
        out.push(Entry {
            label: st.action_label(&id),
            detail: st
                .tr(
                    "Changes how Keywright looks",
                    "Muda a aparência do Keywright",
                )
                .into(),
            icon: action_icon(&id),
            action: id,
            keys: None,
            rank: 5,
        });
    }
    for a in &st.apps {
        out.push(Entry {
            action: format!("app.open:{}", a.target),
            label: a.name.clone(),
            detail: "App".into(),
            icon: IconName::SquareTerminal.into(),
            keys: None,
            rank: 5,
        });
    }
    out
}

impl Palette {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pt = cx.global::<Keywright>().pt();
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if pt {
                "Digite um comando, app, snippet ou conta…"
            } else {
                "Type a command, app, snippet or sum…"
            })
        });
        let subs = vec![
            cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.filter(cx);
                }
            }),
            // The Start menu list arrives a moment after opening.
            cx.observe_global::<Keywright>(|this, cx| {
                let n = cx.global::<Keywright>().apps.len();
                if n != this.apps_seen {
                    this.apps_seen = n;
                    this.entries = build(cx);
                    this.filter(cx);
                }
            }),
            super::intercept(window, cx),
        ];
        input.update(cx, |i, cx| i.focus(window, cx));
        super::close_on_blur(Popup::Palette, window, cx);
        cx.defer(app::refresh_apps);
        let entries = build(cx);
        let mut p = Palette {
            input,
            apps_seen: cx.global::<Keywright>().apps.len(),
            entries,
            shown: Vec::new(),
            calc: None,
            tool: None,
            selected: 0,
            scroll: ScrollHandle::new(),
            _subs: subs,
        };
        p.filter(cx);
        p
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        // A text pasted by mistake is not worth comparing with everything.
        let q: String = self.input.read(cx).value().chars().take(200).collect();
        let q = q.trim();
        self.calc =
            if q.chars().any(|c| c.is_ascii_digit()) && q.chars().any(|c| "+-*/^%(".contains(c)) {
                calc::eval(q).map(calc::format)
            } else {
                None
            };
        let tool = tools::parse(q);
        if self.tool.as_ref().map(|(t, _)| t) != tool.as_ref() {
            let pt = cx.global::<Keywright>().pt();
            self.tool = tool.map(|t| {
                // Subnet sums need no network: show them at once.
                let a = match &t {
                    Tool::Subnet(_) => Answer::Lines(run_tool(&t, pt)),
                    _ => Answer::Ready,
                };
                (t, a)
            });
        }
        if self.tool.is_some() {
            self.calc = None; // "192.168.1.10/24" is not a division
        }
        self.shown = if q.is_empty() {
            // Commands and app shortcuts first; installed apps only when searched.
            (0..self.entries.len())
                .filter(|i| self.entries[*i].rank < 5)
                .collect()
        } else {
            let keys: Vec<String> = self
                .entries
                .iter()
                .map(|e| format!("{} {}", e.label, e.detail))
                .collect();
            let ranked = fuzzy::rank(q, &keys, |s| s.as_str());
            let named = |i: &usize| find::typed_in(q, &self.entries[*i].label);
            // Settings and commands also answer to words that are not in
            // their names: before the names that merely have the letters,
            // unless the words had to be guessed.
            let f = find::find(q);
            let places = f.settings.iter().take(8);
            let places = places.map(|e| format!("settings.page:{}", e.place()));
            let ids = f.commands.iter().take(4).map(|a| a.id.to_string());
            let known: Vec<usize> = places
                .chain(ids)
                .filter_map(|id| self.entries.iter().position(|x| x.action == id))
                .collect();
            let mut shown: Vec<usize> = ranked.iter().copied().filter(named).collect();
            shown.extend((0..self.entries.len()).filter(named));
            if f.sure {
                shown.extend(&known);
            }
            shown.extend(ranked.into_iter().take(100));
            shown.extend(known);
            let mut seen = std::collections::HashSet::new();
            shown.retain(|i| seen.insert(*i));
            shown
        };
        self.shown.truncate(120);
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn rows(&self) -> usize {
        self.shown.len() + self.offset()
    }

    /// Rows above the commands: the sum or the tool.
    fn offset(&self) -> usize {
        usize::from(self.calc.is_some() || self.tool.is_some())
    }

    /// Enter on the tool row: run it, or copy what it found.
    fn use_tool(&mut self, cx: &mut Context<Self>) {
        let pt = cx.global::<Keywright>().pt();
        let Some((tool, answer)) = &mut self.tool else {
            return;
        };
        match answer {
            Answer::Running => {}
            Answer::Lines(l) => {
                let text = l.join("\r\n");
                cx.defer(move |cx| {
                    super::close(Popup::Palette, cx);
                    super::menus::copy_text(text, cx);
                });
            }
            Answer::Ready if matches!(tool, Tool::Route(_)) => {
                let Tool::Route(host) = tool.clone() else {
                    return;
                };
                cx.defer(move |cx| {
                    super::close(Popup::Palette, cx);
                    super::network::open(super::network::Tab::Route, Some(host), cx);
                });
            }
            Answer::Ready => {
                *answer = Answer::Running;
                let job = tool.clone();
                let (tx, rx) = futures::channel::oneshot::channel();
                std::thread::spawn({
                    let job = job.clone();
                    move || {
                        let _ = tx.send(run_tool(&job, pt));
                    }
                });
                cx.spawn(async move |this, cx| {
                    let Ok(lines) = rx.await else { return };
                    let _ = this.update(cx, |this, cx| {
                        // Only if the box still asks for the same thing.
                        if let Some((t, a)) = &mut this.tool
                            && *t == job
                        {
                            *a = Answer::Lines(lines);
                            cx.notify();
                        }
                    });
                })
                .detach();
                cx.notify();
            }
        }
    }

    fn run(&mut self, row: usize, cx: &mut Context<Self>) {
        let pt = cx.global::<Keywright>().pt();
        if self.tool.is_some() && row == 0 {
            self.use_tool(cx);
            return;
        }
        if let Some(result) = self.calc.clone()
            && row == 0
        {
            {
                cx.defer(move |cx| {
                    super::close(Popup::Palette, cx);
                    app::copy_content(Content::Text(result.clone()), cx);
                    let msg = if pt {
                        format!("{result} copiado")
                    } else {
                        format!("{result} copied")
                    };
                    super::osd::show(&msg, cx);
                });
                return;
            }
        }
        let ix = row - self.offset();
        let Some(e) = self
            .shown
            .get(ix)
            .and_then(|i| self.entries.get(*i))
            .cloned()
        else {
            return;
        };
        cx.defer(move |cx| app::run_from_popup(Popup::Palette, e.action, cx));
    }
}

impl Navigable for Palette {
    fn nav(&mut self, nav: Nav, _window: &mut Window, cx: &mut Context<Self>) -> bool {
        match nav {
            Nav::Up | Nav::Down => {
                self.selected = super::step(self.selected, self.rows(), nav == Nav::Down);
                self.scroll.scroll_to_item(self.selected);
                cx.notify();
            }
            Nav::Enter { .. } => self.run(self.selected, cx),
            Nav::Escape => cx.defer(|cx| super::close(Popup::Palette, cx)),
            _ => return false,
        }
        true
    }
}

/// The part of the app an action belongs to, for its colour.
pub fn hue(action: &str) -> theme::Hue {
    use theme::Hue;
    match actions::split(action).0 {
        "launch" => Hue::Home,
        "macro.play" => Hue::Macros,
        "snippet.insert" => Hue::Text,
        "settings.page" | "profile.load" | "look.style" => Hue::Settings,
        "desk.save" | "desk.restore" => Hue::Windows,
        "dns.set" => Hue::Network,
        "app.open" => Hue::Files,
        a => match actions::find(a).map(|i| i.group) {
            Some(Group::Clipboard | Group::Text) => Hue::Text,
            Some(Group::Windows) => Hue::Windows,
            Some(Group::Audio) => Hue::Sound,
            Some(Group::Macros) => Hue::Macros,
            Some(Group::Tools) => Hue::Files,
            Some(Group::Network) => Hue::Network,
            Some(Group::System) => Hue::Pc,
            _ => Hue::Keyboard,
        },
    }
}

impl Palette {
    /// The right side: what the chosen command does.
    fn detail(&self, e: &Entry, cx: &mut Context<Self>) -> Div {
        let st = cx.global::<Keywright>();
        let (pt, lang) = (st.pt(), st.lang);
        let tr = |en: &'static str, p: &'static str| if pt { p } else { en };
        let t = cx.theme().clone();
        let (id, arg) = actions::split(&e.action);
        let known = actions::find(id);
        let about = match known {
            Some(a) => a.help(lang).to_string(),
            None => e.detail.clone(),
        };
        // What a snippet types is worth seeing before it is typed.
        let text = (id == "snippet.insert")
            .then(|| {
                let s = st
                    .snippets
                    .iter()
                    .find(|s| Some(s.trigger.as_str()) == arg)?;
                Some(s.replace.chars().take(400).collect::<String>())
            })
            .flatten();
        let picture = text
            .is_none()
            .then(|| pictures::draw_one(pictures::of_action(&e.action), cx));
        let action = e.action.clone();
        let can_bind = !matches!(id, "app.open" | "settings.page" | "look.style");
        let keys = e.keys.as_ref().map(|k| widgets::keys(k, cx));
        let none = keys.is_none() && can_bind;
        v_flex()
            .size_full()
            .p_5()
            .gap_4()
            .items_center()
            .justify_center()
            .children(picture)
            .when(text.is_some(), |d| {
                d.child(widgets::chip(Lucide::WandSparkles, hue(&e.action), 44.))
            })
            .child(
                v_flex()
                    .w_full()
                    .gap_1p5()
                    .items_center()
                    .child(
                        div()
                            .w_full()
                            .text_center()
                            .whitespace_normal()
                            .font_family(theme::look(cx).title_font())
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(e.label.clone()),
                    )
                    .when(!about.is_empty(), |d| {
                        d.child(
                            div()
                                .w_full()
                                .text_center()
                                .text_sm()
                                .whitespace_normal()
                                .line_clamp(5)
                                .text_color(t.muted_foreground)
                                .child(about),
                        )
                    }),
            )
            .children(text.map(|x| {
                div()
                    .w_full()
                    .max_h(px(140.))
                    .overflow_hidden()
                    .p_3()
                    .rounded(theme::look(cx).small_radius())
                    .bg(t.secondary)
                    .text_xs()
                    .font_family("Cascadia Mono")
                    .whitespace_normal()
                    .child(x)
            }))
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .children(keys)
                    .when(none, |d| {
                        d.child(widgets::muted(
                            tr("No shortcut yet", "Ainda sem atalho"),
                            cx,
                        ))
                    })
                    .when(can_bind, |d| {
                        d.child(
                            Button::new("palette-keys")
                                .ghost()
                                .xsmall()
                                .icon(Lucide::Keyboard)
                                .label(tr("Change", "Mudar"))
                                .tooltip(tr(
                                    "Choose the keys in the settings",
                                    "Escolher as teclas nas configurações",
                                ))
                                .on_click(move |_, _, cx| {
                                    let action = action.clone();
                                    cx.defer(move |cx| {
                                        super::close(Popup::Palette, cx);
                                        super::settings::open_shortcut(&action, cx);
                                    })
                                }),
                        )
                    }),
            )
    }

    /// A row that is not a command: the sum or the tool.
    fn special(
        &self,
        icon: Lucide,
        text: AnyElement,
        hint: &'static str,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let active = self.selected == 0;
        h_flex()
            .id("special")
            .items_start()
            .gap_3()
            .px_3()
            .py_2()
            .map(|d| {
                if active {
                    widgets::chosen(d, cx)
                } else {
                    widgets::not_chosen(d, cx)
                }
            })
            .child(widgets::chip(icon, theme::Hue::Network, 26.).on(active))
            .child(div().flex_1().min_w_0().child(text))
            .child(
                div()
                    .flex_none()
                    .text_xs()
                    .text_color(widgets::chosen_muted(cx))
                    .child(hint),
            )
            .on_click(cx.listener(|this, _, _, cx| this.run(0, cx)))
            .into_any_element()
    }
}

impl Render for Palette {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let pt = cx.global::<Keywright>().pt();
        let tr = |en: &'static str, p: &'static str| if pt { p } else { en };
        let mut rows: Vec<AnyElement> = Vec::new();
        if let Some(result) = &self.calc {
            let text = div()
                .text_lg()
                .font_weight(FontWeight::SEMIBOLD)
                .child(format!("= {result}"))
                .into_any_element();
            let hint = tr("Enter copies", "Enter copia");
            rows.push(self.special(Lucide::Calculator, text, hint, cx));
        }
        if let Some((tool, answer)) = &self.tool {
            let hint = match answer {
                Answer::Ready => tr("Enter runs", "Enter roda"),
                Answer::Running => tr("Measuring…", "Medindo…"),
                Answer::Lines(_) => tr("Enter copies", "Enter copia"),
            };
            let lines = match answer {
                Answer::Lines(l) => l.clone(),
                _ => Vec::new(),
            };
            let text = v_flex()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(tool.title(pt)),
                )
                .children(
                    lines
                        .into_iter()
                        .take(12)
                        .map(|l| div().text_sm().font_family("Cascadia Mono").child(l)),
                )
                .into_any_element();
            rows.push(self.special(Lucide::Network, text, hint, cx));
        }
        let offset = self.offset();
        for (i, ix) in self.shown.iter().enumerate() {
            let row = i + offset;
            let e = &self.entries[*ix];
            let active = row == self.selected;
            let keys = e.keys.as_ref().map(|k| widgets::keys(k, cx));
            let ink = if active {
                None
            } else {
                Some(hue(&e.action).icon(cx))
            };
            rows.push(
                h_flex()
                    .id(("p", row))
                    .gap_3()
                    .px_3()
                    .py_1p5()
                    .items_center()
                    .map(|d| {
                        if active {
                            widgets::chosen(d, cx).font_weight(FontWeight::MEDIUM)
                        } else {
                            widgets::not_chosen(d, cx)
                        }
                    })
                    .child(match ink {
                        Some(c) => e.icon.clone().text_color(c),
                        None => e.icon.clone(),
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .child(e.label.clone()),
                    )
                    .children(keys)
                    // Moving the mouse chooses; a list that scrolls under a
                    // still mouse does not.
                    .on_mouse_move(cx.listener(move |this, _, _, cx| {
                        if this.selected != row {
                            this.selected = row;
                            cx.notify();
                        }
                    }))
                    .on_click(cx.listener(move |this, _, _, cx| this.run(row, cx)))
                    .into_any_element(),
            );
        }
        let empty = rows.is_empty();
        let chosen = self
            .selected
            .checked_sub(offset)
            .and_then(|i| self.shown.get(i))
            .map(|i| self.entries[*i].clone());
        let wide = window.viewport_size().width > px(640.);
        let detail = chosen.filter(|_| wide).map(|e| self.detail(&e, cx));
        super::frame(cx)
            // A click anywhere in the popup gives the keys back to the search
            // field, so Esc, arrows and typing keep working.
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.input.update(cx, |i, cx| i.focus(window, cx));
                }),
            )
            .child(
                super::search_bar(Lucide::Command, theme::Hue::Home, &self.input, cx)
                    .child(widgets::keys("Esc", cx)),
            )
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .items_start()
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .child(
                                v_flex()
                                    .id("palette-list")
                                    .size_full()
                                    .pl_2()
                                    .pr_4()
                                    .py_2()
                                    .gap_0p5()
                                    .overflow_y_scroll()
                                    .track_scroll(&self.scroll)
                                    .children(rows)
                                    .when(empty, |d| {
                                        d.child(
                                            div()
                                                .p_4()
                                                .text_sm()
                                                .text_color(theme.muted_foreground)
                                                .child(tr("Nothing found.", "Nada encontrado.")),
                                        )
                                    }),
                            )
                            .child(widgets::bar("palette-bar", &self.scroll)),
                    )
                    .children(detail.map(|d| {
                        div()
                            .flex_none()
                            .w(px(300.))
                            .h_full()
                            .border_l_1()
                            .border_color(theme.border)
                            .child(d)
                    })),
            )
            .child(super::hint(
                tr(
                    "↑↓ choose · Enter run · also: 12*7 · ping site.com · route site.com · port 443 · 10.0.0.5/24",
                    "↑↓ escolher · Enter rodar · também: 12*7 · ping site.com · rota site.com · porta 443 · 10.0.0.5/24",
                ),
                cx,
            ))
    }
}

pub fn toggle(cx: &mut App) {
    let options = super::popup_options(800., 460., cx);
    super::toggle(Popup::Palette, options, cx, |window, cx| {
        cx.new(|cx| Palette::new(window, cx))
    });
}
