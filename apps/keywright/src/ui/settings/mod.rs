//! The settings window (D-027): a custom title bar with the logo, a sidebar
//! that collapses to icons when the window is narrow, and pages of cards
//! whose rows stack instead of cutting their text. Every change is saved to
//! settings.toml at once; the file stays hand-editable and hot-reloads.

mod editors;
mod extras;
mod pages;
mod system;
mod util;

use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState, TextareaState};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, TitleBar, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::settings::{Launcher, Settings};

use super::Popup;
use super::assets::Lucide;
use super::widgets::{self, Tone};
use crate::win::app::{self, Keywright};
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
    System,
    General,
    About,
}

impl Page {
    pub const ALL: [Page; 13] = [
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
        Page::System,
        Page::General,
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
            Page::System => "system",
            Page::General => "general",
            Page::About => "about",
        }
    }

    pub fn from_id(id: &str) -> Option<Page> {
        Page::ALL.into_iter().find(|p| p.id() == id)
    }

    fn icon(self) -> Lucide {
        match self {
            Page::Home => Lucide::House,
            Page::Shortcuts => Lucide::Command,
            Page::Keyboard => Lucide::Keyboard,
            Page::Launchers => Lucide::Rocket,
            Page::Windows => Lucide::AppWindow,
            Page::Clipboard => Lucide::Clipboard,
            Page::Snippets => Lucide::WandSparkles,
            Page::Macros => Lucide::Repeat,
            Page::Audio => Lucide::Volume2,
            Page::Search => Lucide::FolderSearch,
            Page::System => Lucide::Server,
            Page::General => Lucide::Settings,
            Page::About => Lucide::Info,
        }
    }

    pub fn title(self, pt: bool) -> &'static str {
        let (en, p) = match self {
            Page::Home => ("Home", "Início"),
            Page::Shortcuts => ("Shortcuts", "Atalhos"),
            Page::Keyboard => ("Keys & mouse", "Teclas e mouse"),
            Page::Launchers => ("App shortcuts", "Atalhos de apps"),
            Page::Windows => ("Windows", "Janelas"),
            Page::Clipboard => ("Clipboard", "Área de transferência"),
            Page::Snippets => ("Snippets", "Snippets"),
            Page::Macros => ("Macros", "Macros"),
            Page::Audio => ("Audio", "Áudio"),
            Page::Search => ("Search & shelf", "Busca e prateleira"),
            Page::System => ("System & network", "Sistema e rede"),
            Page::General => ("General", "Geral"),
            Page::About => ("About & privacy", "Sobre e privacidade"),
        };
        if pt { p } else { en }
    }

    fn blurb(self, pt: bool) -> &'static str {
        let (en, p) = match self {
            Page::Home => (
                "What is on, what to try first, and anything that needs your attention.",
                "O que está ligado, o que testar primeiro e o que precisa da sua atenção.",
            ),
            Page::Shortcuts => (
                "Every Keywright command and its keys. Click the keys of a command, then press the new combination.",
                "Todos os comandos do Keywright e suas teclas. Clique nas teclas de um comando e pressione a nova combinação.",
            ),
            Page::Keyboard => (
                "The Hyper key, accents, the mouse ring and key remaps.",
                "A tecla Hyper, os acentos, o menu no mouse e o remapeamento de teclas.",
            ),
            Page::Launchers => (
                "Open, switch to or hide any program with a shortcut.",
                "Abra, alterne ou esconda qualquer programa com um atalho.",
            ),
            Page::Windows => (
                "Move and resize any window with a modifier and the mouse, with magnetic edges and zones, and save whole desks.",
                "Mova e redimensione qualquer janela com um modificador e o mouse, com bordas magnéticas e zonas, e salve mesas inteiras.",
            ),
            Page::Clipboard => (
                "History of what you copy: text, images and files, encrypted on this PC.",
                "Histórico do que você copia: textos, imagens e arquivos, criptografado neste PC.",
            ),
            Page::Snippets => (
                "Type a short trigger anywhere and it turns into longer text.",
                "Digite um gatilho curto em qualquer lugar e ele vira um texto maior.",
            ),
            Page::Macros => (
                "Record keyboard and mouse steps once, then replay them with a shortcut.",
                "Grave passos de teclado e mouse uma vez e repita com um atalho.",
            ),
            Page::Audio => (
                "Volume per app, output devices and microphone.",
                "Volume por app, saídas de som e microfone.",
            ),
            Page::Search => (
                "Find files instantly through Everything, and keep files at hand on the shelf.",
                "Ache arquivos na hora pelo Everything e deixe arquivos à mão na prateleira.",
            ),
            Page::System => (
                "This PC, its network, ports and DNS, a connection test, and quick system commands.",
                "Este PC, sua rede, portas e DNS, um teste de conexão e comandos rápidos do sistema.",
            ),
            Page::General => (
                "Language, look, startup and backups.",
                "Idioma, aparência, inicialização e backups.",
            ),
            Page::About => (
                "Version, privacy, where your data lives and diagnostics.",
                "Versão, privacidade, onde ficam seus dados e diagnóstico.",
            ),
        };
        if pt { p } else { en }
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
    /// Network generation the snapshot was read at.
    system_gen: u64,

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

    // System page: a DNS of the user's own.
    dns_name: Entity<InputState>,
    dns_servers: Entity<InputState>,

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
        let page = cx
            .global_mut::<Keywright>()
            .settings_page
            .take()
            .and_then(|id| Page::from_id(&id))
            .unwrap_or(Page::Home);
        let filter = field(tr(p, "Filter commands…", "Filtrar comandos…"), window, cx);
        let snip_filter = field(tr(p, "Filter snippets…", "Filtrar snippets…"), window, cx);
        let app_filter = field(
            tr(p, "Search installed apps…", "Buscar apps instalados…"),
            window,
            cx,
        );
        let mut subs = vec![
            cx.observe_global::<Keywright>(|this: &mut Self, cx| {
                if cx.global::<Keywright>().settings_page.is_some()
                    && let Some(id) = cx.global_mut::<Keywright>().settings_page.take()
                    && let Some(p) = Page::from_id(&id)
                {
                    this.go(p, cx);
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
            system_gen: 0,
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
            dns_name: field(
                tr(p, "Name, e.g. Office", "Nome, ex.: Escritório"),
                window,
                cx,
            ),
            dns_servers: field(
                tr(
                    p,
                    "Servers, e.g. 10.0.0.2, 10.0.0.3",
                    "Servidores, ex.: 10.0.0.2, 10.0.0.3",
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
        view.scroll_top();
        view
    }

    fn scroll_top(&mut self) {
        self.scroll.set_offset(point(px(0.), px(0.)));
    }

    pub(crate) fn go(&mut self, page: Page, cx: &mut Context<Self>) {
        if self.page != page {
            self.page = page;
            self.status = None;
            self.confirm = None;
            self.outputs = None;
            self.overlaps = None;
            self.system = None;
            self.scroll_top();
            if page == Page::Launchers {
                cx.defer(app::refresh_apps);
            }
        }
        cx.notify();
    }

    pub(crate) fn say(&mut self, text: impl Into<String>, tone: Tone, cx: &mut Context<Self>) {
        self.status = Some((text.into(), tone));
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

    fn title_bar(&self, p: bool, cx: &App) -> impl IntoElement {
        let t = cx.theme();
        TitleBar::new().child(
            h_flex()
                .gap_2()
                .items_center()
                .child(widgets::logo(18.))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child("Keywright"),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(t.muted_foreground)
                        .child(format!("· {}", self.page.title(p))),
                ),
        )
    }

    fn sidebar(&self, compact: bool, p: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let t = cx.theme().clone();
        let paused = cx.global::<Keywright>().paused;
        // Scrolls when the window is too short for every page (1366x768
        // with a short window).
        let mut col = v_flex()
            .id("settings-nav")
            .overflow_y_scroll()
            .h_full()
            .flex_shrink_0()
            .w(px(if compact { 58. } else { 212. }))
            .px_2()
            .py_2()
            .gap_0p5()
            .border_r_1()
            .border_color(t.border.opacity(0.7))
            .bg(t.sidebar.opacity(0.55));
        for (i, page) in Page::ALL.into_iter().enumerate() {
            let active = page == self.page;
            let go = cx.listener(move |this, _, _, cx| this.go(page, cx));
            if compact {
                col = col.child(
                    Button::new(("nav", i))
                        .ghost()
                        .icon(page.icon())
                        .accessibility_label(page.title(p))
                        .tooltip(page.title(p))
                        .when(active, |b| b.primary())
                        .on_click(go),
                );
            } else {
                col = col.child(
                    h_flex()
                        .id(("nav", i))
                        .role(Role::Tab)
                        .aria_label(page.title(p))
                        .aria_selected(active)
                        .w_full()
                        .gap_2p5()
                        .px_2p5()
                        .py_1p5()
                        .rounded(px(6.))
                        .text_sm()
                        .cursor_pointer()
                        .when(active, |d| {
                            d.bg(t.list_active)
                                .font_weight(FontWeight::MEDIUM)
                                .border_l_2()
                                .border_color(t.primary)
                        })
                        .when(!active, |d| d.hover(|d| d.bg(t.secondary_hover)))
                        .child(Icon::new(page.icon()).text_color(if active {
                            t.primary
                        } else {
                            t.muted_foreground
                        }))
                        .child(div().flex_1().min_w_0().truncate().child(page.title(p)))
                        .on_click(go),
                );
            }
            if matches!(page, Page::Home | Page::Launchers | Page::Search) {
                col = col.child(div().h(px(1.)).mx_2().my_1().bg(t.border.opacity(0.6)));
            }
        }
        let state = if paused {
            tr(p, "Paused", "Pausado")
        } else {
            tr(p, "Running", "Ativo")
        };
        col.child(div().flex_1()).when(!compact, |c| {
            c.child(
                h_flex()
                    .px_2()
                    .gap_1p5()
                    .items_center()
                    .text_xs()
                    .text_color(t.muted_foreground)
                    .child(div().size(px(7.)).rounded_full().bg(if paused {
                        t.warning
                    } else {
                        t.success
                    }))
                    .child(format!("{state} · v{}", keywright_core::VERSION)),
            )
        })
    }

    fn header(&mut self, p: bool, cx: &mut Context<Self>) -> Div {
        let t = cx.theme().clone();
        let mut head = v_flex()
            .gap_1()
            .child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(Icon::new(self.page.icon()).text_color(t.primary))
                    .child(
                        div()
                            .text_xl()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(self.page.title(p)),
                    ),
            )
            .child(widgets::muted(self.page.blurb(p), cx));
        if let Some((msg, tone)) = &self.status {
            let tone = match tone {
                Tone::Info => Tone::Info,
                Tone::Warning => Tone::Warning,
                Tone::Danger => Tone::Danger,
                Tone::Success => Tone::Success,
            };
            head = head.child(
                h_flex()
                    .mt_2()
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

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pt(cx);
        let width = window.viewport_size().width;
        let compact = width < px(760.);
        let side = if compact { 58. } else { 212. };
        let narrow = width - px(side) < px(620.);
        let t = cx.theme().clone();
        let header = self.header(p, cx);
        let body = match self.page {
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
            Page::System => self.system(narrow, window, cx),
            Page::General => self.general(narrow, window, cx),
            Page::About => self.about(narrow, window, cx),
        };
        // Every page lists its own commands too, with keys and a Run button.
        let body = match self.section_shortcuts(self.page, narrow, cx) {
            Some(keys) => body.child(keys),
            None => body,
        };
        v_flex()
            .size_full()
            .bg(t.background.opacity(0.9))
            .text_color(t.foreground)
            .child(self.title_bar(p, cx))
            .child(
                h_flex()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .items_start()
                    .child(self.sidebar(compact, p, cx))
                    .child(
                        div()
                            .id("settings-page")
                            .flex_1()
                            .min_w_0()
                            .h_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .child(
                                v_flex()
                                    .w_full()
                                    .max_w(px(920.))
                                    .px(px(if narrow { 14. } else { 28. }))
                                    .pt_5()
                                    .pb_10()
                                    .gap_5()
                                    .child(header)
                                    .child(body),
                            ),
                    ),
            )
    }
}

/// Opens the settings window (or brings it forward).
pub fn open(cx: &mut App) {
    let p = pt(cx);
    let (mut w, mut h) = (1000_f32, 690_f32);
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
        window_background: WindowBackgroundAppearance::MicaBackdrop,
        focus: true,
        show: true,
        ..TitleBar::window_options()
    };
    super::show(Popup::Settings, options, cx, |window, cx| {
        cx.new(|cx| SettingsView::new(window, cx))
    });
}
