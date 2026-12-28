//! The settings window (D-027): a custom title bar with the logo, a sidebar
//! that collapses to icons when the window is narrow, and pages of cards
//! whose rows stack instead of cutting their text. Every change is saved to
//! settings.toml at once; the file stays hand-editable and hot-reloads.

mod arrange;
mod editors;
mod extras;
mod find;
mod home;
mod look;
mod pages;
mod system;
mod util;

use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::settings::{Launcher, Settings};

use super::Popup;
use super::assets::Lucide;
use super::theme::{self, Hue};
use super::widgets::{self, Tone};
use super::{backdrop, hints, pictures};
use crate::win::app::{self, Keywright};
pub(crate) use find::path;
pub(crate) use pages::ago;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Home,
    Shortcuts,
    Keyboard,
    Launchers,
    Windows,
    Clipboard,
    Snippets,
    Macros,
    Audio,
    Search,
    Network,
    System,
    General,
    Look,
    About,
}

/// An entry of the sidebar: one part of the app, with one or more pages.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Section {
    Home,
    Keyboard,
    Text,
    Windows,
    Macros,
    Audio,
    Files,
    Network,
    Pc,
    Settings,
}

impl Section {
    const ALL: [Section; 10] = [
        Section::Home,
        Section::Keyboard,
        Section::Text,
        Section::Windows,
        Section::Macros,
        Section::Audio,
        Section::Files,
        Section::Network,
        Section::Pc,
        Section::Settings,
    ];

    fn pages(self) -> &'static [Page] {
        match self {
            Section::Home => &[Page::Home],
            Section::Keyboard => &[Page::Shortcuts, Page::Keyboard, Page::Launchers],
            Section::Text => &[Page::Clipboard, Page::Snippets],
            Section::Windows => &[Page::Windows],
            Section::Macros => &[Page::Macros],
            Section::Audio => &[Page::Audio],
            Section::Files => &[Page::Search],
            Section::Network => &[Page::Network],
            Section::Pc => &[Page::System],
            Section::Settings => &[Page::General, Page::Look, Page::About],
        }
    }

    fn title(self, p: bool) -> &'static str {
        match self {
            Section::Home => tr(p, "Home", "Início"),
            Section::Keyboard => tr(p, "Keyboard & mouse", "Teclado e mouse"),
            Section::Text => tr(p, "Clipboard & text", "Cópias e textos"),
            Section::Windows => tr(p, "Windows", "Janelas"),
            Section::Macros => "Macros",
            Section::Audio => tr(p, "Sound", "Som"),
            Section::Files => tr(p, "Files", "Arquivos"),
            Section::Network => tr(p, "Network", "Rede"),
            Section::Pc => tr(p, "This PC", "Este PC"),
            Section::Settings => tr(p, "Settings", "Ajustes"),
        }
    }

    fn icon(self) -> Lucide {
        match self {
            Section::Home => Lucide::House,
            Section::Keyboard => Lucide::Keyboard,
            Section::Text => Lucide::Clipboard,
            Section::Windows => Lucide::AppWindow,
            Section::Macros => Lucide::Play,
            Section::Audio => Lucide::Volume2,
            Section::Files => Lucide::FolderSearch,
            Section::Network => Lucide::Network,
            Section::Pc => Lucide::Monitor,
            Section::Settings => Lucide::Settings,
        }
    }

    fn hue(self) -> Hue {
        match self {
            Section::Home => Hue::Home,
            Section::Keyboard => Hue::Keyboard,
            Section::Text => Hue::Text,
            Section::Windows => Hue::Windows,
            Section::Macros => Hue::Macros,
            Section::Audio => Hue::Sound,
            Section::Files => Hue::Files,
            Section::Network => Hue::Network,
            Section::Pc => Hue::Pc,
            Section::Settings => Hue::Settings,
        }
    }
}

impl Page {
    fn section(self) -> Section {
        Section::ALL
            .into_iter()
            .find(|s| s.pages().contains(&self))
            .unwrap_or(Section::Home)
    }

    pub const ALL: [Page; 15] = [
        Page::Home,
        Page::Shortcuts,
        Page::Keyboard,
        Page::Launchers,
        Page::Windows,
        Page::Clipboard,
        Page::Snippets,
        Page::Macros,
        Page::Audio,
        Page::Search,
        Page::Network,
        Page::System,
        Page::General,
        Page::Look,
        Page::About,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Page::Home => "home",
            Page::Shortcuts => "shortcuts",
            Page::Keyboard => "keyboard",
            Page::Launchers => "apps",
            Page::Windows => "windows",
            Page::Clipboard => "clipboard",
            Page::Snippets => "snippets",
            Page::Macros => "macros",
            Page::Audio => "audio",
            Page::Search => "search",
            Page::Network => "network",
            Page::System => "system",
            Page::General => "general",
            Page::Look => "look",
            Page::About => "about",
        }
    }

    pub fn from_id(id: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|p| p.id() == id)
    }

    pub fn title(self, pt: bool) -> &'static str {
        let (en, p) = match self {
            Page::Home => ("Home", "Início"),
            Page::Shortcuts => ("Shortcuts", "Atalhos"),
            Page::Keyboard => ("Keys & mouse", "Teclas e mouse"),
            Page::Launchers => ("Apps", "Apps"),
            Page::Windows => ("Windows", "Janelas"),
            Page::Clipboard => ("Clipboard", "Área de transferência"),
            Page::Snippets => ("Snippets", "Snippets"),
            Page::Macros => ("Macros", "Macros"),
            Page::Audio => ("Sound", "Som"),
            Page::Search => ("Search & shelf", "Busca e prateleira"),
            Page::Network => ("Network", "Rede"),
            Page::System => ("This PC", "Este PC"),
            Page::General => ("General", "Geral"),
            Page::Look => ("Appearance", "Aparência"),
            Page::About => ("About", "Sobre"),
        };
        if pt { p } else { en }
    }

    /// Pages of short rows have a panel beside them that explains the row
    /// under the pointer; this is what it says before there is one.
    fn panel(self, p: bool) -> Option<&'static str> {
        Some(match self {
            Page::Keyboard => tr(
                p,
                "One key you hold to reach everything else.",
                "Uma tecla que você segura para chegar em todo o resto.",
            ),
            Page::Windows => tr(
                p,
                "Hold a key and drag a window by any point.",
                "Segure uma tecla e arraste a janela por qualquer ponto.",
            ),
            Page::Clipboard => tr(
                p,
                "What you copied before, encrypted on this PC.",
                "O que você copiou antes, criptografado neste PC.",
            ),
            Page::Audio => tr(
                p,
                "A volume for each app, and for calls.",
                "Um volume para cada app, e para chamadas.",
            ),
            Page::Search => tr(
                p,
                "Find files as you type, and keep some at hand.",
                "Ache arquivos enquanto digita e deixe alguns à mão.",
            ),
            Page::System => tr(
                p,
                "This PC at a glance, and small cleaning jobs.",
                "Este PC num relance, e pequenas limpezas.",
            ),
            Page::General => tr(
                p,
                "How Keywright starts and what it tells you.",
                "Como o Keywright inicia e o que ele avisa.",
            ),
            _ => return None,
        })
    }
}

/// Picks the English or Portuguese text.
pub(crate) fn tr(pt: bool, en: &'static str, p: &'static str) -> &'static str {
    if pt { p } else { en }
}

/// Keywright's settings, for reading in render code.
pub(crate) fn st(cx: &App) -> &Settings {
    &cx.global::<Keywright>().settings
}

pub(crate) fn pt(cx: &App) -> bool {
    cx.global::<Keywright>().pt()
}

/// A text field that is created once and kept by the view.
fn field(
    placeholder: &str,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Entity<InputState> {
    let placeholder = placeholder.to_string();
    cx.new(|cx| InputState::new(window, cx).placeholder(placeholder))
}

pub struct SettingsView {
    page: Page,
    scroll: ScrollHandle,
    /// Last result shown under the page title (saved, exported, error...).
    status: Option<(String, Tone)>,
    /// Action whose keys are being recorded.
    capturing: Option<String>,
    capture_gen: u64,
    /// A dangerous button waiting for its second click.
    confirm: Option<String>,
    /// Output devices, read when the Audio page opens.
    outputs: Option<Vec<crate::win::audio::Output>>,
    /// Other tools doing the same job, checked when Home opens.
    overlaps: Option<Vec<keywright_core::coexist::Overlap>>,
    /// System page snapshot, read when the page opens.
    system: Option<system::Snapshot>,
    /// The network tools, alive while their page is open.
    network: Option<Entity<super::network::NetworkView>>,
    /// What the blocks of the Home page show; alive while it is open.
    live: Option<home::Live>,
    /// The Home page shows the choice of its blocks instead of them.
    arranging: bool,
    /// Counts page changes, so each one moves its content in.
    turns: usize,
    /// Width of the page in the last frame, without the panel.
    room: f32,
    /// Appearance page: which colour is open for editing, and its code.
    look_edit: Option<look::Slot>,
    /// Where the sliders of the colour editor stand.
    look_hsl: Option<(f32, f32, f32)>,
    look_hex: Entity<InputState>,
    /// Appearance page: the style being named; `Some("")` = a new one.
    style_edit: Option<String>,
    style_name: Entity<InputState>,

    // The search.
    find: Entity<InputState>,
    /// The results show instead of the page.
    finding: bool,
    find_sel: usize,
    /// A row to scroll to once it is drawn, and what to show when the page
    /// leaves it out.
    aim: Option<Option<String>>,
    /// Counts the rows found, so each one stands out for its own time.
    shine: usize,

    // Shortcuts page.
    filter: Entity<InputState>,

    // Keyboard page.
    remap_from: Entity<InputState>,
    remap_to: Entity<InputState>,
    remap_app: Entity<InputState>,
    accent_key: Entity<InputState>,
    accent_chars: Entity<InputState>,

    // Windows page: name for a saved desk.
    desk_name: Entity<InputState>,

    // App shortcuts page.
    launcher: Option<Launcher>,
    l_name: Entity<InputState>,
    l_target: Entity<InputState>,
    l_args: Entity<InputState>,
    l_start: Entity<InputState>,
    app_filter: Entity<InputState>,

    // Snippets page.
    snip_filter: Entity<InputState>,
    /// Trigger of the snippet being edited; `Some("")` = a new one.
    snip_edit: Option<String>,
    snip_trigger: Entity<InputState>,
    snip_replace: Entity<TextareaState>,
    snip_label: Entity<InputState>,
    snip_group: Entity<InputState>,
    snip_apps: Entity<InputState>,
    snip_word: bool,
    snip_case: bool,

    // Macros page.
    mac_sel: Option<String>,
    mac_name: Entity<InputState>,
    mac_text: Entity<InputState>,
    /// Where the next step goes; `None` = at the end.
    mac_at: Option<usize>,
    wait_exe: Entity<InputState>,
    wait_title: Entity<InputState>,
    wait_secs: u32,

    // General page: name for a new profile.
    profile_name: Entity<InputState>,

    // Exclusion lists (one editor each).
    lists: Vec<Entity<editors::AppList>>,

    _subs: Vec<Subscription>,
}

impl SettingsView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let p = pt(cx);
        let place = cx.global_mut::<Keywright>().settings_page.take();
        let page = place
            .as_deref()
            .and_then(|id| find::split(id).0)
            .unwrap_or(Page::Home);
        let find = field(tr(p, "Search", "Buscar"), window, cx);
        let filter = field(tr(p, "Filter commands…", "Filtrar comandos…"), window, cx);
        let snip_filter = field(tr(p, "Filter snippets…", "Filtrar snippets…"), window, cx);
        let app_filter = field(
            tr(p, "Search installed apps…", "Buscar apps instalados…"),
            window,
            cx,
        );
        let mut subs = vec![
            cx.observe_global::<hints::Hint>(|_, cx| cx.notify()),
            cx.observe_global::<Keywright>(|this: &mut Self, cx| {
                if cx.global::<Keywright>().settings_page.is_some()
                    && let Some(place) = cx.global_mut::<Keywright>().settings_page.take()
                {
                    this.visit(&place, cx);
                }
                cx.notify();
            }),
            cx.on_release(|_, cx| {
                cx.defer(|cx| {
                    if app::is_capturing(cx) {
                        app::cancel_capture(cx);
                    }
                });
            }),
        ];
        subs.push(super::intercept(window, cx));
        subs.push(
            cx.subscribe_in(&find, window, |this, f, ev: &InputEvent, _, cx| {
                let typed = !f.read(cx).value().trim().is_empty();
                match ev {
                    // An empty field stays on the search: Esc leaves it.
                    InputEvent::Change => {
                        this.finding |= typed;
                        this.find_sel = 0;
                        this.scroll_top();
                    }
                    InputEvent::Focus if typed => this.finding = true,
                    _ => return,
                }
                cx.notify();
            }),
        );
        for input in [&filter, &snip_filter, &app_filter] {
            subs.push(
                cx.subscribe_in(input, window, |_, _, ev: &InputEvent, _, cx| {
                    if matches!(ev, InputEvent::Change) {
                        cx.notify();
                    }
                }),
            );
        }
        let snip_replace = cx.new(|cx| {
            TextareaState::new(window, cx)
                .auto_grow(4, 14)
                .placeholder(tr(
                    p,
                    "Text that replaces the trigger",
                    "Texto que substitui o gatilho",
                ))
        });
        let lists = editors::AppList::all(window, cx);
        hints::clear(cx);
        let mut view = SettingsView {
            page,
            scroll: ScrollHandle::new(),
            status: None,
            capturing: None,
            capture_gen: 0,
            confirm: None,
            outputs: None,
            overlaps: None,
            system: None,
            network: None,
            live: None,
            arranging: false,
            turns: 0,
            room: 0.,
            look_edit: None,
            look_hsl: None,
            look_hex: field("#2dd4bf", window, cx),
            style_edit: None,
            style_name: field(tr(p, "Name of the style", "Nome do estilo"), window, cx),
            find,
            finding: false,
            find_sel: 0,
            aim: None,
            shine: 0,
            filter,
            remap_from: field(tr(p, "Key, e.g. f1", "Tecla, ex.: f1"), window, cx),
            remap_to: field(
                tr(
                    p,
                    "Becomes, e.g. ctrl+shift+esc",
                    "Vira, ex.: ctrl+shift+esc",
                ),
                window,
                cx,
            ),
            remap_app: field(
                tr(
                    p,
                    "Only in app (optional), e.g. brave.exe",
                    "Só no app (opcional), ex.: brave.exe",
                ),
                window,
                cx,
            ),
            accent_key: field(tr(p, "Key, e.g. a", "Tecla, ex.: a"), window, cx),
            accent_chars: field(
                tr(p, "Characters, e.g. áàãâ", "Caracteres, ex.: áàãâ"),
                window,
                cx,
            ),
            desk_name: field(
                tr(
                    p,
                    "Name (optional), e.g. Work",
                    "Nome (opcional), ex.: Trabalho",
                ),
                window,
                cx,
            ),
            launcher: None,
            l_name: field(tr(p, "Name", "Nome"), window, cx),
            l_target: field(
                tr(
                    p,
                    "Program, file, folder or web address",
                    "Programa, arquivo, pasta ou endereço web",
                ),
                window,
                cx,
            ),
            l_args: field(
                tr(p, "Arguments (optional)", "Argumentos (opcional)"),
                window,
                cx,
            ),
            l_start: field(
                tr(
                    p,
                    "Start in folder (optional)",
                    "Iniciar na pasta (opcional)",
                ),
                window,
                cx,
            ),
            app_filter,
            snip_filter,
            snip_edit: None,
            snip_trigger: field(
                tr(p, "Trigger, e.g. :sig", "Gatilho, ex.: :ass"),
                window,
                cx,
            ),
            snip_replace,
            snip_label: field(
                tr(p, "Description (optional)", "Descrição (opcional)"),
                window,
                cx,
            ),
            snip_group: field(tr(p, "Folder (optional)", "Pasta (opcional)"), window, cx),
            snip_apps: field(
                tr(
                    p,
                    "Only in apps (optional), e.g. outlook.exe",
                    "Só nos apps (opcional), ex.: outlook.exe",
                ),
                window,
                cx,
            ),
            snip_word: true,
            snip_case: false,
            mac_sel: None,
            mac_name: field(tr(p, "Macro name", "Nome da macro"), window, cx),
            mac_text: field(tr(p, "Text to type", "Texto a digitar"), window, cx),
            mac_at: None,
            wait_exe: field(
                tr(p, "Program, e.g. excel.exe", "Programa, ex.: excel.exe"),
                window,
                cx,
            ),
            wait_title: field(
                tr(
                    p,
                    "Part of the title (optional)",
                    "Parte do título (opcional)",
                ),
                window,
                cx,
            ),
            wait_secs: 30,
            profile_name: field(
                tr(
                    p,
                    "Profile name, e.g. Work",
                    "Nome do perfil, ex.: Trabalho",
                ),
                window,
                cx,
            ),
            lists,
            _subs: subs,
        };
        if view.page == Page::Launchers {
            app::refresh_apps(cx);
        }
        let hex = view.look_hex.clone();
        view._subs
            .push(cx.subscribe_in(&hex, window, |this, _, ev, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.look_typed(cx);
                }
            }));
        let name = view.style_name.clone();
        view._subs
            .push(cx.subscribe_in(&name, window, |this, _, ev, _, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.keep_style(cx);
                }
            }));
        view.scroll_top();
        if let Some(place) = place {
            view.visit(&place, cx);
        }
        view
    }

    fn scroll_top(&mut self) {
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    pub(crate) fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        self.finding = false;
        self.aim = None;
        hints::aim(None);
        if self.page != page {
            self.page = page;
            self.status = None;
            self.confirm = None;
            self.outputs = None;
            self.overlaps = None;
            self.system = None;
            self.network = None;
            self.live = None;
            self.arranging = false;
            self.look_edit = None;
            self.style_edit = None;
            self.turns += 1;
            hints::clear(cx);
            self.scroll_top();
            if page == Page::Launchers {
                cx.defer(app::refresh_apps);
            }
        }
        cx.notify();
    }

    pub(crate) fn say(&mut self, text: impl Into<String>, tone: Tone, cx: &mut Context<Self>) {
        let text = text.into();
        let text = keywright_core::i18n::known(&text, pt(cx));
        self.status = Some((text, tone));
        cx.notify();
    }

    /// Records the next key combination for `action` (D-024). Esc cancels,
    /// Backspace or Delete removes the shortcut. Gives up after 10 s so a
    /// forgotten recording never swallows a key later.
    pub(crate) fn record(&mut self, action: String, cx: &mut Context<Self>) {
        self.capture_gen += 1;
        let generation = self.capture_gen;
        self.capturing = Some(action.clone());
        self.status = None;
        let view = cx.weak_entity();
        cx.defer(move |cx| {
            app::capture_shortcut(cx, move |keys, cx| {
                let _ = view.update(cx, |this, cx| {
                    if this.capture_gen == generation {
                        this.capturing = None;
                    }
                    cx.notify();
                });
                let Some(keys) = keys else { return };
                let p = pt(cx);
                let msg = match keys.as_str() {
                    "esc" => None,
                    "backspace" | "del" => {
                        app::set_shortcut(&action, None, cx);
                        Some((
                            tr(p, "Shortcut removed.", "Atalho removido.").to_string(),
                            Tone::Info,
                        ))
                    }
                    _ => Some(apply_shortcut(&action, &keys, cx)),
                };
                if let Some((m, tone)) = msg {
                    let _ = view.update(cx, |this, cx| this.say(m, tone, cx));
                }
            });
        });
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_secs(10))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.capturing.is_some() && this.capture_gen == generation {
                    this.capturing = None;
                    cx.defer(app::cancel_capture);
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(crate) fn stop_recording(&mut self, cx: &mut Context<Self>) {
        self.capturing = None;
        self.capture_gen += 1;
        cx.defer(app::cancel_capture);
        cx.notify();
    }

    /// The menu: a card of its own, floating beside the page.
    fn sidebar(&self, compact: bool, p: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.theme().clone();
        let paused = cx.global::<Keywright>().paused;
        let now = self.page.section();
        // Scrolls when the window is too short for every entry.
        let mut col = v_flex()
            .id("settings-nav")
            .overflow_y_scroll()
            .flex_1()
            .min_h_0()
            .p_2()
            .gap_0p5()
            .when(compact, |d| d.child(self.find_icon(p, cx)));
        for (i, section) in Section::ALL.into_iter().enumerate() {
            let active = section == now && !self.finding;
            let title = section.title(p);
            let entry = h_flex()
                .id(("nav", i))
                .role(Role::Tab)
                .aria_label(title)
                .aria_selected(active)
                .w_full()
                .flex_shrink_0()
                .gap_2p5()
                .px_1p5()
                .py_1()
                .text_sm()
                .cursor_pointer()
                .map(|d| {
                    if active {
                        widgets::chosen(d, cx).font_weight(FontWeight::SEMIBOLD)
                    } else {
                        widgets::not_chosen(d, cx).hover(|d| d.bg(t.list_hover))
                    }
                })
                .child(widgets::chip(section.icon(), section.hue(), 25.).on(active))
                .when(compact, |d| {
                    d.justify_center().tooltip(move |window, cx| {
                        gpui_kit::component::tooltip::Tooltip::new(title).build(window, cx)
                    })
                })
                .when(!compact, |d| {
                    d.child(div().flex_1().min_w_0().truncate().child(title))
                })
                .on_click(cx.listener(move |this, _, _, cx| {
                    if this.page.section() != section {
                        this.go(section.pages()[0], cx);
                    } else if this.finding {
                        this.go(this.page, cx);
                    }
                }));
            col = col.child(entry);
        }
        let (dot, state) = if paused {
            (t.warning, tr(p, "Paused", "Pausado"))
        } else {
            (t.success, tr(p, "Running", "Rodando"))
        };
        let dark = t.is_dark();
        let mode = tr(p, "Light or dark", "Claro ou escuro");
        widgets::card(cx)
            .h_full()
            .w(px(side_width(compact)))
            .flex_shrink_0()
            .when(!compact, |d| {
                d.child(div().px_2().pt_2().child(self.find_field(cx)))
            })
            .child(col)
            .child(
                h_flex()
                    .flex_shrink_0()
                    .px_3()
                    .pb_2()
                    .gap_1p5()
                    .items_center()
                    .when(compact, |d| d.px_1().justify_center())
                    .text_xs()
                    .text_color(t.muted_foreground)
                    .when(!compact, |d| {
                        d.child(div().size(px(7.)).flex_shrink_0().rounded_full().bg(dot))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .truncate()
                                    .child(format!("{state} · {}", keywright_core::VERSION)),
                            )
                    })
                    .child(
                        Button::new("nav-mode")
                            .ghost()
                            .small()
                            .icon(if dark { Lucide::Sun } else { Lucide::Moon })
                            .accessibility_label(mode)
                            .tooltip(mode)
                            .on_click(|_, _, cx| {
                                cx.defer(|cx| {
                                    let _ = app::run_action("look.toggle_mode", cx);
                                })
                            }),
                    ),
            )
    }

    /// The name of the section, with the tabs of its pages beside it.
    fn header(&mut self, compact: bool, p: bool, cx: &mut Context<Self>) -> Div {
        if self.finding {
            return v_flex()
                .gap_3()
                .child(widgets::title(tr(p, "Search", "Busca"), cx))
                .when(compact, |d| d.child(self.find_field(cx)));
        }
        let section = self.page.section();
        let pages = section.pages();
        let mut top = h_flex()
            .flex_wrap()
            .gap_x_4()
            .gap_y_2()
            .items_center()
            .child(widgets::title(section.title(p), cx).flex_1());
        if self.page == Page::Home {
            top = top.child(self.arrange_button(compact, cx));
        }
        if pages.len() > 1 {
            let items: Vec<(Page, Option<Lucide>, &'static str)> =
                pages.iter().map(|x| (*x, None, x.title(p))).collect();
            let me = cx.weak_entity();
            top = top.child(widgets::tabs(
                "page-tab",
                &items,
                self.page,
                cx,
                move |page, _, cx| {
                    let _ = me.update(cx, |this, cx| this.go(page, cx));
                },
            ));
        }
        let mut head = v_flex().gap_3().child(top);
        if let Some((msg, tone)) = &self.status {
            let tone = match tone {
                Tone::Info => Tone::Info,
                Tone::Warning => Tone::Warning,
                Tone::Danger => Tone::Danger,
                Tone::Success => Tone::Success,
            };
            head = head.child(
                h_flex()
                    .gap_1()
                    .items_start()
                    .child(div().flex_1().min_w_0().child(widgets::note(msg, tone, cx)))
                    .child(
                        Button::new("status-close")
                            .ghost()
                            .small()
                            .icon(Lucide::Close)
                            .accessibility_label(tr(p, "Dismiss", "Dispensar"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.status = None;
                                cx.notify();
                            })),
                    ),
            );
        }
        head
    }

    /// The commands of the network section, to give them keys.
    pub(crate) fn network_keys(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let p = pt(cx);
        self.go(Page::Shortcuts, cx);
        self.filter.update(cx, |f, cx| {
            f.set_value(Section::Network.title(p), window, cx)
        });
    }

    /// The panel beside the rows: what the one under the pointer does.
    fn panel(&self, about: &'static str, p: bool, cx: &mut Context<Self>) -> Div {
        let name = self.page.title(p);
        let label = tr(p, "Hide the drawing", "Esconder o desenho");
        let hide = Button::new("panel-hide")
            .ghost()
            .xsmall()
            .icon(Lucide::Close)
            .accessibility_label(label)
            .tooltip(label)
            .on_click(cx.listener(|this, _, _, cx| {
                let p = pt(cx);
                cx.defer(|cx| app::update_settings(cx, |s| s.look.side_panel = false));
                this.say(
                    tr(
                        p,
                        "Drawing hidden; what each option does is behind its ⓘ. It comes back in Settings → Appearance → Details.",
                        "Desenho escondido; o que cada opção faz fica no ⓘ dela. Ele volta em Ajustes → Aparência → Detalhes.",
                    ),
                    Tone::Info,
                    cx,
                );
            }));
        match hints::get(cx) {
            Some(h) => pictures::panel(&h.title, &h.text, &h.title, self.page, hide, cx),
            None => pictures::panel(name, about, "", self.page, hide, cx),
        }
    }
}

/// Binds keys to an action and says what happened (including the command
/// that lost those keys and shortcuts Windows already uses).
fn apply_shortcut(action: &str, keys: &str, cx: &mut App) -> (String, Tone) {
    let p = pt(cx);
    let st = cx.global::<Keywright>();
    let taken = st
        .settings
        .shortcuts
        .iter()
        .find(|s| s.keys == keys && s.action != action)
        .map(|s| st.action_label(&s.action));
    let label = keywright_core::keyboard::Chord::parse(keys)
        .map_or_else(|_| keys.to_string(), |c| c.label());
    let reserved = keywright_core::keyboard::reserved(keys);
    app::set_shortcut(action, Some(keys.to_string()), cx);
    let problems = cx.global::<Keywright>().keyboard_problems.clone();
    if let Some(problem) = problems.iter().find(|x| x.contains(&label)) {
        return (problem.clone(), Tone::Warning);
    }
    if let Some(why) = reserved {
        let msg = if p {
            format!("{label} salvo, mas o Windows usa essa combinação ({why}). Pode não funcionar.")
        } else {
            format!("{label} saved, but Windows uses that combination ({why}). It may not work.")
        };
        return (msg, Tone::Warning);
    }
    match taken {
        Some(other) => (
            if p {
                format!("{label} agora é deste comando (saiu de \"{other}\").")
            } else {
                format!("{label} now belongs to this command (moved from \"{other}\").")
            },
            Tone::Info,
        ),
        None => (
            if p {
                format!("{label} salvo.")
            } else {
                format!("{label} saved.")
            },
            Tone::Success,
        ),
    }
}

fn side_width(compact: bool) -> f32 {
    if compact { 52. } else { 186. }
}

/// Space around the menu and the page.
const EDGE: f32 = 14.;
const PANEL: f32 = 292.;

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pt(cx);
        // Looked at before it is taken: `global_mut` tells everyone who
        // follows the app that something changed, this view included, and
        // from here that would draw the window again and again.
        let k = cx.global::<Keywright>();
        let (filter, find) = (k.settings_filter.is_some(), k.settings_find.is_some());
        if self.page == Page::Shortcuts
            && filter
            && let Some(f) = cx.global_mut::<Keywright>().settings_filter.take()
        {
            self.filter.update(cx, |i, cx| i.set_value(f, window, cx));
        }
        if find && let Some(words) = cx.global_mut::<Keywright>().settings_find.take() {
            self.find.update(cx, |i, cx| i.set_value(words, window, cx));
            self.start_find(window, cx);
        }
        let menu = theme::look(cx).cfg.menu.clone();
        let width = f32::from(window.viewport_size().width);
        let compact = width < 780. || menu == "icons";
        let side = if width < 620. { EDGE } else { 22. };
        let room = width - side_width(compact) - EDGE - side * 2.;
        let about = self
            .page
            .panel(p)
            .filter(|_| room >= 690. && !st(cx).general.explain)
            .filter(|_| theme::look(cx).cfg.side_panel && !self.finding);
        let room = room - if about.is_some() { PANEL + EDGE } else { 0. };
        let narrow = room < if about.is_some() { 380. } else { 560. };
        self.room = room;
        // Rows leave their explanation to the panel when there is one.
        hints::set_panel(about.is_some());
        let results = self.finding.then(|| self.results(narrow, cx));
        let body = match self.page {
            _ if results.is_some() => div(),
            Page::Home => self.home(narrow, window, cx),
            Page::Shortcuts => self.shortcuts(narrow, window, cx),
            Page::Keyboard => self.keyboard(narrow, window, cx),
            Page::Launchers => self.launchers(narrow, window, cx),
            Page::Windows => self.windows(narrow, window, cx),
            Page::Clipboard => self.clipboard(narrow, window, cx),
            Page::Snippets => self.snippets(narrow, window, cx),
            Page::Macros => self.macros(narrow, window, cx),
            Page::Audio => self.audio(narrow, window, cx),
            Page::Search => self.search(narrow, window, cx),
            Page::Network => div(),
            Page::System => self.system(narrow, window, cx),
            Page::General => self.general(narrow, window, cx),
            Page::Look => self.look(narrow, window, cx),
            Page::About => self.about(narrow, window, cx),
        };
        // Every page lists its own commands too, with keys and a Run button.
        let keys = match self.page {
            _ if results.is_some() => None,
            Page::Network => None,
            page => self.section_shortcuts(page, narrow, cx),
        };
        hints::set_panel(false);
        if self.aim.is_some() {
            cx.on_next_frame(window, |this, _, cx| this.reach(cx));
        }
        let turn = self.turns;
        let content = if self.page == Page::Network && results.is_none() {
            // The tools fill the window and scroll on their own.
            let tools = self
                .network
                .get_or_insert_with(|| {
                    let me = cx.weak_entity();
                    cx.new(|cx| super::network::NetworkView::new(Some(me), window, cx))
                })
                .clone();
            div().flex_1().min_h_0().child(tools).into_any_element()
        } else {
            let header = self.header(compact, p, cx);
            let body = results.unwrap_or(body);
            let list = div()
                .relative()
                .flex_1()
                .min_w_0()
                .h_full()
                .child(
                    div()
                        .id("settings-page")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .child(
                            v_flex()
                                .w_full()
                                .max_w(px(980.))
                                .px(px(side))
                                .pt_1()
                                .pb_8()
                                .gap_5()
                                .child(body)
                                .children(keys),
                        ),
                )
                .child(widgets::bar("settings-bar", &self.scroll));
            let panel = about.map(|about| {
                div()
                    .flex_none()
                    .w(px(PANEL))
                    .h_full()
                    .pb(px(EDGE))
                    .mr(px(side))
                    .child(self.panel(about, p, cx))
            });
            v_flex()
                .size_full()
                .gap_3()
                .child(div().px(px(side)).child(header))
                .child(backdrop::enter(
                    ("page", turn),
                    h_flex()
                        .flex_1()
                        .min_h_0()
                        .items_start()
                        .child(list)
                        .children(panel),
                    0,
                    cx,
                ))
                .into_any_element()
        };
        let menu_card = div()
            .flex_none()
            .h_full()
            .pb(px(EDGE))
            .map(|d| {
                if menu == "right" {
                    d.pr(px(EDGE))
                } else {
                    d.pl(px(EDGE))
                }
            })
            .child(self.sidebar(compact, p, cx));
        let page = div().flex_1().min_w_0().h_full().child(content);
        v_flex()
            .size_full()
            .text_color(cx.theme().foreground)
            .child(super::title_bar("Keywright", cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .pt_1()
                    .items_start()
                    .map(|d| {
                        if menu == "right" {
                            d.child(page).child(menu_card)
                        } else {
                            d.child(menu_card).child(page)
                        }
                    }),
            )
    }
}

/// Opens the Shortcuts page on one command, to change its keys.
pub fn open_shortcut(action: &str, cx: &mut App) {
    let k = cx.global_mut::<Keywright>();
    k.settings_filter = Some(k.action_label(action));
    k.settings_page = Some(Page::Shortcuts.id().into());
    open(cx);
}

/// Opens the settings on the search, with words already in it.
pub fn open_find(words: &str, cx: &mut App) {
    cx.global_mut::<Keywright>().settings_find = Some(words.into());
    open(cx);
}

/// Opens the settings window (or brings it forward).
pub fn open(cx: &mut App) {
    let p = pt(cx);
    let (mut w, mut h) = (1080_f32, 700_f32);
    if let Some(d) = cx.primary_display() {
        let b = d.bounds();
        w = w.min(f32::from(b.size.width) * 0.92);
        h = h.min(f32::from(b.size.height) * 0.88);
    }
    let sz = size(px(w), px(h));
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, sz, cx))),
        titlebar: Some(TitlebarOptions {
            title: Some(tr(p, "Keywright settings", "Configurações do Keywright").into()),
            ..TitleBar::title_bar_options()
        }),
        window_min_size: Some(size(px(440.), px(380.))),
        window_background: theme::behind(cx),
        focus: true,
        show: true,
        ..TitleBar::window_options()
    };
    super::show(Popup::Settings, options, cx, |window, cx| {
        cx.new(|cx| SettingsView::new(window, cx))
    });
}
