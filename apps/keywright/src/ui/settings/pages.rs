//! Pages made of plain settings rows: Home, Windows, Clipboard, Audio,
//! Search & shelf, General and About.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::settings::ALWAYS_IGNORED;
use keywright_core::zones::LAYOUTS;

use super::{Page, SettingsView, pt, st, tr};
use crate::ui::assets::Lucide;
use crate::ui::theme::Hue;
use crate::ui::widgets::{self, Tone, card, fact, group, row};
use crate::win::app::{self, Keywright};
use crate::win::{audio, autostart, crash, everything, setup, shell};

/// A switch bound to a settings field.
macro_rules! sw {
    ($cx:ident, $id:literal, $($f:ident).+) => {
        widgets::switch($id, st($cx).$($f).+, |v, cx| {
            app::update_settings(cx, |s| s.$($f).+ = v)
        })
    };
}

/// A stepper bound to an integer settings field.
macro_rules! num {
    ($window:ident, $cx:ident, $id:literal, $($f:ident).+ as $t:ty, $range:expr, $suffix:expr) => {
        widgets::stepper(
            $id,
            i64::from(st($cx).$($f).+),
            $range,
            $suffix,
            |v, cx| app::update_settings(cx, |s| s.$($f).+ = v as $t),
            $window,
            $cx,
        )
    };
}

/// A choice menu bound to a string settings field.
macro_rules! pick {
    ($cx:ident, $id:literal, $($f:ident).+, $opts:expr) => {
        widgets::choice($id, $opts, &st($cx).$($f).+.clone(), |v, cx| {
            app::update_settings(cx, |s| s.$($f).+ = v)
        })
    };
}

/// A part of the app on the Home page.
struct Module {
    title: &'static str,
    icon: Lucide,
    hue: Hue,
    keys: Option<String>,
    page: Page,
    on: bool,
    set: fn(&mut keywright_core::settings::Settings, bool),
}

/// A block of the Home page: icon, name and keys.
fn tile(
    id: (&'static str, usize),
    icon: Lucide,
    hue: Hue,
    title: &str,
    keys: Option<String>,
    cx: &App,
) -> Stateful<Div> {
    let t = cx.theme();
    h_flex()
        .id(id)
        .role(Role::Button)
        .aria_label(title.to_string())
        .flex_1()
        .min_w_0()
        .gap_3()
        .p_3()
        .rounded(px(12.))
        .border_1()
        .border_color(t.border)
        .bg(t.background)
        .cursor_pointer()
        .hover(|d| d.border_color(hue.color().opacity(0.6)))
        .child(widgets::chip(icon, hue, 34.))
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .gap_0p5()
                .child(
                    div()
                        .text_sm()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(title.to_string()),
                )
                .children(keys.map(|k| {
                    div()
                        .text_xs()
                        .truncate()
                        .text_color(t.muted_foreground)
                        .child(k)
                })),
        )
}

/// Blocks in rows of the same width.
fn tiles(list: Vec<AnyElement>, per_row: usize) -> Div {
    let mut rows = v_flex().gap_2();
    let mut list = list.into_iter().peekable();
    while list.peek().is_some() {
        let mut row = h_flex().gap_2().items_stretch();
        for _ in 0..per_row {
            row = row.child(match list.next() {
                Some(e) => div().flex().flex_1().min_w_0().child(e),
                None => div().flex_1(),
            });
        }
        rows = rows.child(row);
    }
    rows
}

/// Readable name of a Hyper key setting.
pub(crate) fn hyper_name(key: &str, p: bool) -> String {
    match key {
        "caps" => "Caps Lock".into(),
        "tab" => "Tab".into(),
        "rctrl" => tr(p, "Right Ctrl", "Ctrl direito").into(),
        "ralt" => tr(p, "Right Alt (AltGr)", "Alt direito (AltGr)").into(),
        "menu" => tr(p, "Menu key", "Tecla Menu").into(),
        "rshift" => tr(p, "Right Shift", "Shift direito").into(),
        "scrolllock" => "Scroll Lock".into(),
        "none" => tr(p, "no Hyper key", "sem tecla Hyper").into(),
        f => f.to_uppercase(),
    }
}

/// "3 min ago" style age.
pub(crate) fn ago(secs: u64, p: bool) -> String {
    let d = app::now_secs().saturating_sub(secs);
    let (n, en, pt_) = if d < 60 {
        (d, "s", "s")
    } else if d < 3600 {
        (d / 60, " min", " min")
    } else if d < 86_400 {
        (d / 3600, " h", " h")
    } else {
        (d / 86_400, " d", " d")
    };
    if p {
        format!("há {n}{pt_}")
    } else {
        format!("{n}{en} ago")
    }
}

fn open_button(id: &'static str, label: &'static str, action: &'static str) -> Button {
    Button::new(id)
        .outline()
        .small()
        .label(label)
        .on_click(move |_, _, cx| {
            let _ = app::run_action(action, cx);
        })
}

/// Installs the loose exe as a program and restarts from there.
fn install_button(id: &'static str, p: bool) -> Button {
    Button::new(id)
        .primary()
        .small()
        .label(tr(p, "Install", "Instalar"))
        .on_click(|_, _, cx| {
            cx.defer(|cx| app::run_reported("app.install", keywright_core::usage::Via::Menu, cx))
        })
}

impl SettingsView {
    /// Update check: switch, status and the button that fits it.
    fn updates(&self, state: app::UpdateState, narrow: bool, cx: &mut Context<Self>) -> Div {
        use app::UpdateState as U;
        let p = pt(cx);
        let (title, desc): (String, String) = match &state {
            U::Idle => (
                tr(p, "Not checked yet", "Ainda não verificado").into(),
                String::new(),
            ),
            U::Checking => (tr(p, "Checking…", "Verificando…").into(), String::new()),
            U::UpToDate => (
                tr(
                    p,
                    "You have the latest version",
                    "Você tem a versão mais recente",
                )
                .into(),
                String::new(),
            ),
            U::Available(r) => (
                format!(
                    "{} {}",
                    tr(p, "New version:", "Nova versão:"),
                    r.tag.trim_start_matches('v')
                ),
                r.notes.lines().take(6).collect::<Vec<_>>().join("\n"),
            ),
            U::Installing => (
                tr(p, "Downloading and checking…", "Baixando e conferindo…").into(),
                String::new(),
            ),
            U::Failed(e) => (
                tr(p, "Could not check", "Não foi possível verificar").into(),
                e.clone(),
            ),
        };
        let control: AnyElement = match &state {
            U::Available(r) => {
                let page = r.page.clone();
                h_flex()
                    .gap_1()
                    .child(
                        Button::new("ab-notes")
                            .ghost()
                            .small()
                            .label(tr(p, "Release notes", "Novidades"))
                            .on_click(move |_, _, _| shell::open_str(&page)),
                    )
                    .child(
                        Button::new("ab-install")
                            .primary()
                            .small()
                            .label(tr(p, "Update and restart", "Atualizar e reiniciar"))
                            .on_click(|_, _, cx| {
                                cx.defer(|cx| {
                                    let _ = app::run_action("app.install_update", cx);
                                })
                            }),
                    )
                    .into_any_element()
            }
            _ => Button::new("ab-check")
                .outline()
                .small()
                .label(tr(p, "Check now", "Verificar agora"))
                .disabled(matches!(state, U::Checking | U::Installing))
                .on_click(|_, _, cx| {
                    cx.defer(|cx| {
                        let _ = app::run_action("app.check_updates", cx);
                    })
                })
                .into_any_element(),
        };
        v_flex()
            .gap_2()
            .child(group(tr(p, "Updates", "Atualizações"), None, cx))
            .child(
                card(cx)
                    .child(fact(&title, &desc, control, narrow, cx))
                    .child(row(
                        tr(p, "Check once a day", "Verificar uma vez por dia"),
                        tr(
                            p,
                            "Asks GitHub for the list of releases; nothing about you or this PC is sent. Updates are only installed when you press the button, after checking the download's checksum.",
                            "Pede ao GitHub a lista de versões; nada sobre você ou este PC é enviado. A atualização só é instalada quando você clica no botão, depois de conferir o checksum do download.",
                        ),
                        sw!(cx, "ab-upd", general.check_updates),
                        narrow,
                        cx,
                    )),
            )
    }

    pub(super) fn home(&mut self, narrow: bool, _: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let t = cx.theme().clone();
        let k = cx.global::<Keywright>();
        let mut out = v_flex().gap_5();

        // Things that need attention first.
        let mut alerts: Vec<Div> = Vec::new();
        if !k.input_running() {
            alerts.push(widgets::note(
                tr(
                    p,
                    "The keyboard and mouse engine is not running, so shortcuts, snippets and window moves are off. Check the log (About page).",
                    "O motor de teclado e mouse não está rodando: atalhos, snippets e janelas estão desligados. Veja o log (página Sobre).",
                ),
                Tone::Danger,
                cx,
            ));
        }
        if k.crashed_before {
            let report = crash::report_path(&k.dirs.data);
            alerts.push(
                v_flex()
                    .gap_1()
                    .child(widgets::note(
                        tr(
                            p,
                            "Keywright closed unexpectedly last time. A report was saved on this PC (nothing is sent anywhere).",
                            "O Keywright fechou de forma inesperada da última vez. Um relatório foi salvo neste PC (nada é enviado).",
                        ),
                        Tone::Warning,
                        cx,
                    ))
                    .when(report.exists(), |d| {
                        d.child(
                            h_flex().child(
                                Button::new("crash-open")
                                    .ghost()
                                    .small()
                                    .icon(Lucide::FileText)
                                    .label(tr(p, "Open the report", "Abrir o relatório"))
                                    .on_click(move |_, _, _| shell::open(&report)),
                            ),
                        )
                    }),
            );
        }
        if let Some(e) = &k.config_error {
            let msg = if p {
                format!(
                    "Erro no arquivo de configurações; as configurações anteriores continuam valendo.\n{e}"
                )
            } else {
                format!("The settings file has an error; the previous settings stay active.\n{e}")
            };
            alerts.push(widgets::note(&msg, Tone::Danger, cx));
        }
        if !k.keyboard_problems.is_empty() {
            let head = tr(
                p,
                "Some shortcuts could not be set up:",
                "Alguns atalhos não puderam ser ativados:",
            );
            let msg = format!("{head}\n• {}", k.keyboard_problems.join("\n• "));
            alerts.push(widgets::note(&msg, Tone::Warning, cx));
        }
        if k.settings.general.offer_install && setup::can_install(&k.dirs) {
            alerts.push(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(div().flex_1().min_w(px(260.)).child(widgets::note(
                        tr(
                            p,
                            "Keywright is running as a loose file. Install it to have it in the Start menu, in Windows search and in Installed apps. Your settings stay; no administrator needed.",
                            "O Keywright está rodando como arquivo solto. Instale para ele aparecer no menu Iniciar, na busca do Windows e em Aplicativos instalados. Suas configurações ficam; não precisa de administrador.",
                        ),
                        Tone::Info,
                        cx,
                    )))
                    .child(install_button("home-install", p))
                    .child(
                        Button::new("home-install-no")
                            .ghost()
                            .small()
                            .label(tr(p, "Not now", "Agora não"))
                            .on_click(|_, _, cx| {
                                app::update_settings(cx, |s| s.general.offer_install = false)
                            }),
                    ),
            );
        }
        if k.paused {
            alerts.push(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().min_w_0().child(widgets::note(
                        tr(
                            p,
                            "Keywright is paused: shortcuts, snippets and window moves are off.",
                            "O Keywright está pausado: atalhos, snippets e janelas estão desligados.",
                        ),
                        Tone::Warning,
                        cx,
                    )))
                    .child(
                        Button::new("resume")
                            .primary()
                            .small()
                            .label(tr(p, "Resume", "Retomar"))
                            .on_click(|_, _, cx| {
                                let _ = app::run_action("core.resume", cx);
                            }),
                    ),
            );
        }
        if self.overlaps.is_none() {
            let procs = keywright_input_win::winutil::running_processes();
            self.overlaps = Some(keywright_core::coexist::overlaps(&procs, st(cx)));
        }
        for o in self.overlaps.clone().unwrap_or_default() {
            let text = if p { o.pt } else { o.en };
            alerts.push(widgets::note(
                &text,
                if o.conflict {
                    Tone::Warning
                } else {
                    Tone::Info
                },
                cx,
            ));
        }
        if !alerts.is_empty() {
            out = out.child(v_flex().gap_2().children(alerts));
        }

        // What to open, with the user's real keys.
        let keys = |id: &str| k.keys_label_for(id);
        let kb = &k.settings.keyboard;
        let hyper = hyper_name(&kb.hyper_key, p);
        let alone = match (kb.hyper_tap.as_str(), p) {
            ("esc", true) => format!("Tocado sozinho, {hyper} vira Esc."),
            ("esc", false) => format!("Tapped alone, {hyper} is Esc."),
            ("none", true) => format!("Tocado sozinho, {hyper} não faz nada."),
            ("none", false) => format!("Tapped alone, {hyper} does nothing."),
            (_, true) => format!("Tocado sozinho, {hyper} funciona como antes."),
            (_, false) => format!("Tapped alone, {hyper} works as before."),
        };
        let shift_caps = kb.hyper_key == "caps" && kb.shift_tap_caps && kb.hyper_tap != "key";
        let shift_caps = match (shift_caps, p) {
            (true, true) => " Shift + Caps Lock liga o Caps Lock.",
            (true, false) => " Shift + Caps Lock turns Caps Lock on.",
            _ => "",
        };
        let hold = tr(
            p,
            "Held alone for a moment, it shows every shortcut.",
            "Segurado sozinho por um instante, mostra todos os atalhos.",
        );
        let about_hyper = format!("{alone}{shift_caps} {hold}");
        let hyper_line = (kb.hyper_key != "none").then(|| {
            h_flex()
                .gap_2()
                .px_1()
                .items_center()
                .text_sm()
                .text_color(t.muted_foreground)
                .child("Hyper =")
                .child(widgets::keys(&hyper, cx))
                .child(widgets::why("home-hyper", &about_hyper, cx))
        });
        let open: [(&str, Lucide, Hue, &str); 4] = [
            (
                "palette.open",
                Lucide::Command,
                Hue::Home,
                tr(p, "Commands", "Comandos"),
            ),
            (
                "clipboard.open",
                Lucide::Clipboard,
                Hue::Text,
                tr(p, "Clipboard", "Área de transferência"),
            ),
            (
                "network.open",
                Lucide::Network,
                Hue::Network,
                tr(p, "Network tools", "Ferramentas de rede"),
            ),
            (
                "help.cheatsheet",
                Lucide::Keyboard,
                Hue::Keyboard,
                tr(p, "All shortcuts", "Todos os atalhos"),
            ),
        ];
        let open: Vec<AnyElement> = open
            .into_iter()
            .enumerate()
            .map(|(i, (action, icon, hue, title))| {
                tile(("open", i), icon, hue, title, keys(action), cx)
                    .on_click(move |_, _, cx| {
                        cx.defer(move |cx| {
                            app::run_reported(action, keywright_core::usage::Via::Menu, cx)
                        })
                    })
                    .into_any_element()
            })
            .collect();

        // The parts of the app: a click configures, the switch turns off.
        let drag = match k.settings.windows.modifier.as_str() {
            "win" => "Win + drag",
            "lalt+win" => "Alt + Win + drag",
            _ => "Alt + drag",
        };
        let drag = if p {
            drag.replace("drag", "arrastar")
        } else {
            drag.to_string()
        };
        let s = &k.settings;
        let modules: Vec<Module> = vec![
            Module {
                title: tr(p, "Windows", "Janelas"),
                icon: Lucide::AppWindow,
                hue: Hue::Windows,
                keys: Some(drag),
                page: Page::Windows,
                on: s.windows.enabled,
                set: |s, v| s.windows.enabled = v,
            },
            Module {
                title: tr(p, "Clipboard history", "Histórico de cópias"),
                icon: Lucide::Clipboard,
                hue: Hue::Text,
                keys: keys("clipboard.open"),
                page: Page::Clipboard,
                on: s.clipboard.enabled,
                set: |s, v| s.clipboard.enabled = v,
            },
            Module {
                title: "Snippets",
                icon: Lucide::WandSparkles,
                hue: Hue::Text,
                keys: Some(":date".into()),
                page: Page::Snippets,
                on: s.expansion.enabled,
                set: |s, v| s.expansion.enabled = v,
            },
            Module {
                title: "Macros",
                icon: Lucide::Play,
                hue: Hue::Macros,
                keys: keys("macro.record_toggle"),
                page: Page::Macros,
                on: s.macros.enabled,
                set: |s, v| s.macros.enabled = v,
            },
            Module {
                title: tr(p, "Sound", "Som"),
                icon: Lucide::Volume2,
                hue: Hue::Sound,
                keys: keys("audio.mixer"),
                page: Page::Audio,
                on: s.audio.enabled,
                set: |s, v| s.audio.enabled = v,
            },
            Module {
                title: tr(p, "File search", "Busca de arquivos"),
                icon: Lucide::FolderSearch,
                hue: Hue::Files,
                keys: keys("everything.search"),
                page: Page::Search,
                on: s.everything.enabled,
                set: |s, v| s.everything.enabled = v,
            },
            Module {
                title: tr(p, "Shelf", "Prateleira"),
                icon: Lucide::Layers,
                hue: Hue::Files,
                keys: keys("shelf.toggle"),
                page: Page::Search,
                on: s.shelf.enabled,
                set: |s, v| s.shelf.enabled = v,
            },
            Module {
                title: tr(p, "Watched servers", "Servidores vigiados"),
                icon: Lucide::Radar,
                hue: Hue::Network,
                keys: match k.watch.down() {
                    0 => keys("network.watch"),
                    n => Some(format!("⚠ {n} {}", tr(p, "down", "fora do ar"))),
                },
                page: Page::Network,
                on: s.network.watch.enabled,
                set: |s, v| s.network.watch.enabled = v,
            },
        ];
        let modules: Vec<AnyElement> = modules
            .into_iter()
            .enumerate()
            .map(|(i, m)| {
                let (page, set) = (m.page, m.set);
                tile(("module", i), m.icon, m.hue, m.title, m.keys, cx)
                    .when(!m.on, |d| d.opacity(0.75))
                    .child(
                        // The switch is not a click on the tile.
                        div()
                            .id(("module-on", i))
                            .occlude()
                            .on_click(|_, _, cx| cx.stop_propagation())
                            .child(
                                widgets::switch(("module-sw", i), m.on, move |v, cx| {
                                    app::update_settings(cx, |s| set(s, v))
                                })
                                .accessibility_label(m.title),
                            ),
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx)))
                    .into_any_element()
            })
            .collect();
        let per_row = if narrow { 1 } else { 2 };
        out.child(
            v_flex()
                .gap_2()
                .child(tiles(open, if narrow { 2 } else { 4 }))
                .children(hyper_line),
        )
        .child(
            v_flex()
                .gap_2()
                .child(group(tr(p, "Modules", "Módulos"), None, cx))
                .child(tiles(modules, per_row)),
        )
    }

    pub(super) fn windows(
        &mut self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let s = st(cx).windows.clone();
        let on = s.enabled;
        let modifier = match s.modifier.as_str() {
            "win" => "Win",
            "lalt+win" => "Alt + Win",
            _ => "Alt",
        };
        let move_desc = if p {
            format!(
                "Segure {modifier} e arraste com o botão esquerdo em qualquer ponto da janela para mover; com o direito, para redimensionar pelo canto mais próximo. O outro botão ou Esc cancela e devolve a janela."
            )
        } else {
            format!(
                "Hold {modifier} and drag with the left button anywhere in a window to move it; with the right button to resize from the nearest corner. The other button or Esc cancels and puts it back."
            )
        };
        let layouts = LAYOUTS
            .iter()
            .map(|l| (l.to_string(), layout_name(l, p)))
            .collect();
        let middle = widgets::options(
            p,
            &[
                ("topmost", "Always on top", "Sempre visível"),
                ("maximize", "Maximize / restore", "Maximizar / restaurar"),
                ("minimize", "Minimize", "Minimizar"),
                ("lower", "Send to back", "Mandar para trás"),
                ("center", "Center", "Centralizar"),
                ("close", "Close", "Fechar"),
                ("none", "Nothing", "Nada"),
            ],
        );
        let wheel = widgets::options(
            p,
            &[
                ("opacity", "Transparency", "Transparência"),
                ("volume", "Volume", "Volume"),
                ("none", "Nothing", "Nada"),
            ],
        );
        let modifiers = widgets::options(
            p,
            &[
                ("lalt", "Left Alt", "Alt esquerdo"),
                ("win", "Win", "Win"),
                ("lalt+win", "Alt + Win", "Alt + Win"),
            ],
        );
        let excl = self.lists[0].clone();
        v_flex()
            .gap_5()
            .child(self.desks_card(narrow, cx))
            .child(
                v_flex()
                    .gap_2()
                    .child(group(tr(p, "Move and resize", "Mover e redimensionar"), Some(&move_desc), cx))
                    .child(
                        card(cx)
                            .child(row(
                                tr(p, "Move and resize with the mouse", "Mover e redimensionar com o mouse"),
                                tr(p, "Turns the whole window module on or off.", "Liga ou desliga todo o módulo de janelas."),
                                sw!(cx, "w-on", windows.enabled),
                                narrow,
                                cx,
                            ))
                            .when(on, |c| {
                                c.child(row(
                                    tr(p, "Modifier key", "Tecla modificadora"),
                                    tr(p, "The key you hold while dragging.", "A tecla que você segura enquanto arrasta."),
                                    pick!(cx, "w-mod", windows.modifier, modifiers),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Let plain Alt+click through", "Deixar Alt+clique normal passar"),
                                    tr(p, "A click without dragging still reaches the app, so apps that use Alt+click keep working.", "Um clique sem arrastar ainda chega ao app, então apps que usam Alt+clique continuam funcionando."),
                                    sw!(cx, "w-click", windows.click_through),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Double-click to maximize", "Clique duplo para maximizar"),
                                    tr(p, "Modifier + double-click maximizes or restores the window.", "Modificador + clique duplo maximiza ou restaura a janela."),
                                    sw!(cx, "w-dbl", windows.double_click_maximize),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Middle button", "Botão do meio"),
                                    tr(p, "What modifier + middle click does to the window under the mouse.", "O que modificador + clique do meio faz com a janela sob o mouse."),
                                    pick!(cx, "w-mid", windows.middle_action, middle),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Mouse wheel", "Roda do mouse"),
                                    tr(p, "What modifier + wheel does over a window.", "O que modificador + roda faz sobre uma janela."),
                                    pick!(cx, "w-wheel", windows.wheel_action, wheel),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Transparency step", "Passo de transparência"),
                                    tr(p, "How much each wheel notch changes the transparency.", "Quanto cada clique da roda muda a transparência."),
                                    num!(window, cx, "w-opa", windows.transparency_step as u8, (1, 50, 1), "%"),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Ghost window opacity", "Opacidade da janela fantasma"),
                                    tr(p, "How visible a ghost window stays (Hyper+G). Clicks always pass through it.", "Quanto a janela fantasma continua visível (Hyper+G). Os cliques sempre passam através dela."),
                                    num!(window, cx, "w-ghost", windows.ghost_opacity as u8, (20, 90, 5), "%"),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Highlight always-on-top windows", "Destacar janelas sempre visíveis"),
                                    tr(p, "Paints the border of a window pinned on top in the accent colour (Windows 11).", "Pinta a borda da janela fixada no topo com a cor de destaque (Windows 11)."),
                                    sw!(cx, "w-border", windows.topmost_border),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Leave full-screen apps alone", "Não mexer em apps em tela cheia"),
                                    tr(p, "Games and full-screen video never get moved by accident.", "Jogos e vídeos em tela cheia nunca são movidos sem querer."),
                                    sw!(cx, "w-full", windows.skip_fullscreen),
                                    narrow,
                                    cx,
                                ))
                            }),
                    ),
            )
            .when(on, |d| {
                d.child(
                    v_flex()
                        .gap_2()
                        .child(group(
                            tr(p, "Snapping and magnet", "Encaixe e ímã"),
                            Some(tr(
                                p,
                                "Drop a window at the left or right edge to fill half of the screen, at a corner for a quarter, at the top to maximize. The magnet makes edges stick to the screen and to other windows when they come close.",
                                "Solte a janela na borda esquerda ou direita para ocupar metade da tela, num canto para um quarto, no topo para maximizar. O ímã faz as bordas grudarem na tela e em outras janelas quando chegam perto.",
                            )),
                            cx,
                        ))
                        .child(
                            card(cx)
                                .child(row(
                                    tr(p, "Snap at screen edges", "Encaixar nas bordas da tela"),
                                    tr(p, "Shows a preview of the area before you drop.", "Mostra uma prévia da área antes de soltar."),
                                    sw!(cx, "w-snap", windows.edge_snap),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Snap distance", "Distância do encaixe"),
                                    tr(p, "How close to the edge the mouse must be.", "Quão perto da borda o mouse precisa estar."),
                                    num!(window, cx, "w-snapd", windows.snap_distance as u32, (4, 200, 4), " px"),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Magnetic screen edges", "Bordas da tela magnéticas"),
                                    tr(p, "While moving or resizing, window edges stick to the screen edges.", "Ao mover ou redimensionar, as bordas da janela grudam nas bordas da tela."),
                                    sw!(cx, "w-mag", windows.magnet),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Stick to other windows", "Grudar em outras janelas"),
                                    tr(p, "Edges also stick to the edges of the other visible windows.", "As bordas também grudam nas bordas das outras janelas visíveis."),
                                    sw!(cx, "w-magw", windows.magnet_windows),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Magnet strength", "Força do ímã"),
                                    tr(p, "Distance at which an edge jumps to its neighbour. Hold Ctrl while dragging to place freely.", "Distância em que a borda pula para a vizinha. Segure Ctrl ao arrastar para posicionar livremente."),
                                    num!(window, cx, "w-magd", windows.magnet_distance as u32, (2, 80, 2), " px"),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Zones", "Zonas"),
                                    tr(p, "Hold Shift while dragging to drop into a zone. Hyper + arrows move the active window between zones.", "Segure Shift ao arrastar para soltar numa zona. Hyper + setas movem a janela ativa entre as zonas."),
                                    widgets::choice("w-zones", layouts, &s.zones.clone(), |v, cx| {
                                        app::update_settings(cx, |s| s.windows.zones = v)
                                    }),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Gap between zones", "Espaço entre zonas"),
                                    tr(p, "Empty space left between windows placed in zones.", "Espaço vazio deixado entre janelas colocadas em zonas."),
                                    num!(window, cx, "w-gap", windows.zone_gap as u32, (0, 64, 2), " px"),
                                    narrow,
                                    cx,
                                )),
                        ),
                )
                .child(
                    v_flex()
                        .gap_2()
                        .child(group(
                            tr(p, "Apps to leave alone", "Apps que não devem ser mexidos"),
                            Some(tr(
                                p,
                                "Keywright never moves or resizes these. Windows of apps running as administrator can only be moved if Keywright also runs as administrator (a Windows security rule).",
                                "O Keywright nunca move nem redimensiona estes. Janelas de apps rodando como administrador só podem ser movidas se o Keywright também rodar como administrador (regra de segurança do Windows).",
                            )),
                            cx,
                        ))
                        .child(card(cx).p_3().child(excl)),
                )
            })
    }

    pub(super) fn clipboard(
        &mut self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let on = k.settings.clipboard.enabled;
        let capture_paused = k.capture_paused;
        let last = k.last_capture.clone();
        let ignore = self.lists[1].clone();
        let positions = widgets::options(
            p,
            &[
                ("center", "Center of the screen", "Centro da tela"),
                ("mouse", "Next to the mouse", "Perto do mouse"),
                (
                    "caret",
                    "Next to the text cursor",
                    "Perto do cursor de texto",
                ),
            ],
        );
        let confirm = self.confirm.as_deref() == Some("clip-clear");
        let diag = match last {
            Some((when, what)) => {
                if p {
                    format!("Última mudança {}: {what}", ago(when, p))
                } else {
                    format!("Last change {}: {what}", ago(when, p))
                }
            }
            None => tr(
                p,
                "Nothing copied since Keywright started.",
                "Nada copiado desde que o Keywright abriu.",
            )
            .into(),
        };
        let builtin = ALWAYS_IGNORED.join(", ");
        let ignore_desc = if p {
            format!(
                "O que for copiado nestes apps nunca é salvo. Gerenciadores de senha são sempre ignorados: {builtin}."
            )
        } else {
            format!(
                "Copies made in these apps are never saved. Password managers are always ignored: {builtin}."
            )
        };
        v_flex()
            .gap_5()
            .child(
                card(cx)
                    .child(row(
                        tr(p, "Keep a clipboard history", "Manter histórico"),
                        tr(p, "Everything is stored encrypted with your Windows account and never leaves this PC.", "Tudo fica criptografado com a sua conta do Windows e nunca sai deste PC."),
                        sw!(cx, "c-on", clipboard.enabled),
                        narrow,
                        cx,
                    ))
                    .when(on, |c| {
                        c.child(row(
                            tr(p, "Pause capturing", "Pausar captura"),
                            tr(p, "While paused nothing new is saved. Handy before copying something private.", "Enquanto pausado nada novo é salvo. Útil antes de copiar algo privado."),
                            widgets::switch("c-pause", capture_paused, |_, cx| {
                                let _ = app::run_action("clipboard.toggle_capture", cx);
                            }),
                            narrow,
                            cx,
                        ))
                        .child(row(
                            tr(p, "Items to keep", "Itens guardados"),
                            tr(p, "Older items are removed first. Pinned items always stay.", "Os mais antigos saem primeiro. Itens fixados sempre ficam."),
                            num!(window, cx, "c-max", clipboard.max_items as u32, (10, 5000, 50), ""),
                            narrow,
                            cx,
                        ))
                        .child(row(
                            tr(p, "Forget after", "Esquecer depois de"),
                            tr(p, "Days; 0 keeps items until the limit above is reached.", "Dias; 0 mantém até atingir o limite acima."),
                            num!(window, cx, "c-days", clipboard.max_days as u32, (0, 365, 1), tr(p, " days", " dias")),
                            narrow,
                            cx,
                        ))
                        .child(row(
                            tr(p, "Paste when picked", "Colar ao escolher"),
                            tr(p, "Picking an item pastes it into the app you were in. Off: it is only copied.", "Escolher um item cola no app em que você estava. Desligado: só copia."),
                            sw!(cx, "c-paste", clipboard.paste_on_pick),
                            narrow,
                            cx,
                        ))
                        .child(row(
                            tr(p, "Where the history opens", "Onde o histórico abre"),
                            tr(p, "Center of the screen, next to the mouse, or next to the text cursor.", "Centro da tela, perto do mouse ou perto do cursor de texto."),
                            pick!(cx, "c-pos", clipboard.position, positions),
                            narrow,
                            cx,
                        ))
                    }),
            )
            .child(self.screen_text_card(narrow, cx))
            .when(on, |d| {
                d.child(
                    v_flex()
                        .gap_2()
                        .child(group(tr(p, "What to keep", "O que guardar"), None, cx))
                        .child(
                            card(cx)
                                .child(row(
                                    tr(p, "Images and screenshots", "Imagens e prints"),
                                    tr(p, "Includes Print Screen, Win+Shift+S and images copied from apps.", "Inclui Print Screen, Win+Shift+S e imagens copiadas de apps."),
                                    sw!(cx, "c-img", clipboard.images),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Search the text in images", "Buscar o texto das imagens"),
                                    tr(p, "Windows reads the text of copied images on this PC, one at a time, so a screenshot is found by what it says. The text is encrypted like the rest.", "O Windows lê o texto das imagens copiadas neste PC, uma por vez, para achar um print pelo que está escrito nele. O texto fica criptografado como o resto."),
                                    sw!(cx, "c-ocr", clipboard.image_text),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Largest image", "Maior imagem"),
                                    tr(p, "Bigger images are skipped (size after compression).", "Imagens maiores são ignoradas (tamanho depois de comprimir)."),
                                    num!(window, cx, "c-imgmb", clipboard.max_image_mb as u32, (1, 64, 1), " MB"),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Copied files", "Arquivos copiados"),
                                    tr(p, "Remembers the paths of files copied in Explorer.", "Lembra os caminhos de arquivos copiados no Explorer."),
                                    sw!(cx, "c-files", clipboard.files),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Keep formatting", "Manter formatação"),
                                    tr(p, "Also keeps the HTML and RTF versions so pasting keeps bold, links and tables. Use Shift+Enter in the history to paste plain text.", "Guarda também as versões HTML e RTF, para colar com negrito, links e tabelas. Use Shift+Enter no histórico para colar texto puro."),
                                    sw!(cx, "c-rich", clipboard.rich_text),
                                    narrow,
                                    cx,
                                )),
                        ),
                )
                .child(
                    v_flex()
                        .gap_2()
                        .child(group(tr(p, "Privacy", "Privacidade"), None, cx))
                        .child(
                            card(cx)
                                .child(row(
                                    tr(p, "Skip passwords and card numbers", "Ignorar senhas e números de cartão"),
                                    tr(p, "Text that looks like a password, card number, IBAN or secret key is not saved. Apps that mark a copy as private are always respected.", "Texto que parece senha, cartão, IBAN ou chave secreta não é salvo. Apps que marcam a cópia como privada são sempre respeitados."),
                                    sw!(cx, "c-sens", clipboard.skip_sensitive),
                                    narrow,
                                    cx,
                                ))
                                .child(
                                    v_flex()
                                        .p_3()
                                        .gap_2()
                                        .child(widgets::muted(ignore_desc, cx))
                                        .child(ignore),
                                ),
                        ),
                )
                .child(
                    v_flex()
                        .gap_2()
                        .child(group(
                            tr(p, "Diagnostics", "Diagnóstico"),
                            Some(tr(
                                p,
                                "If something you copied is missing from the history, this line says why.",
                                "Se algo que você copiou não aparece no histórico, esta linha diz o porquê.",
                            )),
                            cx,
                        ))
                        .child(widgets::note(&diag, Tone::Info, cx))
                        .child(
                            h_flex().child(
                                Button::new("c-clear")
                                    .when(confirm, |b| b.danger())
                                    .when(!confirm, |b| b.outline())
                                    .small()
                                    .icon(Lucide::Trash)
                                    .label(if confirm {
                                        tr(p, "Click again to delete all unpinned items", "Clique de novo para apagar os itens não fixados")
                                    } else {
                                        tr(p, "Clear history", "Limpar histórico")
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.confirm.as_deref() == Some("clip-clear") {
                                            this.confirm = None;
                                            let _ = app::run_action("clipboard.clear", cx);
                                            let p = pt(cx);
                                            this.say(tr(p, "History cleared (pinned items kept).", "Histórico limpo (fixados mantidos)."), Tone::Success, cx);
                                        } else {
                                            this.confirm = Some("clip-clear".into());
                                            cx.notify();
                                        }
                                    })),
                            ),
                        ),
                )
            })
    }

    pub(super) fn audio(
        &mut self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let on = st(cx).audio.enabled;
        if on && self.outputs.is_none() {
            self.outputs = Some(audio::outputs());
        }
        let outputs = self.outputs.clone().unwrap_or_default();
        let mic = audio::mic_muted();
        let positions = widgets::options(
            p,
            &[
                (
                    "tray",
                    "Above the tray, bottom right",
                    "Acima da bandeja, canto inferior direito",
                ),
                ("center", "Center of the screen", "Centro da tela"),
            ],
        );
        let mut devices = card(cx);
        if outputs.is_empty() {
            devices = devices.child(div().p_3().child(widgets::muted(
                tr(
                    p,
                    "No output devices found.",
                    "Nenhuma saída de som encontrada.",
                ),
                cx,
            )));
        }
        for (i, o) in outputs.into_iter().enumerate() {
            let control: AnyElement = if o.is_default {
                widgets::note(tr(p, "Default", "Padrão"), Tone::Success, cx).into_any_element()
            } else {
                let (id, name) = (o.id.clone(), o.name.clone());
                Button::new(("out", i))
                    .outline()
                    .small()
                    .label(tr(p, "Make default", "Tornar padrão"))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        app::set_default_output(id.clone(), name.clone(), cx);
                        this.outputs = None;
                        cx.spawn(async move |this, cx| {
                            cx.background_executor()
                                .timer(std::time::Duration::from_millis(600))
                                .await;
                            let _ = this.update(cx, |this, cx| {
                                this.outputs = None;
                                cx.notify();
                            });
                        })
                        .detach();
                        cx.notify();
                    }))
                    .into_any_element()
            };
            devices = devices.child(row(&o.name, "", control, narrow, cx));
        }
        v_flex()
            .gap_5()
            .child(
                card(cx)
                    .child(row(
                        tr(p, "Audio shortcuts and mixer", "Atalhos de áudio e mixer"),
                        tr(p, "Volume keys, mute, microphone and the per-app mixer.", "Teclas de volume, mudo, microfone e o mixer por app."),
                        sw!(cx, "a-on", audio.enabled),
                        narrow,
                        cx,
                    ))
                    .when(on, |c| {
                        c.child(row(
                            tr(p, "Volume step", "Passo do volume"),
                            tr(p, "Change per key press or wheel notch.", "Mudança por toque de tecla ou clique da roda."),
                            num!(window, cx, "a-step", audio.step as u8, (1, 25, 1), "%"),
                            narrow,
                            cx,
                        ))
                        .child(row(
                            tr(p, "Where the mixer opens", "Onde o mixer abre"),
                            tr(p, "Above the tray, like the Windows volume panel, or in the center of the screen.", "Acima da bandeja, como o painel de volume do Windows, ou no centro da tela."),
                            pick!(cx, "a-pos", audio.mixer_position, positions),
                            narrow,
                            cx,
                        ))
                        .child(row(
                            tr(p, "Lower other sounds during calls", "Abaixar outros sons em chamadas"),
                            tr(p, "While a program uses the microphone (Meet, Teams, WhatsApp, Discord), music and videos from other programs get quieter, and come back when it stops. Sounds of the calling program itself stay as they are.", "Enquanto um programa usa o microfone (Meet, Teams, WhatsApp, Discord), música e vídeos de outros programas ficam mais baixos e voltam quando ele para. Os sons do próprio programa da chamada não mudam."),
                            sw!(cx, "a-duck", audio.duck_calls),
                            narrow,
                            cx,
                        ))
                        .when(st(cx).audio.duck_calls, |c| {
                            c.child(row(
                                tr(p, "Volume of other sounds in a call", "Volume dos outros sons na chamada"),
                                tr(p, "Share of each program's own volume.", "Parte do volume de cada programa."),
                                num!(window, cx, "a-duck-lvl", audio.duck_level as u8, (0, 80, 5), "%"),
                                narrow,
                                cx,
                            ))
                        })
                        .child(fact(
                            tr(p, "Microphone", "Microfone"),
                            match mic {
                                Some(true) => tr(p, "Muted for every app.", "Mudo para todos os apps."),
                                Some(false) => tr(p, "On.", "Ligado."),
                                None => tr(p, "No microphone found.", "Nenhum microfone encontrado."),
                            },
                            Button::new("a-mic")
                                .outline()
                                .small()
                                .icon(if mic == Some(true) { Lucide::MicOff } else { Lucide::Mic })
                                .label(if mic == Some(true) {
                                    tr(p, "Unmute", "Ligar")
                                } else {
                                    tr(p, "Mute", "Silenciar")
                                })
                                .disabled(mic.is_none())
                                .on_click(cx.listener(|_, _, _, cx| {
                                    let _ = app::run_action("audio.mic_mute", cx);
                                    cx.notify();
                                })),
                            narrow,
                            cx,
                        ))
                    }),
            )
            .when(on, |d| {
                d.child(
                    v_flex()
                        .gap_2()
                        .child(
                            h_flex()
                                .gap_2()
                                .items_end()
                                .child(div().flex_1().child(group(
                                    tr(p, "Output devices", "Saídas de som"),
                                    Some(tr(
                                        p,
                                        "Switching the default output uses an undocumented Windows interface, the same other audio tools use; a Windows update could break it.",
                                        "Trocar a saída padrão usa uma interface não documentada do Windows, a mesma de outras ferramentas de áudio; uma atualização do Windows pode quebrar isso.",
                                    )),
                                    cx,
                                )))
                                .child(
                                    Button::new("a-refresh")
                                        .ghost()
                                        .small()
                                        .icon(Lucide::RefreshCw)
                                        .accessibility_label(tr(p, "Refresh", "Atualizar"))
                                        .tooltip(tr(p, "Refresh", "Atualizar"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.outputs = None;
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(devices),
                )
            })
    }

    pub(super) fn search(
        &mut self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let running = everything::available();
        let k = cx.global::<Keywright>();
        let search_keys = k.keys_label_for("everything.search");
        let shelf_keys = k.keys_label_for("shelf.toggle");
        let every_on = k.settings.everything.enabled;
        let status = if running {
            widgets::note(
                tr(
                    p,
                    "Everything is running: searches are instant.",
                    "O Everything está rodando: as buscas são instantâneas.",
                ),
                Tone::Success,
                cx,
            )
        } else {
            widgets::note(
                tr(
                    p,
                    "Everything is not running. Keywright talks to it but does not include it: install it from voidtools.com (free) and keep it running.",
                    "O Everything não está rodando. O Keywright conversa com ele mas não o inclui: instale pelo voidtools.com (grátis) e deixe-o aberto.",
                ),
                Tone::Warning,
                cx,
            )
        };
        let search_desc = match search_keys {
            Some(k) if p => {
                format!("Abra a busca com {k}. Enter abre, Ctrl+Enter mostra na pasta.")
            }
            Some(k) => {
                format!("Open the search with {k}. Enter opens, Ctrl+Enter shows in folder.")
            }
            None => String::new(),
        };
        let shelf_desc = match shelf_keys {
            Some(k) if p => format!(
                "Mostre ou esconda com {k}. Arraste arquivos para ela e tire quando precisar."
            ),
            Some(k) => format!(
                "Show or hide it with {k}. Drag files onto it and take them off when needed."
            ),
            None => tr(
                p,
                "Drag files onto it and take them off when needed.",
                "Arraste arquivos para ela e tire quando precisar.",
            )
            .into(),
        };
        v_flex()
            .gap_5()
            .child(
                v_flex()
                    .gap_2()
                    .child(group(tr(p, "File search", "Busca de arquivos"), Some(&search_desc), cx))
                    .child(status)
                    .when(!running, |d| {
                        d.child(
                            h_flex().child(
                                Button::new("s-site")
                                    .outline()
                                    .small()
                                    .icon(Lucide::ExternalLink)
                                    .label("voidtools.com")
                                    .on_click(|_, _, _| shell::open_str("https://www.voidtools.com/")),
                            ),
                        )
                    })
                    .child(
                        card(cx)
                            .child(row(
                                tr(p, "Search with Everything", "Buscar com o Everything"),
                                tr(p, "Hyper + E opens a file search that asks Everything, if it is running.", "Hyper + E abre uma busca de arquivos que consulta o Everything, se ele estiver rodando."),
                                sw!(cx, "s-on", everything.enabled),
                                narrow,
                                cx,
                            ))
                            .when(every_on, |c| {
                                c.child(row(
                                    tr(p, "Results to show", "Resultados mostrados"),
                                    tr(p, "More results take a little longer to show.", "Mais resultados levam um pouco mais para aparecer."),
                                    num!(window, cx, "s-max", everything.max_results as u32, (5, 500, 5), ""),
                                    narrow,
                                    cx,
                                ))
                                .child(row(
                                    tr(p, "Match the whole path", "Procurar no caminho inteiro"),
                                    tr(p, "Also finds files whose folder matches, not only the name. You can also start a search with path:.", "Também acha arquivos cuja pasta combina, não só o nome. Você também pode começar a busca com path:."),
                                    sw!(cx, "s-path", everything.match_path),
                                    narrow,
                                    cx,
                                ))
                            }),
                    ),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(group(tr(p, "Shelf", "Prateleira"), Some(&shelf_desc), cx))
                    .child(
                        card(cx)
                            .child(row(
                                tr(p, "Use the shelf", "Usar a prateleira"),
                                tr(p, "A small window to park files while you move them between folders and apps.", "Uma janelinha para deixar arquivos enquanto você os leva entre pastas e apps."),
                                sw!(cx, "sh-on", shelf.enabled),
                                narrow,
                                cx,
                            ))
                            .child(row(
                                tr(p, "Keep it above other windows", "Manter acima das outras janelas"),
                                tr(p, "The shelf stays visible while you work in other apps.", "A prateleira fica visível enquanto você usa outros apps."),
                                sw!(cx, "sh-top", shelf.always_on_top),
                                narrow,
                                cx,
                            )),
                    ),
            )
    }

    pub(super) fn general(&mut self, narrow: bool, _: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let paused = cx.global::<Keywright>().paused;
        let autostart_on = autostart::is_on();
        let autostart_problem = if autostart_on {
            autostart::problem(p)
        } else {
            None
        };
        let langs = vec![
            (
                "auto".to_string(),
                tr(p, "Same as Windows", "Igual ao Windows").to_string(),
            ),
            ("en".to_string(), "English".to_string()),
            ("pt".to_string(), "Português (Brasil)".to_string()),
        ];
        let themes = widgets::options(
            p,
            &[
                ("system", "Same as Windows", "Igual ao Windows"),
                ("light", "Light", "Claro"),
                ("dark", "Dark", "Escuro"),
            ],
        );
        let confirm = self.confirm.as_deref() == Some("reset");
        let dirs = cx.global::<Keywright>().dirs.clone();
        let program = if setup::is_installed_copy() {
            Some(row(
                tr(p, "Windows program", "Programa do Windows"),
                tr(
                    p,
                    "Installed: in the Start menu, in Windows search and in Installed apps, where you can also remove it.",
                    "Instalado: aparece no menu Iniciar, na busca do Windows e em Aplicativos instalados, onde também dá para remover.",
                ),
                Button::new("g-apps")
                    .outline()
                    .small()
                    .label(tr(p, "Installed apps", "Aplicativos instalados"))
                    .on_click(|_, _, _| {
                        shell::launch("Settings", "ms-settings:appsfeatures", "", "", false)
                    }),
                narrow,
                cx,
            ))
        } else if setup::can_install(&dirs) {
            Some(row(
                tr(p, "Windows program", "Programa do Windows"),
                tr(
                    p,
                    "Now a loose file. Installing adds it to the Start menu, Windows search and Installed apps. Your settings stay; no administrator needed.",
                    "Agora é um arquivo solto. Instalar o coloca no menu Iniciar, na busca do Windows e em Aplicativos instalados. Suas configurações ficam; não precisa de administrador.",
                ),
                install_button("g-install", p),
                narrow,
                cx,
            ))
        } else {
            None
        };
        v_flex()
            .gap_5()
            .child(
                card(cx)
                    .child(row(
                        tr(p, "Language", "Idioma"),
                        tr(p, "Menus, messages and this window.", "Menus, mensagens e esta janela."),
                        pick!(cx, "g-lang", general.language, langs),
                        narrow,
                        cx,
                    ))
                    .child(row(
                        tr(p, "Theme", "Tema"),
                        "",
                        pick!(cx, "g-theme", general.theme, themes),
                        narrow,
                        cx,
                    ))
                    .child(row(tr(p, "Accent colour", "Cor de destaque"), "", accents(cx), narrow, cx))
                    .child(row(
                        tr(p, "Show explanations", "Mostrar explicações"),
                        tr(p, "Shows the text behind every ⓘ, always.", "Mostra sempre o texto que fica atrás de cada ⓘ."),
                        sw!(cx, "g-explain", general.explain),
                        narrow,
                        cx,
                    ))
                    .children(program)
                    .child(row(
                        tr(p, "Start with Windows", "Iniciar com o Windows"),
                        tr(p, "Starts quietly in the tray when you sign in. No administrator rights needed.", "Inicia discretamente na bandeja ao entrar no Windows. Não precisa de administrador."),
                        widgets::switch("g-auto", autostart_on, |v, cx| {
                            if let Err(e) = autostart::set(v) {
                                cx.global_mut::<Keywright>().log.line(&format!("autostart: {e}"));
                            }
                            app::refresh_menu(cx);
                            cx.refresh_windows();
                        }),
                        narrow,
                        cx,
                    ))
                    .when_some(autostart_problem, |c, msg| {
                        c.child(div().px_4().pb_3().child(widgets::note(&msg, Tone::Warning, cx)))
                    })
                    .child(row(
                        tr(p, "On-screen feedback", "Avisos na tela"),
                        tr(p, "A small pill near the bottom of the screen confirms volume, always-on-top, zones and other actions.", "Uma pequena pílula perto da base da tela confirma volume, sempre visível, zonas e outras ações."),
                        sw!(cx, "g-osd", general.osd),
                        narrow,
                        cx,
                    ))
                    .child(row(
                        tr(p, "Tell me when settings reload", "Avisar quando recarregar"),
                        tr(p, "Shows a notice after you edit a settings file by hand.", "Mostra um aviso depois de editar um arquivo de configuração à mão."),
                        sw!(cx, "g-reload", general.notify_reload),
                        narrow,
                        cx,
                    ))
                    .child(row(
                        tr(p, "Pause Keywright", "Pausar o Keywright"),
                        tr(p, "Turns off shortcuts, snippets and window moves until you resume. The tray icon shows the state.", "Desliga atalhos, snippets e janelas até você retomar. O ícone da bandeja mostra o estado."),
                        widgets::switch("g-pause", paused, |v, cx| {
                            let _ = app::run_action(if v { "core.pause" } else { "core.resume" }, cx);
                        }),
                        narrow,
                        cx,
                    )),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(group(
                        tr(p, "Backup", "Backup"),
                        Some(tr(
                            p,
                            "One file with your settings, shortcuts, snippets and macros, to move to another PC. The clipboard history is not included. The file is not encrypted (so another PC can read it), and macros can contain text you typed: keep it somewhere safe.",
                            "Um arquivo com configurações, atalhos, snippets e macros, para levar a outro PC. O histórico da área de transferência não entra. O arquivo não é criptografado (para outro PC conseguir ler) e macros podem conter texto que você digitou: guarde-o em lugar seguro.",
                        )),
                        cx,
                    ))
                    .child(
                        h_flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                Button::new("g-export")
                                    .outline()
                                    .small()
                                    .icon(Lucide::Upload)
                                    .label(tr(p, "Export…", "Exportar…"))
                                    .on_click(cx.listener(|_, _, _, cx| export(cx))),
                            )
                            .child(
                                Button::new("g-import")
                                    .outline()
                                    .small()
                                    .icon(Lucide::Download)
                                    .label(tr(p, "Import…", "Importar…"))
                                    .on_click(cx.listener(|_, _, _, cx| import(cx))),
                            )
                            .child(open_button("g-cfg", tr(p, "Open settings folder", "Abrir pasta de configurações"), "config.open")),
                    ),
            )
            .child(self.profiles(p, narrow, cx))
            .child(
                v_flex()
                    .gap_2()
                    .child(group(
                        tr(p, "Start over", "Recomeçar"),
                        Some(tr(
                            p,
                            "Puts every setting and shortcut back to the default. Snippets, macros and the clipboard history stay.",
                            "Volta todas as configurações e atalhos ao padrão. Snippets, macros e o histórico ficam.",
                        )),
                        cx,
                    ))
                    .child(
                        h_flex().child(
                            Button::new("g-reset")
                                .when(confirm, |b| b.danger())
                                .when(!confirm, |b| b.outline())
                                .small()
                                .icon(Lucide::RotateCcw)
                                .label(if confirm {
                                    tr(p, "Click again to reset everything", "Clique de novo para redefinir tudo")
                                } else {
                                    tr(p, "Reset settings", "Redefinir configurações")
                                })
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if this.confirm.as_deref() == Some("reset") {
                                        this.confirm = None;
                                        app::update_settings(cx, |s| {
                                            let launchers = std::mem::take(&mut s.launchers);
                                            *s = keywright_core::settings::Settings {
                                                launchers,
                                                ..Default::default()
                                            };
                                            s.general.welcome_done = true;
                                        });
                                        let p = pt(cx);
                                        this.say(tr(p, "Settings reset.", "Configurações redefinidas."), Tone::Success, cx);
                                    } else {
                                        this.confirm = Some("reset".into());
                                        cx.notify();
                                    }
                                })),
                        ),
                    ),
            )
    }

    pub(super) fn about(&mut self, narrow: bool, _: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let t = cx.theme().clone();
        let k = cx.global::<Keywright>();
        let report = crash::report_path(&k.dirs.data);
        let has_report = report.exists();
        let portable = k.dirs.portable;
        let config = k.dirs.config.display().to_string();
        let data = k.dirs.data.display().to_string();
        let log = k.log.path().display().to_string();
        let update = k.update.clone();
        let info = format!(
            "Keywright {}\nportable: {portable}\nconfig: {config}\ndata: {data}\npaused: {}\ninput engine: {}\nkeyboard problems: {}\nconfig error: {}",
            keywright_core::VERSION,
            k.paused,
            k.input_running(),
            k.keyboard_problems.len(),
            k.config_error.as_deref().unwrap_or("none"),
        );
        v_flex()
            .gap_5()
            .child(
                h_flex()
                    .gap_4()
                    .items_center()
                    .p_4()
                    .rounded(px(10.))
                    .border_1()
                    .border_color(t.border)
                    .bg(t.background.opacity(0.6))
                    .child(widgets::logo(56.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_0p5()
                            .child(div().text_xl().font_weight(FontWeight::SEMIBOLD).child("Keywright"))
                            .child(widgets::muted(
                                format!(
                                    "{} {}{}",
                                    tr(p, "Version", "Versão"),
                                    keywright_core::VERSION,
                                    if portable { tr(p, " · portable", " · portátil") } else { "" }
                                ),
                                cx,
                            ))
                            .child(widgets::muted(
                                tr(
                                    p,
                                    "Keyboard, window, clipboard and network tools for Windows.",
                                    "Ferramentas de teclado, janelas, cópias e rede para Windows.",
                                ),
                                cx,
                            )),
                    ),
            )
            .child(self.updates(update, narrow, cx))
            .child(
                v_flex()
                    .gap_2()
                    .child(group(tr(p, "Privacy", "Privacidade"), None, cx))
                    .child(widgets::note(
                        tr(
                            p,
                            "No telemetry. Keywright uses the network only for the daily update check (it can be turned off above), for the network tools and the public IP when you use them, and for the servers you ask it to watch. The clipboard history and macros are encrypted with your Windows account. Keys are only recorded during a macro recording you start, shown by the red pill, and while you set a shortcut.",
                            "Sem telemetria. O Keywright só usa a rede para a busca diária de atualização (dá para desligar acima), para as ferramentas de rede e o IP público quando você as usa, e para os servidores que você pede para vigiar. O histórico e as macros são criptografados com a sua conta do Windows. Teclas só são gravadas durante uma gravação de macro iniciada por você, indicada pela pílula vermelha, e enquanto você define um atalho.",
                        ),
                        Tone::Success,
                        cx,
                    )),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(group(tr(p, "Your files", "Seus arquivos"), None, cx))
                    .child(
                        card(cx)
                            .child(fact(
                                tr(p, "Settings, snippets and keys", "Configurações, snippets e teclas"),
                                &config,
                                open_button("ab-cfg", tr(p, "Open", "Abrir"), "config.open"),
                                narrow,
                                cx,
                            ))
                            .child(fact(
                                tr(p, "History, macros and shelf (encrypted)", "Histórico, macros e prateleira (criptografados)"),
                                &data,
                                open_button("ab-data", tr(p, "Open", "Abrir"), "data.open"),
                                narrow,
                                cx,
                            ))
                            .child(fact(
                                tr(p, "Log", "Log"),
                                &log,
                                open_button("ab-log", tr(p, "Open", "Abrir"), "log.open"),
                                narrow,
                                cx,
                            ))
                            .when(has_report, |c| {
                                c.child(fact(
                                    tr(p, "Last crash report", "Último relatório de falha"),
                                    &report.display().to_string(),
                                    Button::new("ab-crash")
                                        .outline()
                                        .small()
                                        .label(tr(p, "Open", "Abrir"))
                                        .on_click(move |_, _, _| shell::open(&report)),
                                    narrow,
                                    cx,
                                ))
                            }),
                    )
                    .child(
                        h_flex().child(
                            Button::new("ab-copy")
                                .ghost()
                                .small()
                                .icon(Lucide::Copy)
                                .label(tr(p, "Copy diagnostic info", "Copiar informações de diagnóstico"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    app::copy_content(keywright_core::clip::Content::Text(info.clone()), cx);
                                    let p = pt(cx);
                                    this.say(tr(p, "Copied. Paste it into a bug report if you want; it has no personal data besides folder paths.", "Copiado. Cole num relato de problema se quiser; não tem dados pessoais além dos caminhos das pastas."), Tone::Success, cx);
                                })),
                        ),
                    ),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(group(tr(p, "Notes", "Observações"), None, cx))
                    .child(widgets::muted(
                        tr(
                            p,
                            "Keywright is open source and works with other tools without including them: Everything (voidtools) for file search, and Espanso files can be imported. Those names belong to their owners; Keywright is not affiliated with them. Switching the default audio output uses an undocumented Windows interface that a Windows update could change.",
                            "O Keywright é código aberto e funciona com outras ferramentas sem incluí-las: Everything (voidtools) para busca de arquivos, e arquivos do Espanso podem ser importados. Esses nomes pertencem aos donos; o Keywright não tem ligação com eles. Trocar a saída de áudio padrão usa uma interface não documentada do Windows que uma atualização pode mudar.",
                        ),
                        cx,
                    )),
            )
    }
}

/// The accent colours as dots; a ring marks the one in use.
fn accents(cx: &App) -> Div {
    use keywright_core::color;
    let p = pt(cx);
    let t = cx.theme();
    let dark = t.is_dark();
    let now = st(cx).general.accent.clone();
    let windows = crate::win::system::accent_colour();
    let names = color::ACCENTS
        .iter()
        .map(|a| (a.id, if p { a.pt } else { a.en }))
        .chain([(
            color::FROM_WINDOWS,
            tr(p, "Same as Windows", "Igual ao Windows"),
        )]);
    let known = color::ACCENTS.iter().any(|a| a.id == now) || now == color::FROM_WINDOWS;
    h_flex()
        .gap_1()
        .children(names.enumerate().map(|(i, (id, name))| {
            let on = now == id || (!known && i == 0);
            let c: Hsla = rgb(color::accent(id, windows, dark)).into();
            div()
                .id(("accent", i))
                .role(Role::RadioButton)
                .aria_label(name)
                .aria_selected(on)
                .p(px(3.))
                .rounded_full()
                .border_2()
                .border_color(if on {
                    t.foreground
                } else {
                    transparent_black()
                })
                .cursor_pointer()
                .when(!on, |d| d.hover(|d| d.border_color(t.border)))
                .child(
                    div()
                        .size(px(20.))
                        .rounded_full()
                        .bg(c)
                        .flex()
                        .items_center()
                        .justify_center()
                        .when(id == color::FROM_WINDOWS, |d| {
                            d.child(
                                Icon::new(Lucide::AppWindow)
                                    .with_size(px(11.))
                                    .text_color(white()),
                            )
                        }),
                )
                .tooltip(move |window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new(name).build(window, cx)
                })
                .on_click(move |_, _, cx| {
                    app::update_settings(cx, |s| s.general.accent = id.to_string())
                })
        }))
}

fn layout_name(l: &str, p: bool) -> String {
    match l {
        "halves" => tr(p, "Halves", "Metades").into(),
        "thirds" => tr(p, "Thirds", "Terços").into(),
        "quarters" => tr(p, "Quarters", "Quartos").into(),
        "center" => tr(p, "Center column", "Coluna central").into(),
        other => {
            if let Some((c, r)) = keywright_core::zones::parse_grid(other) {
                format!("{}{c} × {r}", tr(p, "Grid ", "Grade "))
            } else {
                other.to_string()
            }
        }
    }
}

impl SettingsView {
    /// Saved setups to switch between (General page).
    fn profiles(&mut self, p: bool, narrow: bool, cx: &mut Context<Self>) -> Div {
        let names = app::list_profiles(cx);
        let current = st(cx).general.profile.clone();
        let t = cx.theme().clone();
        let mut list = card(cx);
        if names.is_empty() {
            list = list.child(div().px_4().py_3().child(widgets::muted(
                tr(
                    p,
                    "No profiles yet. Save the current settings as the first one.",
                    "Nenhum perfil ainda. Salve as configurações atuais como o primeiro.",
                ),
                cx,
            )));
        }
        for (i, name) in names.iter().enumerate() {
            let is_current = name.eq_ignore_ascii_case(&current);
            let confirm_id = format!("profile-del:{name}");
            let confirming = self.confirm.as_deref() == Some(confirm_id.as_str());
            let (n1, n2, n3) = (name.clone(), name.clone(), name.clone());
            let mut actions = h_flex().gap_1().flex_wrap();
            if !is_current {
                actions = actions.child(
                    Button::new(("pf-load", i))
                        .outline()
                        .small()
                        .label(tr(p, "Switch", "Usar"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            match app::load_profile(&n1, cx) {
                                Ok(m) => this.say(m, Tone::Success, cx),
                                Err(e) => this.say(e, Tone::Danger, cx),
                            }
                        })),
                );
            }
            actions = actions
                .child(
                    Button::new(("pf-save", i))
                        .ghost()
                        .small()
                        .icon(Lucide::Save)
                        .accessibility_label(tr(
                            p,
                            "Save current settings here",
                            "Salvar as configurações atuais aqui",
                        ))
                        .tooltip(tr(
                            p,
                            "Save current settings here",
                            "Salvar as configurações atuais aqui",
                        ))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let p = pt(cx);
                            match app::save_profile(&n2, cx) {
                                Ok(()) => this.say(
                                    if p {
                                        format!("Perfil {n2} atualizado.")
                                    } else {
                                        format!("Profile {n2} updated.")
                                    },
                                    Tone::Success,
                                    cx,
                                ),
                                Err(e) => this.say(e, Tone::Danger, cx),
                            }
                        })),
                )
                .child(
                    Button::new(("pf-del", i))
                        .ghost()
                        .small()
                        .icon(Lucide::Trash)
                        .when(confirming, |b| {
                            b.label(tr(p, "Click again to delete", "Clique de novo para apagar"))
                        })
                        .accessibility_label(tr(p, "Delete profile", "Apagar perfil"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let id = format!("profile-del:{n3}");
                            if this.confirm.as_deref() != Some(id.as_str()) {
                                this.confirm = Some(id);
                                cx.notify();
                                return;
                            }
                            this.confirm = None;
                            if let Err(e) = app::delete_profile(&n3, cx) {
                                this.say(e, Tone::Danger, cx);
                            }
                            cx.notify();
                        })),
                );
            let keys = cx
                .global::<Keywright>()
                .keys_label_for(&format!("profile.load:{name}"));
            list = list.child(
                h_flex()
                    .px_4()
                    .py_2p5()
                    .gap_3()
                    .when(i > 0, |d| d.border_t_1().border_color(t.border))
                    .child(Icon::new(Lucide::CircleUser).text_color(t.muted_foreground))
                    .child(
                        h_flex()
                            .flex_1()
                            .min_w_0()
                            .gap_2()
                            .flex_wrap()
                            .child(div().font_weight(FontWeight::MEDIUM).child(name.clone()))
                            .when(is_current, |d| {
                                d.child(
                                    div()
                                        .px_2()
                                        .rounded(px(10.))
                                        .bg(t.primary.opacity(0.12))
                                        .text_xs()
                                        .text_color(t.primary)
                                        .child(tr(p, "in use", "em uso")),
                                )
                            })
                            .when_some(keys, |d, k| d.child(widgets::keys(&k, cx))),
                    )
                    .child(actions),
            );
        }
        let add = h_flex()
            .gap_2()
            .flex_wrap()
            .child(div().flex_1().min_w(px(180.)).child(Input::new(&self.profile_name).small()))
            .child(
                Button::new("pf-new")
                    .primary()
                    .small()
                    .icon(Lucide::Plus)
                    .label(tr(p, "Save as new profile", "Salvar como novo perfil"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let name = this.profile_name.read(cx).value().trim().to_string();
                        let p = pt(cx);
                        if app::list_profiles(cx).iter().any(|n| n.eq_ignore_ascii_case(&name)) {
                            this.say(
                                if p { format!("Já existe um perfil {name}. Use o botão de salvar dele para substituir.") } else { format!("A profile named {name} exists. Use its save button to replace it.") },
                                Tone::Warning,
                                cx,
                            );
                            return;
                        }
                        match app::save_profile(&name, cx) {
                            Ok(()) => {
                                this.profile_name.update(cx, |s, cx| s.set_value("", window, cx));
                                this.say(
                                    if p { format!("Perfil {name} salvo. Dê um atalho a ele em Atalhos.") } else { format!("Profile {name} saved. Give it a shortcut on the Shortcuts page.") },
                                    Tone::Success,
                                    cx,
                                );
                            }
                            Err(e) => this.say(e, Tone::Danger, cx),
                        }
                    })),
            );
        let _ = narrow;
        v_flex()
            .gap_2()
            .child(group(
                tr(p, "Profiles", "Perfis"),
                Some(tr(
                    p,
                    "Saved sets of settings to switch between, e.g. Work and Home: shortcuts, Hyper key, modules and app shortcuts. Snippets, macros and the clipboard history are shared by all profiles. Switch from here, the command palette or a shortcut.",
                    "Conjuntos de configurações salvos para alternar, ex.: Trabalho e Casa: atalhos, tecla Hyper, módulos e atalhos de apps. Snippets, macros e o histórico são compartilhados por todos. Troque aqui, pela paleta ou por um atalho.",
                )),
                cx,
            ))
            .child(list)
            .child(add)
    }
}

/// Saves a backup file chosen by the user.
fn export(cx: &mut Context<SettingsView>) {
    let dir = dirs_home();
    let rx = cx.prompt_for_new_path(&dir, Some("keywright-backup.json"));
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(Some(path))) = rx.await {
            let _ = this.update(cx, |this, cx| {
                let p = pt(cx);
                match app::export_backup(&path, cx) {
                    Ok(()) => this.say(
                        format!("{} {}", tr(p, "Saved to", "Salvo em"), path.display()),
                        Tone::Success,
                        cx,
                    ),
                    Err(e) => this.say(e, Tone::Danger, cx),
                }
            });
        }
    })
    .detach();
}

/// Restores a backup file chosen by the user.
fn import(cx: &mut Context<SettingsView>) {
    let rx = cx.prompt_for_paths(PathPromptOptions {
        files: true,
        directories: false,
        multiple: false,
        prompt: None,
    });
    cx.spawn(async move |this, cx| {
        if let Ok(Ok(Some(paths))) = rx.await
            && let Some(path) = paths.first().cloned()
        {
            let _ = this.update(cx, |this, cx| {
                let p = pt(cx);
                match app::import_backup(&path, cx) {
                    Ok(()) => this.say(
                        tr(p, "Backup restored.", "Backup restaurado."),
                        Tone::Success,
                        cx,
                    ),
                    Err(e) => this.say(e, Tone::Danger, cx),
                }
            });
        }
    })
    .detach();
}

fn dirs_home() -> std::path::PathBuf {
    std::env::var_os("USERPROFILE")
        .map(|h| std::path::PathBuf::from(h).join("Documents"))
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir)
}
