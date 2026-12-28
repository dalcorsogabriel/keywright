//! Pages that edit lists: Shortcuts, Keys & mouse, App shortcuts, Snippets
//! and Macros, plus the small app-list editor used by several pages.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState, Textarea};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::actions::{self, ACTIONS, Group};
use keywright_core::i18n::Lang;
use keywright_core::keyboard::{self, Chord};
use keywright_core::macros::{Action, Step, WaitWindow};
use keywright_core::settings::{HYPER_KEYS, Launcher, Remap, Settings};
use keywright_core::snippets::{self, Snippet};

use super::pages::hyper_name;
use super::{Page, SettingsView, pt, st, tr};
use crate::ui::assets::Lucide;
use crate::ui::widgets::{self, Tone, card, fact, group, row};
use crate::win::app::{self, Keywright};

const GROUPS: [Group; 9] = [
    Group::General,
    Group::Clipboard,
    Group::Windows,
    Group::Text,
    Group::Audio,
    Group::Macros,
    Group::Tools,
    Group::Network,
    Group::System,
];

/// An action row: id, label, explanation.
type Entry = (&'static str, &'static str, &'static str);

pub(super) fn sid(prefix: &str, key: &str) -> ElementId {
    ElementId::Name(SharedString::from(format!("{prefix}-{key}")))
}

use super::util::{exe_names, label_combo, speed_key, speed_options, step_text};

/// Whether a "Run" button makes sense in settings: commands that act on the
/// window in front, the selected text or the app under the mouse would only
/// hit the settings window itself.
pub(super) fn runnable(id: &str) -> bool {
    id == "screen.copy_text"
        || !(actions::acts_behind_popup(id)
            || matches!(id, "core.quit" | "settings.open" | "app.install_update"))
}

/// Commands shown under "Shortcuts for this section" on a settings page.
fn section_actions(page: Page) -> Vec<&'static actions::ActionInfo> {
    let pick = |a: &actions::ActionInfo| -> bool {
        match page {
            Page::Keyboard => a.id == "ring.open",
            Page::Windows => a.group == Group::Windows,
            Page::Clipboard => {
                a.group == Group::Clipboard || (a.group == Group::Text && a.id.starts_with("text."))
            }
            Page::Snippets => a.id == "expansion.toggle",
            Page::Macros => a.group == Group::Macros,
            Page::Audio => a.group == Group::Audio,
            Page::Search => matches!(a.id, "everything.search" | "shelf.toggle"),
            Page::General => {
                a.group == Group::General
                    || matches!(a.id, "awake.toggle" | "config.open" | "log.open")
            }
            Page::System => a.group == Group::System,
            _ => false,
        }
    };
    ACTIONS.iter().filter(|a| pick(a)).collect()
}

impl SettingsView {
    /// The keys of an action plus a button that runs it now, when that
    /// makes sense from the settings window.
    pub(super) fn action_control(&self, action: &str, cx: &mut Context<Self>) -> Div {
        let keys = self.keys_control(action, cx);
        if !runnable(action) {
            return keys;
        }
        let p = pt(cx);
        let id = action.to_string();
        h_flex().gap_1().items_center().child(keys).child(
            Button::new(sid("run", action))
                .ghost()
                .small()
                .icon(Lucide::Play)
                .accessibility_label(tr(p, "Run now", "Executar agora"))
                .tooltip(tr(p, "Run now", "Executar agora"))
                .on_click(move |_, _, cx| {
                    let id = id.clone();
                    // Deferred: some commands open or close windows,
                    // which is refused while this one handles the click.
                    cx.defer(move |cx| {
                        app::run_reported(&id, keywright_core::usage::Via::Menu, cx);
                    });
                }),
        )
    }

    /// "Shortcuts for this section": the commands of a page with their keys
    /// and a Run button, so nothing is reachable only by keyboard.
    pub(super) fn section_shortcuts(
        &self,
        page: Page,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let list = section_actions(page);
        if list.is_empty() {
            return None;
        }
        let p = pt(cx);
        let lang = if p { Lang::Pt } else { Lang::En };
        let mut c = card(cx);
        for a in list {
            let control = self.action_control(a.id, cx);
            c = c.child(row(a.label(lang), a.help(lang), control, narrow, cx));
        }
        Some(
            v_flex()
                .gap_2()
                .child(group(
                    tr(p, "Shortcuts", "Atalhos"),
                    Some(tr(
                        p,
                        "Click the keys to change them; the play button runs the command now.",
                        "Clique nas teclas para trocar; o botão de play executa o comando agora.",
                    )),
                    cx,
                ))
                .child(c),
        )
    }

    /// The keys of an action, click to record new ones.
    pub(super) fn keys_control(&self, action: &str, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let t = cx.theme().clone();
        if self.capturing.as_deref() == Some(action) {
            return h_flex()
                .gap_1()
                .items_center()
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded(crate::ui::theme::look(cx).small_radius())
                        .border_1()
                        .border_color(t.primary)
                        .bg(t.primary.opacity(0.12))
                        .text_xs()
                        .text_color(crate::ui::theme::look(cx).accent_text())
                        .child(tr(
                            p,
                            "Press the keys… Esc cancels",
                            "Pressione as teclas… Esc cancela",
                        )),
                )
                .child(
                    Button::new(sid("stop", action))
                        .ghost()
                        .small()
                        .icon(Lucide::Close)
                        .accessibility_label(tr(p, "Cancel recording", "Cancelar gravação"))
                        .on_click(cx.listener(|this, _, _, cx| this.stop_recording(cx))),
                );
        }
        let mine: Vec<(Chord, String)> = st(cx)
            .shortcuts
            .iter()
            .filter(|s| s.action == action)
            .filter_map(|s| Chord::parse(&s.keys).ok().map(|c| (c, s.app.clone())))
            .collect();
        let bound: Vec<String> = mine.iter().map(|(c, _)| c.label()).collect();
        // Only Hyper shortcuts can be limited to one app (D-029).
        let scope = mine
            .first()
            .filter(|(c, _)| c.is_hyper())
            .map(|(_, app)| app.clone());
        let chips: Vec<Div> = bound.iter().map(|b| widgets::keys(b, cx)).collect();
        let empty = bound.is_empty();
        let a = action.to_string();
        let rec = h_flex()
            .id(sid("rec", action))
            .gap_1p5()
            .px_1p5()
            .py_1()
            .min_h(px(28.))
            .items_center()
            .rounded(crate::ui::theme::look(cx).small_radius())
            .border_1()
            .border_color(t.border)
            .cursor_pointer()
            .hover(|d| d.border_color(t.primary))
            .when(empty, |d| {
                d.child(
                    div()
                        .px_1()
                        .text_xs()
                        .text_color(t.muted_foreground)
                        .child(tr(p, "Set shortcut", "Definir atalho")),
                )
            })
            .children(chips)
            .on_click(cx.listener(move |this, _, _, cx| this.record(a.clone(), cx)));
        let a = action.to_string();
        let everywhere = tr(p, "Everywhere", "Em todo lugar");
        let scope_menu = scope.map(|current| {
            let a = action.to_string();
            let only = tr(p, "Only in", "Só em");
            Button::new(sid("scope", action))
                .ghost()
                .small()
                .icon(Lucide::AppWindow)
                .when(!current.is_empty(), |b| b.label(current.clone()))
                .accessibility_label(if current.is_empty() {
                    format!("{everywhere}. {only}…")
                } else {
                    format!("{only} {current}")
                })
                .tooltip(tr(
                    p,
                    "Where this shortcut works: everywhere, or only while one app is in front",
                    "Onde este atalho vale: em todo lugar, ou só com um app em primeiro plano",
                ))
                .dropdown_caret(!current.is_empty())
                .dropdown_menu(move |mut menu, _, _| {
                    menu = menu.max_h(px(360.)).scrollable(true);
                    let a0 = a.clone();
                    menu = menu.item(
                        PopupMenuItem::new(everywhere)
                            .checked(current.is_empty())
                            .on_click(move |_, _, cx| app::set_shortcut_app(&a0, "", cx)),
                    );
                    // Read the running apps only when the menu opens.
                    let mut apps = keywright_input_win::winutil::running_apps();
                    if !current.is_empty() && !apps.contains(&current) {
                        apps.insert(0, current.clone());
                    }
                    apps.retain(|x| x != "keywright.exe");
                    for exe in apps {
                        let a = a.clone();
                        let label = format!("{only} {exe}");
                        let checked = exe == current;
                        menu = menu.item(
                            PopupMenuItem::new(label)
                                .checked(checked)
                                .on_click(move |_, _, cx| app::set_shortcut_app(&a, &exe, cx)),
                        );
                    }
                    menu
                })
        });
        h_flex()
            .gap_1()
            .items_center()
            .child(rec)
            .children(scope_menu)
            .when(!empty, |d| {
                d.child(
                    Button::new(sid("clr", action))
                        .ghost()
                        .small()
                        .icon(Lucide::Close)
                        .accessibility_label(tr(p, "Remove shortcut", "Remover atalho"))
                        .tooltip(tr(p, "Remove shortcut", "Remover atalho"))
                        .on_click(move |_, _, cx| app::set_shortcut(&a, None, cx)),
                )
            })
    }

    pub(super) fn shortcuts(
        &mut self,
        narrow: bool,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let lang = if p { Lang::Pt } else { Lang::En };
        let q = self.filter.read(cx).value().trim().to_lowercase();
        let k = cx.global::<Keywright>();
        let hyper = hyper_name(&k.settings.keyboard.hyper_key, p);
        let advanced = k.settings.keyboard.advanced_file;
        let problems = k.keyboard_problems.clone();
        let mut custom: Vec<(String, String)> = Vec::new();
        for name in app::list_profiles(cx) {
            let id = format!("profile.load:{name}");
            custom.push((id.clone(), k.action_label(&id)));
        }
        for s in &k.settings.shortcuts {
            if actions::find(&s.action).is_none() && !custom.iter().any(|(a, _)| *a == s.action) {
                custom.push((s.action.clone(), k.action_label(&s.action)));
            }
        }
        let keys_of = |id: &str| -> String {
            k.settings
                .shortcuts
                .iter()
                .filter(|s| s.action == id)
                .map(|s| s.keys.clone())
                .collect::<Vec<_>>()
                .join(" ")
        };
        let hit =
            |texts: &[&str]| q.is_empty() || texts.iter().any(|t| t.to_lowercase().contains(&q));
        let mut groups: Vec<(Group, Vec<Entry>)> = Vec::new();
        for g in GROUPS {
            let items: Vec<_> = ACTIONS
                .iter()
                .filter(|a| a.group == g)
                .filter(|a| {
                    hit(&[
                        a.en,
                        a.pt,
                        a.help(lang),
                        a.id,
                        g.label(lang),
                        &keys_of(a.id),
                    ])
                })
                .map(|a| (a.id, a.label(lang), a.help(lang)))
                .collect();
            if !items.is_empty() {
                groups.push((g, items));
            }
        }
        custom.retain(|(a, l)| hit(&[a, l, &keys_of(a)]));
        let intro = if p {
            format!(
                "Hyper = segurar {hyper}. Clique nas teclas de um comando e pressione a nova combinação: Esc cancela, Backspace remove. Combinações sem Hyper (ex.: Ctrl+Alt+K) também funcionam, mas o Windows recusa algumas que já usa. Para um toque duplo, toque Shift, Ctrl ou Alt duas vezes."
            )
        } else {
            format!(
                "Hyper = hold {hyper}. Click the keys of a command and press the new combination: Esc cancels, Backspace removes. Combinations without Hyper (e.g. Ctrl+Alt+K) work too, but Windows refuses some it already uses. For a double tap, tap Shift, Ctrl or Alt twice."
            )
        };
        let confirm = self.confirm.as_deref() == Some("reset-keys");
        let mut out = v_flex()
            .gap_5()
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .items_center()
                    .child(div().text_sm().child("Hyper ="))
                    .child(widgets::keys(&hyper, cx))
                    .child(widgets::why("hyper", &intro, cx))
                    .child(
                        Button::new("change-hyper")
                            .ghost()
                            .small()
                            .label(tr(p, "Change", "Trocar"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.go(super::Page::Keyboard, cx)
                            })),
                    ),
            )
            .when(advanced, |d| {
                d.child(widgets::note(
                    tr(
                        p,
                        "Advanced mode is on: shortcuts come from keys.toml. Changes here are saved but only used after you turn advanced mode off (Keys & mouse page).",
                        "O modo avançado está ligado: os atalhos vêm do keys.toml. Mudanças aqui são salvas mas só valem depois de desligar o modo avançado (página Teclas e mouse).",
                    ),
                    Tone::Warning,
                    cx,
                ))
            })
            .when(!problems.is_empty(), |d| {
                d.child(widgets::note(&format!("• {}", problems.join("\n• ")), Tone::Warning, cx))
            })
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(200.))
                            .child(Input::new(&self.filter).small().cleanable(true)),
                    )
                    .child(
                        Button::new("keys-reset")
                            .when(confirm, |b| b.danger())
                            .when(!confirm, |b| b.outline())
                            .small()
                            .icon(Lucide::RotateCcw)
                            .label(if confirm {
                                tr(p, "Click again to reset", "Clique de novo para redefinir")
                            } else {
                                tr(p, "Restore defaults", "Restaurar padrão")
                            })
                            .on_click(cx.listener(|this, _, _, cx| {
                                if this.confirm.as_deref() == Some("reset-keys") {
                                    this.confirm = None;
                                    app::update_settings(cx, |s| {
                                        let mine: Vec<_> = s
                                            .shortcuts
                                            .iter()
                                            .filter(|x| actions::find(&x.action).is_none())
                                            .cloned()
                                            .collect();
                                        s.shortcuts = keywright_core::settings::default_shortcuts();
                                        for m in mine {
                                            if !s.shortcuts.iter().any(|x| x.keys == m.keys) {
                                                s.shortcuts.push(m);
                                            }
                                        }
                                    });
                                    let p = pt(cx);
                                    this.say(tr(p, "Default shortcuts restored.", "Atalhos padrão restaurados."), Tone::Success, cx);
                                } else {
                                    this.confirm = Some("reset-keys".into());
                                    cx.notify();
                                }
                            })),
                    ),
            );
        if groups.is_empty() && custom.is_empty() {
            out = out.child(widgets::muted(
                tr(p, "No command matches.", "Nenhum comando encontrado."),
                cx,
            ));
        }
        for (g, items) in groups {
            let mut c = card(cx);
            for (id, label, help) in items {
                let control = self.action_control(id, cx);
                c = c.child(row(label, help, control, narrow, cx));
            }
            out = out.child(
                v_flex()
                    .gap_2()
                    .child(group(g.label(lang), None, cx))
                    .child(c),
            );
        }
        if !custom.is_empty() {
            let mut c = card(cx);
            for (id, label) in custom {
                let control = self.keys_control(&id, cx);
                c = c.child(fact(&label, &id, control, narrow, cx));
            }
            out = out.child(
                v_flex()
                    .gap_2()
                    .child(group(
                        tr(p, "Apps, macros and snippets", "Apps, macros e snippets"),
                        Some(tr(
                            p,
                            "Shortcuts you gave to app shortcuts, macros and snippets.",
                            "Atalhos que você deu a apps, macros e snippets.",
                        )),
                        cx,
                    ))
                    .child(c),
            );
        }
        if q.is_empty() {
            out = out.child(self.usage_card(narrow, cx));
        }
        out
    }

    pub(super) fn keyboard(
        &mut self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let kb = k.settings.keyboard.clone();
        let problems = k.keyboard_problems.clone();
        let keys_path = k.keys_path().display().to_string();
        let hyper = hyper_name(&kb.hyper_key, p);
        let hyper_opts: Vec<(String, String)> = HYPER_KEYS
            .iter()
            .map(|h| (h.to_string(), hyper_name(h, p)))
            .collect();
        let tap_opts = vec![
            ("esc".to_string(), "Esc".to_string()),
            (
                "key".to_string(),
                if p {
                    format!("A função normal ({hyper})")
                } else {
                    format!("Its normal job ({hyper})")
                },
            ),
            ("none".to_string(), tr(p, "Nothing", "Nada").to_string()),
        ];
        let nav_opts = widgets::options(
            p,
            &[
                ("hjkl", "H J K L (like Vim)", "H J K L (como no Vim)"),
                ("ijkl", "I J K L (inverted T)", "I J K L (T invertido)"),
                ("off", "Off", "Desligado"),
            ],
        );
        let hyper_desc = tr(
            p,
            "Hold it and press another key to run a Keywright shortcut. Hyper shortcuts never clash with other programs, because no program uses that key as a modifier.",
            "Segure e pressione outra tecla para rodar um atalho do Keywright. Atalhos com Hyper nunca brigam com outros programas, porque nenhum programa usa essa tecla como modificador.",
        );
        let mut hyper_card = card(cx).child(row(
            tr(p, "Hyper key", "Tecla Hyper"),
            hyper_desc,
            widgets::choice("kb-hyper", hyper_opts, &kb.hyper_key, |v, cx| {
                app::update_settings(cx, |s| s.keyboard.hyper_key = v)
            }),
            narrow,
            cx,
        ));
        if kb.hyper_key == "ralt" {
            hyper_card = hyper_card.child(div().p_3().child(widgets::note(
                tr(
                    p,
                    "On ABNT2 and most European layouts Right Alt (AltGr) types characters such as / ? ° € @. Pick another key unless you never type them.",
                    "No ABNT2 e na maioria dos teclados europeus o Alt direito (AltGr) digita caracteres como / ? ° € @. Escolha outra tecla, a não ser que nunca os use.",
                ),
                Tone::Warning,
                cx,
            )));
        }
        if kb.hyper_key == "none" {
            hyper_card = hyper_card.child(div().p_3().child(widgets::note(
                tr(
                    p,
                    "Without a Hyper key only shortcuts with Ctrl, Alt or Win work, and the arrow layer is off.",
                    "Sem tecla Hyper só funcionam atalhos com Ctrl, Alt ou Win, e a camada de setas fica desligada.",
                ),
                Tone::Info,
                cx,
            )));
        } else {
            hyper_card = hyper_card
                .child(row(
                    tr(p, "When tapped alone", "Quando tocada sozinha"),
                    tr(
                        p,
                        "A quick press and release, without another key.",
                        "Um toque rápido, sem outra tecla.",
                    ),
                    widgets::choice("kb-tap", tap_opts, &kb.hyper_tap, |v, cx| {
                        app::update_settings(cx, |s| s.keyboard.hyper_tap = v)
                    }),
                    narrow,
                    cx,
                ))
                .when(kb.hyper_key == "caps" && kb.hyper_tap != "key", |c| {
                    c.child(row(
                        tr(p, "Shift + tap = Caps Lock", "Shift + toque = Caps Lock"),
                        tr(p, "Keeps a way to turn real Caps Lock on and off.", "Mantém um jeito de ligar e desligar o Caps Lock de verdade."),
                        widgets::switch("kb-shiftcaps", kb.shift_tap_caps, |v, cx| {
                            app::update_settings(cx, |s| s.keyboard.shift_tap_caps = v)
                        }),
                        narrow,
                        cx,
                    ))
                })
                .child(row(
                    tr(p, "Hold time", "Tempo de segurar"),
                    tr(
                        p,
                        "How long the key must be held before it counts as Hyper. Raise it if Hyper fires by accident while you type fast.",
                        "Quanto tempo a tecla precisa ficar pressionada para contar como Hyper. Aumente se o Hyper disparar sem querer quando você digita rápido.",
                    ),
                    widgets::stepper(
                        "kb-term",
                        i64::from(kb.tapping_term_ms),
                        (100, 600, 25),
                        " ms",
                        |v, cx| app::update_settings(cx, |s| s.keyboard.tapping_term_ms = v as u32),
                        window,
                        cx,
                    ),
                    narrow,
                    cx,
                ))
                .child(row(
                    tr(p, "Arrows on the letters", "Setas nas letras"),
                    tr(
                        p,
                        "Hyper + these letters act as arrow keys (add Shift to select). U and O are Home and End; Backspace is Delete.",
                        "Hyper + estas letras viram setas (com Shift seleciona). U e O são Home e End; Backspace vira Delete.",
                    ),
                    widgets::choice("kb-nav", nav_opts, &kb.navigation, |v, cx| {
                        app::update_settings(cx, |s| s.keyboard.navigation = v)
                    }),
                    narrow,
                    cx,
                ))
                .child(row(
                    tr(p, "Show the shortcut sheet", "Mostrar a lista de atalhos"),
                    tr(
                        p,
                        "Holding Hyper alone for half a second shows every shortcut; it goes away when you let go.",
                        "Segurar o Hyper sozinho por meio segundo mostra todos os atalhos; some quando você solta.",
                    ),
                    widgets::switch("kb-sheet", kb.cheat_sheet, |v, cx| {
                        app::update_settings(cx, |s| s.keyboard.cheat_sheet = v)
                    }),
                    narrow,
                    cx,
                ));
        }

        // Remaps.
        let mut remaps = card(cx);
        if kb.remaps.is_empty() {
            remaps = remaps.child(div().p_3().child(widgets::muted(
                tr(p, "No remaps yet.", "Nenhum remapeamento ainda."),
                cx,
            )));
        }
        for (i, r) in kb.remaps.iter().enumerate() {
            let title = format!("{}  →  {}", label_combo(&r.from), label_combo(&r.to));
            let desc = if r.app.is_empty() {
                tr(p, "Everywhere", "Em todo lugar").to_string()
            } else if p {
                format!("Só em {}", r.app)
            } else {
                format!("Only in {}", r.app)
            };
            remaps = remaps.child(fact(
                &title,
                &desc,
                Button::new(("rm-del", i))
                    .ghost()
                    .small()
                    .icon(Lucide::Trash)
                    .accessibility_label(tr(p, "Delete", "Apagar"))
                    .tooltip(tr(p, "Delete", "Apagar"))
                    .on_click(move |_, _, cx| {
                        app::update_settings(cx, |s| {
                            if i < s.keyboard.remaps.len() {
                                s.keyboard.remaps.remove(i);
                            }
                        })
                    }),
                narrow,
                cx,
            ));
        }
        let add_row = h_flex()
            .p_3()
            .gap_2()
            .flex_wrap()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w(px(120.))
                    .child(Input::new(&self.remap_from).small()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(150.))
                    .child(Input::new(&self.remap_to).small()),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(150.))
                    .child(Input::new(&self.remap_app).small()),
            )
            .child(
                Button::new("rm-add")
                    .primary()
                    .small()
                    .icon(Lucide::Plus)
                    .label(tr(p, "Add", "Adicionar"))
                    .on_click(cx.listener(|this, _, window, cx| this.add_remap(window, cx))),
            );
        remaps = remaps.child(add_row).child(div().px_3().pb_3().child(widgets::muted(
            tr(
                p,
                "Key names: a–z, 0–9, f1–f24, esc, tab, caps, enter, space, backspace, del, ins, home, end, pgup, pgdn, left, right, up, down, lctrl, rctrl, lalt, ralt, lshift, rshift, lwin, menu, printscreen. A target can add modifiers: ctrl+shift+esc. The target block turns the key off.",
                "Nomes de teclas: a–z, 0–9, f1–f24, esc, tab, caps, enter, space, backspace, del, ins, home, end, pgup, pgdn, left, right, up, down, lctrl, rctrl, lalt, ralt, lshift, rshift, lwin, menu, printscreen. O destino pode ter modificadores: ctrl+shift+esc. O destino block desliga a tecla.",
            ),
            cx,
        )));

        let advanced_desc = if p {
            format!(
                "Para quem quer camadas, tap-dance e mapas por app escritos à mão em {keys_path}. Ligado, a tecla Hyper acima e a página Atalhos são ignoradas."
            )
        } else {
            format!(
                "For layers, tap-dance and per-app keymaps written by hand in {keys_path}. When on, the Hyper key above and the Shortcuts page are ignored."
            )
        };
        v_flex()
            .gap_5()
            .when(!problems.is_empty(), |d| {
                d.child(widgets::note(&format!("• {}", problems.join("\n• ")), Tone::Warning, cx))
            })
            .child(hyper_card)
            .when(kb.hyper_key != "none", |d| {
                d.child(self.accents_card(narrow, cx))
            })
            .child(self.ring_card(narrow, window, cx))
            .child(
                v_flex()
                    .gap_2()
                    .child(group(
                        tr(p, "Remap keys", "Remapear teclas"),
                        Some(tr(
                            p,
                            "Make one key act as another, everywhere or only in one app. Original keys come back when Keywright is paused.",
                            "Faça uma tecla agir como outra, em todo lugar ou só num app. As teclas originais voltam quando o Keywright é pausado.",
                        )),
                        cx,
                    ))
                    .child(remaps),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(group(tr(p, "Advanced", "Avançado"), None, cx))
                    .child(
                        card(cx)
                            .child(row(
                                tr(p, "Use a keys.toml file", "Usar um arquivo keys.toml"),
                                &advanced_desc,
                                widgets::switch("kb-adv", kb.advanced_file, |v, cx| {
                                    app::update_settings(cx, |s| s.keyboard.advanced_file = v)
                                }),
                                narrow,
                                cx,
                            ))
                            .child(row(
                                tr(p, "Start from what is set here", "Começar do que está configurado aqui"),
                                tr(
                                    p,
                                    "Writes the current Hyper key, remaps and shortcuts to keys.toml (an old file is kept as keys.toml.bak).",
                                    "Grava a tecla Hyper, os remapeamentos e os atalhos atuais no keys.toml (um arquivo antigo vira keys.toml.bak).",
                                ),
                                h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new("kb-export")
                                            .outline()
                                            .small()
                                            .label(tr(p, "Export", "Exportar"))
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                let p = pt(cx);
                                                match app::export_keys(cx) {
                                                    Ok(path) => this.say(
                                                        format!("{} {}", tr(p, "Saved to", "Salvo em"), path.display()),
                                                        Tone::Success,
                                                        cx,
                                                    ),
                                                    Err(e) => this.say(e, Tone::Danger, cx),
                                                }
                                            })),
                                    )
                                    .child(
                                        Button::new("kb-open")
                                            .ghost()
                                            .small()
                                            .label(tr(p, "Open", "Abrir"))
                                            .on_click(|_, _, cx| {
                                                let _ = app::run_action("keys.open", cx);
                                            }),
                                    ),
                                narrow,
                                cx,
                            )),
                    ),
            )
    }

    fn add_remap(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let p = pt(cx);
        let from = self.remap_from.read(cx).value().to_string();
        let to = self.remap_to.read(cx).value().to_string();
        let app_name = exe_names(&self.remap_app.read(cx).value())
            .into_iter()
            .next()
            .unwrap_or_default();
        match keyboard::validate_remap(&from, &to) {
            Ok((from, to)) => {
                let dup = st(cx)
                    .keyboard
                    .remaps
                    .iter()
                    .any(|r| r.from == from && r.app == app_name);
                if dup {
                    self.say(
                        tr(
                            p,
                            "That key already has a remap there; delete it first.",
                            "Essa tecla já tem um remapeamento aí; apague-o antes.",
                        ),
                        Tone::Warning,
                        cx,
                    );
                    return;
                }
                app::update_settings(cx, move |s| {
                    s.keyboard.remaps.push(Remap {
                        from,
                        to,
                        app: app_name,
                    })
                });
                for i in [&self.remap_from, &self.remap_to, &self.remap_app] {
                    i.update(cx, |s, cx| s.set_value("", window, cx));
                }
                self.say(
                    tr(p, "Remap added.", "Remapeamento adicionado."),
                    Tone::Success,
                    cx,
                );
            }
            Err(e) => self.say(e, Tone::Danger, cx),
        }
    }

    pub(super) fn launchers(
        &mut self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let launchers = st(cx).launchers.clone();
        let mut out = v_flex().gap_5();
        if self.launcher.is_some() {
            out = out.child(self.launcher_editor(narrow, window, cx));
        } else {
            out = out.child(
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(
                    Button::new("l-add")
                        .primary()
                        .small()
                        .icon(Lucide::Plus)
                        .label(tr(p, "Add app shortcut", "Adicionar atalho de app"))
                        .on_click(
                            cx.listener(|this, _, window, cx| this.edit_launcher(None, window, cx)),
                        ),
                    )
                    .child(widgets::why(
                        "launchers",
                        tr(
                            p,
                            "Give any program, document, folder or website its own shortcut. \"Bring forward\" switches to the window when the program is already open instead of opening a second copy; \"Show or hide\" also minimizes it when it is already in front.",
                            "Dê um atalho próprio a qualquer programa, documento, pasta ou site. \"Trazer para frente\" vai para a janela se o programa já estiver aberto em vez de abrir outra cópia; \"Mostrar ou esconder\" também minimiza se ele já estiver na frente.",
                        ),
                        cx,
                    )),
            );
        }
        let mut list = card(cx);
        if launchers.is_empty() {
            list = list.child(div().p_3().child(widgets::muted(
                tr(
                    p,
                    "No app shortcuts yet. Example: Hyper + B for the browser, Hyper + N for notes.",
                    "Nenhum atalho de app ainda. Exemplo: Hyper + B para o navegador, Hyper + N para notas.",
                ),
                cx,
            )));
        }
        for l in launchers {
            let action = format!("launch:{}", l.id);
            let keys = self.keys_control(&action, cx);
            let mode = match l.mode.as_str() {
                "launch" => tr(p, "always opens a new one", "sempre abre um novo"),
                "toggle" => tr(p, "show or hide", "mostrar ou esconder"),
                _ => tr(p, "bring forward", "trazer para frente"),
            };
            let desc = format!("{} · {mode}", l.target);
            let (run, edit, del) = (l.id.clone(), l.clone(), l.id.clone());
            let control = h_flex()
                .gap_1()
                .items_center()
                .child(keys)
                .child(
                    Button::new(sid("l-run", &l.id))
                        .ghost()
                        .small()
                        .icon(Lucide::Play)
                        .accessibility_label(tr(p, "Try it", "Testar"))
                        .tooltip(tr(p, "Try it", "Testar"))
                        .on_click(move |_, _, cx| {
                            let _ = app::run_action(&format!("launch:{run}"), cx);
                        }),
                )
                .child(
                    Button::new(sid("l-edit", &l.id))
                        .ghost()
                        .small()
                        .icon(Lucide::Pencil)
                        .accessibility_label(tr(p, "Edit", "Editar"))
                        .tooltip(tr(p, "Edit", "Editar"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.edit_launcher(Some(edit.clone()), window, cx)
                        })),
                )
                .child(
                    Button::new(sid("l-del", &l.id))
                        .ghost()
                        .small()
                        .icon(Lucide::Trash)
                        .accessibility_label(tr(p, "Delete", "Apagar"))
                        .tooltip(tr(p, "Delete", "Apagar"))
                        .on_click(move |_, _, cx| app::delete_launcher(&del, cx)),
                );
            list = list.child(fact(&l.name, &desc, control, narrow, cx));
        }
        out.child(list)
    }

    fn edit_launcher(&mut self, l: Option<Launcher>, window: &mut Window, cx: &mut Context<Self>) {
        let l = l.unwrap_or_else(|| Launcher {
            mode: "focus".into(),
            ..Default::default()
        });
        let values = [
            (&self.l_name, l.name.clone()),
            (&self.l_target, l.target.clone()),
            (&self.l_args, l.args.clone()),
            (&self.l_start, l.start_in.clone()),
            (&self.app_filter, String::new()),
        ];
        for (input, v) in values {
            input.update(cx, |s, cx| s.set_value(v, window, cx));
        }
        self.launcher = Some(l);
        cx.defer(app::refresh_apps);
        cx.notify();
    }

    fn save_launcher(&mut self, then_record: bool, cx: &mut Context<Self>) {
        let p = pt(cx);
        let Some(mut l) = self.launcher.clone() else {
            return;
        };
        l.name = self.l_name.read(cx).value().trim().to_string();
        l.target = self
            .l_target
            .read(cx)
            .value()
            .trim()
            .trim_matches('"')
            .to_string();
        l.args = self.l_args.read(cx).value().trim().to_string();
        l.start_in = self
            .l_start
            .read(cx)
            .value()
            .trim()
            .trim_matches('"')
            .to_string();
        if l.target.is_empty() {
            self.say(
                tr(
                    p,
                    "Choose what to open first.",
                    "Escolha primeiro o que abrir.",
                ),
                Tone::Danger,
                cx,
            );
            return;
        }
        if l.name.is_empty() {
            l.name = l
                .target
                .rsplit(['\\', '/'])
                .next()
                .unwrap_or(&l.target)
                .trim_end_matches(".exe")
                .to_string();
        }
        let id = app::save_launcher(l, cx);
        self.launcher = None;
        if then_record {
            self.record(format!("launch:{id}"), cx);
        } else {
            self.say(tr(p, "Saved.", "Salvo."), Tone::Success, cx);
        }
    }

    fn launcher_editor(
        &mut self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let _ = window;
        let p = pt(cx);
        let t = cx.theme().clone();
        let q = self.app_filter.read(cx).value().trim().to_string();
        let k = cx.global::<Keywright>();
        let loading = k.apps.is_empty();
        let matches: Vec<(String, String)> = if q.is_empty() {
            Vec::new()
        } else {
            keywright_core::fuzzy::rank(&q, &k.apps, |a| a.name.as_str())
                .into_iter()
                .take(8)
                .map(|i| (k.apps[i].name.clone(), k.apps[i].target.clone()))
                .collect()
        };
        let mode = self
            .launcher
            .as_ref()
            .map(|l| l.mode.clone())
            .unwrap_or_default();
        let modes = widgets::options(
            p,
            &[
                (
                    "focus",
                    "Bring forward (or open)",
                    "Trazer para frente (ou abrir)",
                ),
                ("toggle", "Show or hide", "Mostrar ou esconder"),
                ("launch", "Always open a new one", "Sempre abrir um novo"),
            ],
        );
        let view = cx.weak_entity();
        let mut picks = v_flex().gap_0p5();
        for (i, (name, target)) in matches.into_iter().enumerate() {
            picks = picks.child(
                h_flex()
                    .id(("pick", i))
                    .px_2()
                    .py_1()
                    .gap_2()
                    .rounded(crate::ui::theme::look(cx).small_radius())
                    .cursor_pointer()
                    .hover(|d| d.bg(t.secondary_hover))
                    .child(crate::ui::widgets::muted("↳", cx))
                    .child(div().text_sm().child(name.clone()))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.l_name
                            .update(cx, |s, cx| s.set_value(name.clone(), window, cx));
                        this.l_target
                            .update(cx, |s, cx| s.set_value(target.clone(), window, cx));
                        this.app_filter
                            .update(cx, |s, cx| s.set_value("", window, cx));
                        cx.notify();
                    })),
            );
        }
        let field = |label: &str, input: &Entity<InputState>| {
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(t.muted_foreground)
                        .child(label.to_string()),
                )
                .child(Input::new(input).small())
        };
        card(cx).p_4().gap_3().child(
            v_flex()
                .gap_3()
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(tr(
                    p,
                    "App shortcut",
                    "Atalho de app",
                )))
                .child(
                    v_flex()
                        .gap_1()
                        .child(div().text_xs().text_color(t.muted_foreground).child(tr(
                            p,
                            "Pick an installed app…",
                            "Escolha um app instalado…",
                        )))
                        .child(Input::new(&self.app_filter).small().cleanable(true))
                        .when(loading, |d| {
                            d.child(widgets::muted(
                                tr(p, "Reading the Start menu…", "Lendo o menu Iniciar…"),
                                cx,
                            ))
                        })
                        .child(picks),
                )
                .child(field(
                    tr(p, "…or type what to open", "…ou digite o que abrir"),
                    &self.l_target,
                ))
                .child(
                    h_flex().child(
                        Button::new("l-browse")
                            .ghost()
                            .small()
                            .icon(Lucide::FolderOpen)
                            .label(tr(p, "Browse for a file…", "Procurar um arquivo…"))
                            .on_click(cx.listener(|_, _, window, cx| {
                                let rx = cx.prompt_for_paths(PathPromptOptions {
                                    files: true,
                                    directories: false,
                                    multiple: false,
                                    prompt: None,
                                });
                                cx.spawn_in(window, async move |this, cx| {
                                    if let Ok(Ok(Some(paths))) = rx.await
                                        && let Some(path) = paths.first().cloned()
                                    {
                                        let _ = this.update_in(cx, |this, window, cx| {
                                            let target = path.display().to_string();
                                            this.l_target.update(cx, |i, cx| {
                                                i.set_value(target, window, cx)
                                            });
                                            if this.l_name.read(cx).value().trim().is_empty() {
                                                let stem = path
                                                    .file_stem()
                                                    .map(|s| s.to_string_lossy().to_string())
                                                    .unwrap_or_default();
                                                this.l_name.update(cx, |i, cx| {
                                                    i.set_value(stem, window, cx)
                                                });
                                            }
                                        });
                                    }
                                })
                                .detach();
                            })),
                    ),
                )
                .child(field(tr(p, "Name", "Nome"), &self.l_name))
                .child(
                    div()
                        .flex()
                        .when(narrow, |d| d.flex_col())
                        .gap_3()
                        .child(
                            div()
                                .flex_1()
                                .child(field(tr(p, "Arguments", "Argumentos"), &self.l_args)),
                        )
                        .child(
                            div()
                                .flex_1()
                                .child(field(tr(p, "Start in", "Iniciar em"), &self.l_start)),
                        ),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .items_center()
                        .child(div().text_sm().child(tr(
                            p,
                            "When it is already open",
                            "Quando já está aberto",
                        )))
                        .child(widgets::choice("l-mode", modes, &mode, move |v, cx| {
                            let _ = view.update(cx, |this, cx| {
                                if let Some(l) = &mut this.launcher {
                                    l.mode = v;
                                }
                                cx.notify();
                            });
                        })),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            Button::new("l-save-rec")
                                .primary()
                                .small()
                                .icon(Lucide::Keyboard)
                                .label(tr(p, "Save and set shortcut", "Salvar e definir atalho"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.save_launcher(true, cx)),
                                ),
                        )
                        .child(
                            Button::new("l-save")
                                .outline()
                                .small()
                                .label(tr(p, "Save", "Salvar"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.save_launcher(false, cx)),
                                ),
                        )
                        .child(
                            Button::new("l-cancel")
                                .ghost()
                                .small()
                                .label(tr(p, "Cancel", "Cancelar"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.launcher = None;
                                    cx.notify();
                                })),
                        ),
                ),
        )
    }

    pub(super) fn snippets(
        &mut self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let t = cx.theme().clone();
        let q = self.snip_filter.read(cx).value().trim().to_lowercase();
        let k = cx.global::<Keywright>();
        let on = k.settings.expansion.enabled;
        let total = k.snippets.len();
        let mut list: Vec<Snippet> = k
            .snippets
            .iter()
            .filter(|s| {
                q.is_empty()
                    || s.trigger.to_lowercase().contains(&q)
                    || s.replace.to_lowercase().contains(&q)
                    || s.label.as_deref().unwrap_or("").to_lowercase().contains(&q)
                    || s.group.to_lowercase().contains(&q)
            })
            .cloned()
            .collect();
        list.sort_by(|a, b| {
            (a.group.to_lowercase(), a.trigger.to_lowercase())
                .cmp(&(b.group.to_lowercase(), b.trigger.to_lowercase()))
        });
        let shown = list.len().min(300);
        let ignore = self.lists[2].clone();
        let date_opts = vec![
            ("dd/mm/yyyy".to_string(), "31/12/2025".to_string()),
            ("dd.mm.yyyy".to_string(), "31.12.2025".to_string()),
            ("yyyy-mm-dd".to_string(), "2025-12-31".to_string()),
            ("mm/dd/yyyy".to_string(), "12/31/2025".to_string()),
        ];
        let mut out = v_flex()
            .gap_5()
            .child(
                card(cx)
                    .child(row(
                        tr(p, "Expand snippets", "Expandir snippets"),
                        tr(
                            p,
                            "Type a trigger in any app and it is replaced as you type; Backspace right after undoes it. The text can hold {{date}}, {{time}}, {{clipboard}} and {{cursor}} (where the caret ends up). Never active inside Keywright's own windows.",
                            "Digite um gatilho em qualquer app e ele é trocado na hora; Backspace logo depois desfaz. O texto pode ter {{date}}, {{time}}, {{clipboard}} e {{cursor}} (onde o cursor termina). Nunca ativo nas janelas do próprio Keywright.",
                        ),
                        widgets::switch("x-on", on, |v, cx| app::update_settings(cx, |s| s.expansion.enabled = v)),
                        narrow,
                        cx,
                    ))
                    .when(on, |c| {
                        c.child(row(
                            tr(p, "Backspace undoes", "Backspace desfaz"),
                            tr(p, "Backspace right after an expansion brings the trigger back.", "Backspace logo após uma expansão traz o gatilho de volta."),
                            widgets::switch("x-undo", st(cx).expansion.undo_with_backspace, |v, cx| {
                                app::update_settings(cx, |s| s.expansion.undo_with_backspace = v)
                            }),
                            narrow,
                            cx,
                        ))
                        .child(row(
                            tr(p, "Date format", "Formato da data"),
                            tr(p, "Used by {{date}}.", "Usado por {{date}}."),
                            widgets::choice("x-date", date_opts, &st(cx).expansion.date_format.clone(), |v, cx| {
                                app::update_settings(cx, |s| s.expansion.date_format = v)
                            }),
                            narrow,
                            cx,
                        ))
                    }),
            );
        if self.snip_edit.is_some() {
            out = out.child(self.snippet_editor(narrow, window, cx));
        }
        let mut items = card(cx);
        if list.is_empty() {
            items = items.child(div().p_3().child(widgets::muted(
                if total == 0 {
                    tr(p, "No snippets yet.", "Nenhum snippet ainda.")
                } else {
                    tr(p, "No snippet matches.", "Nenhum snippet encontrado.")
                },
                cx,
            )));
        }
        let mut last_group: Option<String> = None;
        for s in list.into_iter().take(shown) {
            if !s.group.is_empty() && last_group.as_deref() != Some(s.group.as_str()) {
                last_group = Some(s.group.clone());
                items = items.child(
                    div()
                        .px_4()
                        .pt_3()
                        .pb_1()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.muted_foreground)
                        .child(s.group.to_uppercase()),
                );
            }
            let preview: String = s
                .label
                .clone()
                .filter(|l| !l.is_empty())
                .unwrap_or_else(|| {
                    s.replace
                        .lines()
                        .next()
                        .unwrap_or("")
                        .chars()
                        .take(90)
                        .collect()
                });
            let (tg, tg2) = (s.trigger.clone(), s.trigger.clone());
            let control = h_flex()
                .gap_1()
                .items_center()
                .child(
                    widgets::switch(sid("x-en", &s.trigger), s.enabled, move |v, cx| {
                        let tg = tg.clone();
                        app::update_snippets(cx, move |list| {
                            if let Some(x) = list.iter_mut().find(|x| x.trigger == tg) {
                                x.enabled = v;
                            }
                        })
                    })
                    .accessibility_label(if p {
                        format!("Ativar {}", s.trigger)
                    } else {
                        format!("Enable {}", s.trigger)
                    }),
                )
                .child(
                    Button::new(sid("x-edit", &s.trigger))
                        .ghost()
                        .small()
                        .icon(Lucide::Pencil)
                        .accessibility_label(tr(p, "Edit", "Editar"))
                        .tooltip(tr(p, "Edit", "Editar"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.edit_snippet(Some(tg2.clone()), window, cx)
                        })),
                );
            let title = h_flex()
                .gap_2()
                .items_center()
                .child(
                    div()
                        .px_1p5()
                        .rounded(px(4.))
                        .bg(t.secondary)
                        .text_sm()
                        .font_family("Consolas")
                        .child(s.trigger.clone()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_sm()
                        .text_color(t.muted_foreground)
                        .truncate()
                        .child(preview),
                );
            items = items.child(
                div()
                    .w_full()
                    .px_4()
                    .py_2()
                    .border_b_1()
                    .border_color(t.border.opacity(0.6))
                    .flex()
                    .when(narrow, |d| d.flex_col().gap_2())
                    .when(!narrow, |d| d.flex_row().items_center().gap_3())
                    .child(div().flex_1().min_w_0().child(title))
                    .child(control),
            );
        }
        if shown < total && !q.is_empty() || shown == 300 {
            items = items.child(div().p_3().child(widgets::muted(
                tr(
                    p,
                    "Showing the first 300; type in the filter to find others.",
                    "Mostrando os 300 primeiros; use o filtro para achar outros.",
                ),
                cx,
            )));
        }
        out.child(
            v_flex()
                .gap_2()
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(div().flex_1().min_w(px(180.)).child(Input::new(&self.snip_filter).small().cleanable(true)))
                        .child(
                            Button::new("x-new")
                                .primary()
                                .small()
                                .icon(Lucide::Plus)
                                .label(tr(p, "New snippet", "Novo snippet"))
                                .on_click(cx.listener(|this, _, window, cx| this.edit_snippet(None, window, cx))),
                        )
                        .child(
                            Button::new("x-import")
                                .outline()
                                .small()
                                .icon(Lucide::Download)
                                .label(tr(p, "Import from Espanso…", "Importar do Espanso…"))
                                .on_click(cx.listener(|this, _, _, cx| this.import_espanso(cx))),
                        )
                        .child(
                            Button::new("x-file")
                                .ghost()
                                .small()
                                .icon(Lucide::FileText)
                                .label(tr(p, "Open snippets.toml", "Abrir snippets.toml"))
                                .on_click(|_, _, cx| {
                                    let _ = app::run_action("snippets.open", cx);
                                }),
                        ),
                )
                .child(widgets::muted(
                    keywright_core::text::count(total, "snippet", "snippets"),
                    cx,
                ))
                .child(items),
        )
        .child(
            v_flex()
                .gap_2()
                .child(group(
                    tr(p, "Apps without snippets", "Apps sem snippets"),
                    Some(tr(
                        p,
                        "Triggers are not replaced in these apps (games, terminals, remote desktops…).",
                        "Os gatilhos não são trocados nestes apps (jogos, terminais, área de trabalho remota…).",
                    )),
                    cx,
                ))
                .child(card(cx).p_3().child(ignore)),
        )
    }

    fn edit_snippet(
        &mut self,
        trigger: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let s = trigger
            .as_ref()
            .and_then(|t| {
                cx.global::<Keywright>()
                    .snippets
                    .iter()
                    .find(|s| &s.trigger == t)
                    .cloned()
            })
            .unwrap_or_else(|| Snippet {
                word: true,
                ..Snippet::new("", "")
            });
        let values = [
            (&self.snip_trigger, s.trigger.clone()),
            (&self.snip_label, s.label.clone().unwrap_or_default()),
            (&self.snip_group, s.group.clone()),
            (&self.snip_apps, s.apps.join(", ")),
        ];
        for (input, v) in values {
            input.update(cx, |i, cx| i.set_value(v, window, cx));
        }
        let replace = s.replace.clone();
        self.snip_replace
            .update(cx, |i, cx| i.set_value(replace, window, cx));
        self.snip_word = s.word;
        self.snip_case = s.case;
        self.snip_edit = Some(trigger.unwrap_or_default());
        self.scroll_top();
        cx.notify();
    }

    fn save_snippet(&mut self, cx: &mut Context<Self>) {
        let p = pt(cx);
        let Some(orig) = self.snip_edit.clone() else {
            return;
        };
        let trigger = self.snip_trigger.read(cx).value().trim().to_string();
        let replace = self.snip_replace.read(cx).value().to_string();
        if !snippets::usable(&trigger) || trigger.contains(char::is_whitespace) {
            self.say(
                tr(
                    p,
                    "The trigger needs 2 to 48 characters and no spaces.",
                    "O gatilho precisa ter de 2 a 48 caracteres, sem espaços.",
                ),
                Tone::Danger,
                cx,
            );
            return;
        }
        if replace.is_empty() {
            self.say(
                tr(
                    p,
                    "Write the text that replaces the trigger.",
                    "Escreva o texto que substitui o gatilho.",
                ),
                Tone::Danger,
                cx,
            );
            return;
        }
        let taken = cx
            .global::<Keywright>()
            .snippets
            .iter()
            .any(|s| s.trigger == trigger && s.trigger != orig);
        if taken {
            self.say(
                tr(
                    p,
                    "Another snippet already uses this trigger.",
                    "Outro snippet já usa esse gatilho.",
                ),
                Tone::Danger,
                cx,
            );
            return;
        }
        let label = self.snip_label.read(cx).value().trim().to_string();
        let new = Snippet {
            trigger: trigger.clone(),
            replace,
            word: self.snip_word,
            label: (!label.is_empty()).then_some(label),
            case: self.snip_case,
            apps: exe_names(&self.snip_apps.read(cx).value()),
            group: self.snip_group.read(cx).value().trim().to_string(),
            enabled: true,
        };
        app::update_snippets(cx, move |list| {
            match list
                .iter_mut()
                .find(|s| !orig.is_empty() && s.trigger == orig)
            {
                Some(s) => {
                    let enabled = s.enabled;
                    *s = new;
                    s.enabled = enabled;
                }
                None => list.push(new),
            }
        });
        self.snip_edit = None;
        self.say(
            if p {
                format!("Snippet {trigger} salvo.")
            } else {
                format!("Snippet {trigger} saved.")
            },
            Tone::Success,
            cx,
        );
    }

    fn snippet_editor(&mut self, narrow: bool, _: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let t = cx.theme().clone();
        let editing = self.snip_edit.clone().unwrap_or_default();
        let is_new = editing.is_empty();
        let confirm = self.confirm.as_deref() == Some("snip-del");
        let label = |s: &str| {
            div()
                .text_xs()
                .text_color(t.muted_foreground)
                .child(s.to_string())
        };
        card(cx).p_4().child(
            v_flex()
                .gap_3()
                .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(if is_new {
                    tr(p, "New snippet", "Novo snippet").to_string()
                } else {
                    format!("{} {editing}", tr(p, "Edit", "Editar"))
                }))
                .child(
                    div()
                        .flex()
                        .when(narrow, |d| d.flex_col())
                        .gap_3()
                        .child(
                            v_flex()
                                .flex_1()
                                .gap_1()
                                .child(label(tr(p, "Trigger", "Gatilho")))
                                .child(Input::new(&self.snip_trigger).small()),
                        )
                        .child(
                            v_flex()
                                .flex_1()
                                .gap_1()
                                .child(label(tr(p, "Folder", "Pasta")))
                                .child(Input::new(&self.snip_group).small()),
                        ),
                )
                .child(
                    v_flex()
                        .gap_1()
                        .child(label(tr(p, "Replace with", "Substituir por")))
                        .child(Textarea::new(&self.snip_replace)),
                )
                .child(
                    h_flex()
                        .gap_1()
                        .flex_wrap()
                        .children(["{{date}}", "{{time}}", "{{clipboard}}", "{{cursor}}"].into_iter().map(|v| {
                            Button::new(sid("x-var", v))
                                .ghost()
                                .small()
                                .label(v)
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let cur = this.snip_replace.read(cx).value().to_string();
                                    this.snip_replace.update(cx, |s, cx| s.set_value(format!("{cur}{v}"), window, cx));
                                }))
                        })),
                )
                .child(
                    v_flex()
                        .gap_1()
                        .child(label(tr(p, "Description", "Descrição")))
                        .child(Input::new(&self.snip_label).small()),
                )
                .child(
                    v_flex()
                        .gap_1()
                        .child(label(tr(p, "Only in these apps (empty = everywhere)", "Só nestes apps (vazio = em todo lugar)")))
                        .child(Input::new(&self.snip_apps).small()),
                )
                .child(
                    h_flex()
                        .gap_4()
                        .flex_wrap()
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(widgets::switch("x-word", self.snip_word, {
                                    let view = cx.weak_entity();
                                    move |v, cx| {
                                        let _ = view.update(cx, |this, cx| {
                                            this.snip_word = v;
                                            cx.notify();
                                        });
                                    }
                                }).accessibility_label(tr(p, "Whole word only", "Só palavra inteira")))
                                .child(div().text_sm().child(tr(p, "Whole word only", "Só palavra inteira"))),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(widgets::switch("x-case", self.snip_case, {
                                    let view = cx.weak_entity();
                                    move |v, cx| {
                                        let _ = view.update(cx, |this, cx| {
                                            this.snip_case = v;
                                            cx.notify();
                                        });
                                    }
                                }).accessibility_label(tr(p, "Follow the trigger's case", "Seguir maiúsculas do gatilho")))
                                .child(div().text_sm().child(tr(p, "Follow the trigger's case", "Seguir maiúsculas do gatilho"))),
                        ),
                )
                .child(widgets::muted(
                    tr(
                        p,
                        "\"Whole word\" only expands when the trigger starts a word. \"Follow case\": :br → best regards, :Br → Best regards, :BR → BEST REGARDS.",
                        "\"Palavra inteira\" só expande quando o gatilho começa uma palavra. \"Seguir maiúsculas\": :br → abraços, :Br → Abraços, :BR → ABRAÇOS.",
                    ),
                    cx,
                ))
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            Button::new("x-save")
                                .primary()
                                .small()
                                .icon(Lucide::Save)
                                .label(tr(p, "Save", "Salvar"))
                                .on_click(cx.listener(|this, _, _, cx| this.save_snippet(cx))),
                        )
                        .child(
                            Button::new("x-cancel")
                                .ghost()
                                .small()
                                .label(tr(p, "Cancel", "Cancelar"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.snip_edit = None;
                                    cx.notify();
                                })),
                        )
                        .when(!is_new, |d| {
                            d.child(
                                Button::new("x-del")
                                    .when(confirm, |b| b.danger())
                                    .when(!confirm, |b| b.ghost())
                                    .small()
                                    .icon(Lucide::Trash)
                                    .label(if confirm {
                                        tr(p, "Click again to delete", "Clique de novo para apagar")
                                    } else {
                                        tr(p, "Delete", "Apagar")
                                    })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        if this.confirm.as_deref() == Some("snip-del") {
                                            this.confirm = None;
                                            let tg = editing.clone();
                                            app::update_snippets(cx, move |list| list.retain(|s| s.trigger != tg));
                                            this.snip_edit = None;
                                            let p = pt(cx);
                                            this.say(tr(p, "Snippet deleted.", "Snippet apagado."), Tone::Success, cx);
                                        } else {
                                            this.confirm = Some("snip-del".into());
                                            cx.notify();
                                        }
                                    })),
                            )
                        }),
                ),
        )
    }

    pub(super) fn macros(
        &mut self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let rec_keys = k
            .keys_label_for("macro.record_toggle")
            .unwrap_or_else(|| tr(p, "the record shortcut", "o atalho de gravar").into());
        let recording = k.recording;
        let playing = k.playing;
        let on = k.settings.macros.enabled;
        let summary: Vec<(String, usize, u64, f32, u32)> = k
            .macros
            .macros
            .iter()
            .map(|m| {
                (
                    m.name.clone(),
                    m.steps.len(),
                    keywright_core::macros::duration_ms(m),
                    m.speed,
                    m.repeat,
                )
            })
            .collect();
        let speeds = speed_options();
        let intro = if p {
            format!(
                "Pressione {rec_keys} para começar a gravar e de novo para parar. Uma pílula vermelha aparece durante a gravação; nada é gravado fora de uma gravação iniciada por você."
            )
        } else {
            format!(
                "Press {rec_keys} to start recording and again to stop. A red pill shows while recording; nothing is recorded outside a recording you start."
            )
        };
        let mut out = v_flex()
            .gap_5()
            .child(widgets::note(&intro, Tone::Info, cx))
            .child(
                card(cx)
                    .child(row(
                        tr(p, "Macros", "Macros"),
                        tr(p, "Record and replay keys and clicks. Off: Hyper + R does nothing and no macro plays.", "Gravar e repetir teclas e cliques. Desligado: Hyper + R não faz nada e nenhuma macro toca."),
                        widgets::switch("m-on", on, |v, cx| {
                            app::update_settings(cx, |s| s.macros.enabled = v)
                        }),
                        narrow,
                        cx,
                    ))
                    .when(on, |c| {
                        c.child(row(
                            tr(p, "Longest recording", "Gravação mais longa"),
                            tr(
                                p,
                                "A recording stops by itself after this time.",
                                "A gravação para sozinha depois desse tempo.",
                            ),
                            widgets::stepper(
                                "m-max",
                                i64::from(st(cx).macros.max_seconds),
                                (5, 3600, 30),
                                " s",
                                |v, cx| {
                                    app::update_settings(cx, |s| s.macros.max_seconds = v as u32)
                                },
                                window,
                                cx,
                            ),
                            narrow,
                            cx,
                        ))
                        .child(row(
                            tr(p, "Record mouse movement", "Gravar movimento do mouse"),
                            tr(
                                p,
                                "Off: only clicks are recorded, at their positions.",
                                "Desligado: só os cliques são gravados, nas posições deles.",
                            ),
                            widgets::switch("m-moves", st(cx).macros.record_moves, |v, cx| {
                                app::update_settings(cx, |s| s.macros.record_moves = v)
                            }),
                            narrow,
                            cx,
                        ))
                        .child(row(
                            tr(p, "Speed of new macros", "Velocidade de macros novas"),
                            tr(
                                p,
                                "How fast a new recording plays back. Each macro can change it later.",
                                "Com que rapidez uma gravação nova é tocada. Cada macro pode mudar depois.",
                            ),
                            widgets::choice(
                                "m-speed",
                                speeds.clone(),
                                &speed_key(st(cx).macros.speed),
                                |v, cx| {
                                    let v: f32 = v.parse().unwrap_or(1.0);
                                    app::update_settings(cx, |s| s.macros.speed = v)
                                },
                            ),
                            narrow,
                            cx,
                        ))
                    }),
            )
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        Button::new("m-rec")
                            .when(recording, |b| b.danger())
                            .when(!recording, |b| b.primary())
                            .small()
                            .icon(if recording {
                                Lucide::Square
                            } else {
                                Lucide::Circle
                            })
                            .label(if recording {
                                tr(p, "Stop recording", "Parar gravação")
                            } else {
                                tr(p, "Record a new macro", "Gravar nova macro")
                            })
                            .disabled(!on)
                            .on_click(|_, _, cx| {
                                let _ = app::run_action("macro.record_toggle", cx);
                            }),
                    )
                    .when(playing, |d| {
                        d.child(
                            Button::new("m-stop")
                                .outline()
                                .small()
                                .icon(Lucide::Square)
                                .label(tr(p, "Stop playback", "Parar reprodução"))
                                .on_click(|_, _, cx| {
                                    let _ = app::run_action("macro.stop", cx);
                                }),
                        )
                    }),
            );
        if let Some(name) = self.mac_sel.clone()
            && cx.global::<Keywright>().macros.get(&name).is_some()
        {
            out = out.child(self.macro_editor(&name, narrow, window, cx));
        }
        let mut list = card(cx);
        if summary.is_empty() {
            list = list.child(div().p_3().child(widgets::muted(
                tr(p, "No macros yet.", "Nenhuma macro ainda."),
                cx,
            )));
        }
        for (name, steps, ms, speed, repeat) in summary {
            let desc = if p {
                format!(
                    "{steps} passos · {:.1} s · velocidade ×{speed} · repete {repeat}×",
                    ms as f64 / 1000.0
                )
            } else {
                format!(
                    "{steps} steps · {:.1} s · speed ×{speed} · repeats {repeat}×",
                    ms as f64 / 1000.0
                )
            };
            let keys = self.keys_control(&format!("macro.play:{name}"), cx);
            let (play, edit, del) = (name.clone(), name.clone(), name.clone());
            let control = h_flex()
                .gap_1()
                .items_center()
                .child(keys)
                .child(
                    Button::new(sid("m-play", &name))
                        .ghost()
                        .small()
                        .icon(Lucide::Play)
                        .accessibility_label(tr(p, "Play", "Tocar"))
                        .tooltip(tr(p, "Play", "Tocar"))
                        .on_click(move |_, _, cx| {
                            let _ = app::play_macro(&play, cx);
                        }),
                )
                .child(
                    Button::new(sid("m-edit", &name))
                        .ghost()
                        .small()
                        .icon(Lucide::Pencil)
                        .accessibility_label(tr(p, "Edit", "Editar"))
                        .tooltip(tr(p, "Edit", "Editar"))
                        .on_click(cx.listener(move |this, _, window, cx| {
                            this.mac_sel = Some(edit.clone());
                            this.mac_at = None;
                            let n = edit.clone();
                            this.mac_name.update(cx, |s, cx| s.set_value(n, window, cx));
                            this.scroll_top();
                            cx.notify();
                        })),
                )
                .child(
                    Button::new(sid("m-del", &name))
                        .ghost()
                        .small()
                        .icon(Lucide::Trash)
                        .accessibility_label(tr(p, "Delete", "Apagar"))
                        .tooltip(tr(p, "Delete", "Apagar"))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let key = format!("mdel-{del}");
                            if this.confirm.as_deref() == Some(key.as_str()) {
                                this.confirm = None;
                                if this.mac_sel.as_deref() == Some(del.as_str()) {
                                    this.mac_sel = None;
                                }
                                app::delete_macro(&del, cx);
                                let p = pt(cx);
                                this.say(
                                    tr(p, "Macro deleted.", "Macro apagada."),
                                    Tone::Success,
                                    cx,
                                );
                            } else {
                                this.confirm = Some(key);
                                let p = pt(cx);
                                this.say(
                                    tr(
                                        p,
                                        "Click the trash again to delete the macro.",
                                        "Clique na lixeira de novo para apagar a macro.",
                                    ),
                                    Tone::Warning,
                                    cx,
                                );
                            }
                        })),
                );
            list = list.child(fact(&name, &desc, control, narrow, cx));
        }
        out.child(list)
    }

    fn macro_editor(
        &mut self,
        name: &str,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let t = cx.theme().clone();
        let lang = if p { Lang::Pt } else { Lang::En };
        let Some(m) = cx.global::<Keywright>().macros.get(name).cloned() else {
            return div();
        };
        let n = name.to_string();
        let speeds = speed_options();
        let mut steps = v_flex();
        for (i, s) in m.steps.iter().enumerate().take(400) {
            let n2 = n.clone();
            steps = steps.child(
                h_flex()
                    .px_3()
                    .py_1()
                    .gap_2()
                    .items_center()
                    .border_b_1()
                    .border_color(t.border.opacity(0.4))
                    .child(
                        div()
                            .w(px(36.))
                            .text_xs()
                            .text_color(t.muted_foreground)
                            .child(format!("{}", i + 1)),
                    )
                    .child(
                        div()
                            .w(px(70.))
                            .text_xs()
                            .text_color(t.muted_foreground)
                            .child(format!("+{} ms", s.delay_ms)),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_sm()
                            .truncate()
                            .child(step_text(&s.action, lang)),
                    )
                    .child(
                        Button::new(("m-step-at", i))
                            .when(self.mac_at == Some(i + 1), |b| b.primary())
                            .when(self.mac_at != Some(i + 1), |b| b.ghost())
                            .xsmall()
                            .icon(Lucide::Plus)
                            .accessibility_label(tr(
                                p,
                                "Add after this step",
                                "Adicionar depois deste passo",
                            ))
                            .tooltip(tr(p, "Add after this step", "Adicionar depois deste passo"))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let here = Some(i + 1);
                                this.mac_at = if this.mac_at == here { None } else { here };
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new(("m-step-del", i))
                            .ghost()
                            .xsmall()
                            .icon(Lucide::Close)
                            .accessibility_label(tr(p, "Delete step", "Apagar passo"))
                            .on_click(move |_, _, cx| {
                                app::update_macro(&n2, cx, |m| {
                                    if i < m.steps.len() {
                                        m.steps.remove(i);
                                    }
                                })
                            }),
                    ),
            );
        }
        if m.steps.len() > 400 {
            steps = steps.child(div().p_2().child(widgets::muted(
                format!(
                    "… {} {}",
                    tr(p, "and more:", "e mais:"),
                    m.steps.len() - 400
                ),
                cx,
            )));
        }
        let action_opts: Vec<(String, String)> = ACTIONS
            .iter()
            .filter(|a| !a.id.starts_with("macro."))
            .map(|a| {
                (
                    a.id.to_string(),
                    format!("{} — {}", a.group.label(lang), a.label(lang)),
                )
            })
            .collect();
        let (n_speed, n_rep, n_moves, n_waits, n_text, n_run) = (
            n.clone(),
            n.clone(),
            n.clone(),
            n.clone(),
            n.clone(),
            n.clone(),
        );
        let label = |s: &str| {
            div()
                .text_xs()
                .text_color(t.muted_foreground)
                .child(s.to_string())
        };
        let view = cx.weak_entity();
        card(cx).p_4().child(
            v_flex()
                .gap_3()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(format!("{} {name}", tr(p, "Edit", "Editar"))),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.))
                                .child(Input::new(&self.mac_name).small()),
                        )
                        .child(
                            Button::new("m-rename")
                                .outline()
                                .small()
                                .label(tr(p, "Rename", "Renomear"))
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    let new = this.mac_name.read(cx).value().trim().to_string();
                                    let old = this.mac_sel.clone().unwrap_or_default();
                                    let p = pt(cx);
                                    if new == old {
                                        return;
                                    }
                                    if app::rename_macro(&old, &new, cx) {
                                        this.mac_sel = Some(new);
                                        this.say(
                                            tr(p, "Renamed.", "Renomeada."),
                                            Tone::Success,
                                            cx,
                                        );
                                    } else {
                                        this.say(
                                            tr(
                                                p,
                                                "That name is empty or already used.",
                                                "Esse nome está vazio ou já existe.",
                                            ),
                                            Tone::Danger,
                                            cx,
                                        );
                                    }
                                })),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .when(narrow, |d| d.flex_col())
                        .gap_4()
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(div().text_sm().child(tr(p, "Speed", "Velocidade")))
                                .child(widgets::choice(
                                    "m-ed-speed",
                                    speeds,
                                    &speed_key(m.speed),
                                    move |v, cx| {
                                        let v: f32 = v.parse().unwrap_or(1.0);
                                        app::update_macro(&n_speed, cx, |m| m.speed = v)
                                    },
                                )),
                        )
                        .child(
                            h_flex()
                                .gap_2()
                                .items_center()
                                .child(div().text_sm().child(tr(p, "Repeat", "Repetir")))
                                .child(widgets::stepper(
                                    "m-ed-rep",
                                    i64::from(m.repeat),
                                    (1, 999, 1),
                                    "×",
                                    move |v, cx| {
                                        app::update_macro(&n_rep, cx, |m| m.repeat = v as u32)
                                    },
                                    window,
                                    cx,
                                )),
                        ),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            Button::new("m-nomoves")
                                .ghost()
                                .small()
                                .icon(Lucide::Mouse)
                                .label(tr(p, "Remove mouse movement", "Tirar movimento do mouse"))
                                .on_click(move |_, _, cx| {
                                    app::update_macro(&n_moves, cx, |m| {
                                        m.steps.retain(|s| !matches!(s.action, Action::Move { .. }))
                                    })
                                }),
                        )
                        .child(
                            Button::new("m-nowaits")
                                .ghost()
                                .small()
                                .icon(Lucide::Timer)
                                .label(tr(
                                    p,
                                    "Shorten pauses to 0.5 s",
                                    "Encurtar pausas para 0,5 s",
                                ))
                                .on_click(move |_, _, cx| {
                                    app::update_macro(&n_waits, cx, |m| {
                                        for s in &mut m.steps {
                                            s.delay_ms = s.delay_ms.min(500);
                                        }
                                    })
                                }),
                        ),
                )
                .child(label(&match (self.mac_at, p) {
                    (Some(0), true) => "Adicionar um passo no começo".into(),
                    (Some(0), false) => "Add a step at the start".into(),
                    (Some(n), true) => format!("Adicionar um passo depois do passo {n}"),
                    (Some(n), false) => format!("Add a step after step {n}"),
                    (None, true) => {
                        "Adicionar um passo no fim (ou clique no + de um passo para adicionar depois dele)".into()
                    }
                    (None, false) => {
                        "Add a step at the end (or click the + of a step to add after it)".into()
                    }
                }))
                .child(
                    h_flex()
                        .gap_2()
                        .flex_wrap()
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(180.))
                                .child(Input::new(&self.mac_text).small()),
                        )
                        .child(
                            Button::new("m-add-text")
                                .outline()
                                .small()
                                .icon(Lucide::Type)
                                .label(tr(p, "Type text", "Digitar texto"))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let text = this.mac_text.read(cx).value().to_string();
                                    if text.is_empty() {
                                        return;
                                    }
                                    this.add_step(&n_text, Action::Text(text), cx);
                                    this.mac_text
                                        .update(cx, |s, cx| s.set_value("", window, cx));
                                })),
                        )
                        .child(
                            Button::new("m-add-run")
                                .outline()
                                .small()
                                .icon(Lucide::Command)
                                .label(tr(p, "Run a command", "Rodar um comando"))
                                .dropdown_caret(true)
                                .dropdown_menu(move |mut menu, _, _| {
                                    menu = menu.max_h(px(360.)).scrollable(true);
                                    for (id, label) in &action_opts {
                                        let (id, n) = (id.clone(), n_run.clone());
                                        let view = view.clone();
                                        menu =
                                            menu.item(PopupMenuItem::new(label.clone()).on_click(
                                                move |_, _, cx| {
                                                    let _ = view.update(cx, |this, cx| {
                                                        this.add_step(&n, Action::Run(id.clone()), cx);
                                                    });
                                                },
                                            ));
                                    }
                                    menu
                                }),
                        ),
                )
                .child(self.wait_row(name, window, cx))
                .child(
                    v_flex()
                        .rounded(crate::ui::theme::look(cx).small_radius())
                        .border_1()
                        .border_color(t.border.opacity(0.7))
                        .child(
                            h_flex()
                                .px_3()
                                .py_1p5()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.muted_foreground)
                                .items_center()
                                .child(div().flex_1().child(if p {
                                    format!("{} passos", m.steps.len())
                                } else {
                                    format!("{} steps", m.steps.len())
                                }))
                                .child(
                                    Button::new("m-step-first")
                                        .when(self.mac_at == Some(0), |b| b.primary())
                                        .when(self.mac_at != Some(0), |b| b.ghost())
                                        .xsmall()
                                        .icon(Lucide::Plus)
                                        .label(tr(p, "Add at the start", "Adicionar no começo"))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.mac_at =
                                                (this.mac_at != Some(0)).then_some(0);
                                            cx.notify();
                                        })),
                                ),
                        )
                        .child(steps),
                )
                .child(
                    h_flex().child(
                        Button::new("m-close")
                            .ghost()
                            .small()
                            .label(tr(p, "Close editor", "Fechar editor"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.mac_sel = None;
                                cx.notify();
                            })),
                    ),
                ),
        )
    }
}

impl SettingsView {
    /// Adds a step where the editor points, and points after it.
    fn add_step(&mut self, name: &str, action: Action, cx: &mut Context<Self>) {
        let at = self.mac_at;
        app::update_macro(name, cx, |m| {
            let i = at.unwrap_or(m.steps.len()).min(m.steps.len());
            m.steps.insert(
                i,
                Step {
                    delay_ms: 50,
                    action,
                },
            );
        });
        self.mac_at = at.map(|i| i + 1);
        cx.notify();
    }

    /// "Wait for a window": the macro goes on when it is in front.
    fn wait_row(&self, name: &str, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let view = cx.weak_entity();
        let pick = view.clone();
        let name = name.to_string();
        h_flex()
            .gap_2()
            .flex_wrap()
            .items_center()
            .child(
                div()
                    .flex_1()
                    .min_w(px(140.))
                    .child(Input::new(&self.wait_exe).small()),
            )
            .child(
                Button::new("m-wait-apps")
                    .ghost()
                    .small()
                    .icon(Lucide::AppWindow)
                    .accessibility_label(tr(p, "Pick an open app", "Escolher um app aberto"))
                    .tooltip(tr(p, "Pick an open app", "Escolher um app aberto"))
                    .dropdown_caret(true)
                    .dropdown_menu(move |mut menu, _, _| {
                        menu = menu.max_h(px(360.)).scrollable(true);
                        let mut apps = keywright_input_win::winutil::running_apps();
                        apps.retain(|x| x != "keywright.exe");
                        for exe in apps {
                            let pick = pick.clone();
                            menu = menu.item(PopupMenuItem::new(exe.clone()).on_click(
                                move |_, window, cx| {
                                    let _ = pick.update(cx, |this, cx| {
                                        let exe = exe.clone();
                                        this.wait_exe
                                            .update(cx, |s, cx| s.set_value(exe, window, cx));
                                    });
                                },
                            ));
                        }
                        menu
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(160.))
                    .child(Input::new(&self.wait_title).small()),
            )
            .child(widgets::stepper(
                "m-wait-s",
                i64::from(self.wait_secs),
                (1, 600, 5),
                " s",
                move |v, cx| {
                    let _ = view.update(cx, |this, cx| {
                        this.wait_secs = v as u32;
                        cx.notify();
                    });
                },
                window,
                cx,
            ))
            .child(
                Button::new("m-add-wait")
                    .outline()
                    .small()
                    .icon(Lucide::Timer)
                    .label(tr(p, "Wait for a window", "Esperar uma janela"))
                    .tooltip(tr(
                        p,
                        "The macro continues when this window is in front, and stops if it never comes",
                        "A macro continua quando esta janela estiver na frente, e para se ela não vier",
                    ))
                    .on_click(cx.listener(move |this, _, window, cx| {
                        let exe = exe_names(&this.wait_exe.read(cx).value())
                            .into_iter()
                            .next()
                            .unwrap_or_default();
                        let title = this.wait_title.read(cx).value().to_string();
                        let Some(w) = WaitWindow::new(&exe, &title, this.wait_secs) else {
                            let p = pt(cx);
                            this.say(
                                tr(
                                    p,
                                    "Say which program or part of the title to wait for.",
                                    "Diga qual programa ou parte do título esperar.",
                                ),
                                Tone::Warning,
                                cx,
                            );
                            return;
                        };
                        this.add_step(&name, Action::WaitWindow(w), cx);
                        for i in [&this.wait_exe, &this.wait_title] {
                            i.update(cx, |s, cx| s.set_value("", window, cx));
                        }
                    })),
            )
    }

    /// Imports Espanso snippets: the user's Espanso folder when it exists,
    /// otherwise a file or folder they choose.
    fn import_espanso(&mut self, cx: &mut Context<Self>) {
        if let Some(dir) = app::espanso_dir() {
            let p = pt(cx);
            match app::import_espanso(&dir, cx) {
                Ok((a, s)) => self.say(
                    if p {
                        format!("Espanso ({}): {a} importados, {s} ignorados (formulários, scripts e regex não são importados).", dir.display())
                    } else {
                        format!("Espanso ({}): {a} imported, {s} skipped (forms, scripts and regex are not imported).", dir.display())
                    },
                    Tone::Success,
                    cx,
                ),
                Err(e) => self.say(e, Tone::Danger, cx),
            }
            return;
        }
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: true,
            multiple: false,
            prompt: None,
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = rx.await
                && let Some(path) = paths.first().cloned()
            {
                let _ = this.update(cx, |this, cx| {
                    let p = pt(cx);
                    match app::import_espanso(&path, cx) {
                        Ok((a, s)) => this.say(
                            if p {
                                format!("{a} importados, {s} ignorados.")
                            } else {
                                format!("{a} imported, {s} skipped.")
                            },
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
}

/// Editor for a list of exe names (exclusions and ignore lists).
pub struct AppList {
    input: Entity<InputState>,
    which: usize,
    _subs: Vec<Subscription>,
}

fn list_of(s: &Settings, which: usize) -> &Vec<String> {
    match which {
        0 => &s.windows.exclude,
        1 => &s.clipboard.ignore_apps,
        _ => &s.expansion.ignore_apps,
    }
}

fn list_mut(s: &mut Settings, which: usize) -> &mut Vec<String> {
    match which {
        0 => &mut s.windows.exclude,
        1 => &mut s.clipboard.ignore_apps,
        _ => &mut s.expansion.ignore_apps,
    }
}

impl AppList {
    /// The three lists, in the order the pages use: window exclusions,
    /// clipboard ignore list, snippet ignore list.
    pub fn all(window: &mut Window, cx: &mut Context<SettingsView>) -> Vec<Entity<AppList>> {
        (0..3)
            .map(|which| cx.new(|cx| AppList::new(which, window, cx)))
            .collect()
    }

    fn new(which: usize, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("app.exe"));
        let subs = vec![
            cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
                if matches!(ev, InputEvent::PressEnter { .. }) {
                    this.add(window, cx);
                }
            }),
            cx.observe_global::<Keywright>(|_, cx| cx.notify()),
        ];
        AppList {
            input,
            which,
            _subs: subs,
        }
    }

    fn add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let names = exe_names(&self.input.read(cx).value());
        if names.is_empty() {
            return;
        }
        let which = self.which;
        app::update_settings(cx, move |s| {
            let l = list_mut(s, which);
            for n in names {
                if !l.contains(&n) {
                    l.push(n);
                }
            }
        });
        self.input.update(cx, |s, cx| s.set_value("", window, cx));
    }
}

impl Render for AppList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = pt(cx);
        let t = cx.theme().clone();
        let which = self.which;
        let items = list_of(st(cx), which).clone();
        let mut chips = h_flex().flex_wrap().gap_1p5();
        for (i, name) in items.iter().enumerate() {
            let n = name.clone();
            chips = chips.child(
                h_flex()
                    .gap_0p5()
                    .pl_2()
                    .items_center()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(t.border)
                    .bg(t.secondary)
                    .text_xs()
                    .child(name.clone())
                    .child(
                        Button::new(("app-del", i))
                            .ghost()
                            .xsmall()
                            .icon(Lucide::Close)
                            .accessibility_label(format!("{} {name}", tr(p, "Remove", "Remover")))
                            .on_click(move |_, _, cx| {
                                let n = n.clone();
                                app::update_settings(cx, move |s| {
                                    list_mut(s, which).retain(|x| *x != n)
                                })
                            }),
                    ),
            );
        }
        let present = items.clone();
        v_flex()
            .gap_2()
            .when(items.is_empty(), |d| {
                d.child(widgets::muted(
                    tr(p, "No apps yet.", "Nenhum app ainda."),
                    cx,
                ))
            })
            .child(chips)
            .child(
                h_flex()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(160.))
                            .child(Input::new(&self.input).small()),
                    )
                    .child(
                        Button::new("app-add")
                            .outline()
                            .small()
                            .icon(Lucide::Plus)
                            .label(tr(p, "Add", "Adicionar"))
                            .on_click(cx.listener(|this, _, window, cx| this.add(window, cx))),
                    )
                    .child(
                        Button::new("app-running")
                            .ghost()
                            .small()
                            .label(tr(p, "Pick a running app", "Escolher app aberto"))
                            .dropdown_caret(true)
                            .dropdown_menu(move |mut menu, _, _| {
                                menu = menu.max_h(px(360.)).scrollable(true);
                                for exe in keywright_input_win::winutil::running_apps() {
                                    let checked = present.contains(&exe);
                                    let n = exe.clone();
                                    menu = menu.item(
                                        PopupMenuItem::new(exe).checked(checked).on_click(
                                            move |_, _, cx| {
                                                let n = n.clone();
                                                app::update_settings(cx, move |s| {
                                                    let l = list_mut(s, which);
                                                    if !l.contains(&n) {
                                                        l.push(n);
                                                    }
                                                })
                                            },
                                        ),
                                    );
                                }
                                menu
                            }),
                    ),
            )
    }
}
