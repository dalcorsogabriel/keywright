//! Cards for the features that are lists of their own: accents and the
//! mouse ring (Keys & mouse), saved desks (Windows), text from the screen
//! (Clipboard), DNS (System) and the usage summary (Shortcuts).

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::accents::{self, AccentKey};
use keywright_core::actions::ACTIONS;
use keywright_core::i18n::Lang;
use keywright_core::keyboard;
use keywright_core::net::{Adapter, main_adapter};
use keywright_core::usage::{Count, FORGOTTEN_AFTER};
use keywright_core::{desks, dns, ring};

use super::editors::sid;
use super::{SettingsView, ago, pt, st, tr};
use crate::ui::assets::Lucide;
use crate::ui::widgets::{self, Tone, card, group, row};
use crate::win::app::{self, Keywright};
use crate::win::tasks;

/// A heading with a card under it.
fn section(title: &str, desc: &str, body: Div, cx: &App) -> Div {
    v_flex()
        .gap_2()
        .child(group(title, (!desc.is_empty()).then_some(desc), cx))
        .child(body)
}

/// A row of fields and a button at the end of a card.
fn form() -> Div {
    h_flex().p_3().gap_2().flex_wrap().items_center()
}

fn field(input: &Entity<gpui_kit::component::input::InputState>, min: f32) -> Div {
    div()
        .flex_1()
        .min_w(px(min))
        .child(Input::new(input).small())
}

fn trash(id: ElementId, p: bool) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .icon(Lucide::Trash)
        .accessibility_label(tr(p, "Delete", "Apagar"))
        .tooltip(tr(p, "Delete", "Apagar"))
}

impl SettingsView {
    // --- Accents -----------------------------------------------------------

    pub(super) fn accents_card(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let t = cx.theme().clone();
        let kb = st(cx).keyboard.clone();
        let mut c = card(cx).child(row(
            tr(p, "Accents with Hyper + Alt", "Acentos com Hyper + Alt"),
            tr(
                p,
                "Hold Hyper and Alt and press a letter. Press it again for the next character; add Shift for capitals. Works in any app, whatever the keyboard layout.",
                "Segure Hyper e Alt e aperte uma letra. Aperte de novo para o próximo caractere; com Shift sai maiúscula. Funciona em qualquer app, seja qual for o layout do teclado.",
            ),
            widgets::switch("kb-accents", kb.accents, |v, cx| {
                app::update_settings(cx, |s| s.keyboard.accents = v)
            }),
            narrow,
            cx,
        ));
        if kb.accents {
            let mut grid = h_flex().p_3().gap_2().flex_wrap();
            for a in &kb.accent_map {
                let (edit, gone) = (a.clone(), a.key.clone());
                grid = grid.child(
                    h_flex()
                        .gap_1()
                        .pl_2()
                        .items_center()
                        .rounded(px(6.))
                        .border_1()
                        .border_color(t.border)
                        .child(
                            h_flex()
                                .id(sid("acc", &a.key))
                                .gap_2()
                                .py_1()
                                .cursor_pointer()
                                .child(widgets::keys(&keyboard::key_label(&a.key), cx))
                                .child(div().text_sm().child(a.chars.clone()))
                                .on_click(cx.listener(move |this, _, window, cx| {
                                    let e = edit.clone();
                                    this.accent_key
                                        .update(cx, |s, cx| s.set_value(e.key, window, cx));
                                    this.accent_chars
                                        .update(cx, |s, cx| s.set_value(e.chars, window, cx));
                                })),
                        )
                        .child(
                            Button::new(sid("acc-del", &a.key))
                                .ghost()
                                .xsmall()
                                .icon(Lucide::Close)
                                .accessibility_label(tr(p, "Delete", "Apagar"))
                                .on_click(move |_, _, cx| {
                                    let k = gone.clone();
                                    app::update_settings(cx, |s| {
                                        s.keyboard.accent_map.retain(|a| a.key != k)
                                    })
                                }),
                        ),
                );
            }
            c = c.child(grid).child(
                form()
                    .pt_0()
                    .child(field(&self.accent_key, 110.))
                    .child(field(&self.accent_chars, 180.))
                    .child(
                        Button::new("acc-save")
                            .primary()
                            .small()
                            .label(tr(p, "Save key", "Salvar tecla"))
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save_accent(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("acc-reset")
                            .ghost()
                            .small()
                            .icon(Lucide::RotateCcw)
                            .label(tr(p, "Restore defaults", "Restaurar padrão"))
                            .on_click(|_, _, cx| {
                                app::update_settings(cx, |s| {
                                    s.keyboard.accent_map = accents::default_map()
                                })
                            }),
                    ),
            );
        }
        section(
            tr(p, "Accents", "Acentos"),
            tr(
                p,
                "For writing Portuguese, Spanish, Italian and English on one keyboard. Click a key below to change its characters.",
                "Para escrever português, espanhol, italiano e inglês num teclado só. Clique numa tecla abaixo para mudar os caracteres dela.",
            ),
            c,
            cx,
        )
    }

    fn save_accent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let p = pt(cx);
        let key = self.accent_key.read(cx).value().trim().to_lowercase();
        let chars: String = self
            .accent_chars
            .read(cx)
            .value()
            .chars()
            .filter(|c| !c.is_whitespace() && !c.is_control())
            .collect();
        if keywright_input::Key::from_name(&key).is_none() {
            self.say(
                tr(
                    p,
                    "That is not a key name. Use a letter, a digit or a name such as slash.",
                    "Isso não é nome de tecla. Use uma letra, um número ou um nome como slash.",
                ),
                Tone::Danger,
                cx,
            );
            return;
        }
        if chars.is_empty() {
            self.say(
                tr(
                    p,
                    "Type at least one character.",
                    "Digite pelo menos um caractere.",
                ),
                Tone::Danger,
                cx,
            );
            return;
        }
        app::update_settings(cx, move |s| {
            let map = &mut s.keyboard.accent_map;
            match map.iter_mut().find(|a| a.key == key) {
                Some(a) => a.chars = chars,
                None => map.push(AccentKey { key, chars }),
            }
        });
        for i in [&self.accent_key, &self.accent_chars] {
            i.update(cx, |s, cx| s.set_value("", window, cx));
        }
        self.say(tr(p, "Saved.", "Salvo."), Tone::Success, cx);
    }

    // --- Mouse ring --------------------------------------------------------

    pub(super) fn ring_card(
        &self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let r = st(cx).ring.clone();
        let buttons = widgets::options(
            p,
            &[
                ("none", "Off", "Desligado"),
                ("middle", "Middle button", "Botão do meio"),
                ("x1", "Side button 1 (back)", "Botão lateral 1 (voltar)"),
                ("x2", "Side button 2 (forward)", "Botão lateral 2 (avançar)"),
            ],
        );
        let mut c = card(cx).child(row(
            tr(p, "Open by holding", "Abrir segurando"),
            tr(
                p,
                "Hold the button still, move towards an action and let go. A quick click or a drag still does what it always did. Off in full-screen apps.",
                "Segure o botão parado, mova em direção a uma ação e solte. O clique rápido e o arrastar continuam como sempre. Desligado em apps em tela cheia.",
            ),
            widgets::choice("ring-btn", buttons, &r.button, |v, cx| {
                app::update_settings(cx, |s| s.ring.button = v)
            }),
            narrow,
            cx,
        ));
        if r.button != "none" {
            c = c.child(row(
                tr(p, "Hold time", "Tempo de segurar"),
                tr(
                    p,
                    "How long before the ring appears.",
                    "Quanto tempo até o menu aparecer.",
                ),
                widgets::stepper(
                    "ring-ms",
                    i64::from(r.hold_ms),
                    (100, 1000, 20),
                    " ms",
                    |v, cx| app::update_settings(cx, |s| s.ring.hold_ms = v as u32),
                    window,
                    cx,
                ),
                narrow,
                cx,
            ));
        }
        let options = action_options(cx);
        for (i, id) in r.items.iter().enumerate() {
            let title = match (i, p) {
                (0, true) => "1 (em cima)".to_string(),
                (0, false) => "1 (top)".to_string(),
                _ => format!("{}", i + 1),
            };
            c = c.child(row(
                &title,
                "",
                h_flex()
                    .gap_1()
                    .items_center()
                    .child(widgets::choice(
                        ("ring-item", i),
                        options.clone(),
                        id,
                        move |v, cx| {
                            app::update_settings(cx, |s| {
                                if let Some(x) = s.ring.items.get_mut(i) {
                                    *x = v;
                                }
                            })
                        },
                    ))
                    .child(trash(("ring-del", i).into(), p).on_click(move |_, _, cx| {
                        app::update_settings(cx, |s| {
                            if i < s.ring.items.len() {
                                s.ring.items.remove(i);
                            }
                        })
                    })),
                narrow,
                cx,
            ));
        }
        c = c.child(
            form()
                .when(r.items.len() < ring::MAX_ITEMS, |d| {
                    d.child(
                        Button::new("ring-add")
                            .outline()
                            .small()
                            .icon(Lucide::Plus)
                            .label(tr(p, "Add an action", "Adicionar ação"))
                            .on_click(|_, _, cx| {
                                app::update_settings(cx, |s| {
                                    s.ring.items.push("palette.open".into())
                                })
                            }),
                    )
                })
                .child(
                    Button::new("ring-reset")
                        .ghost()
                        .small()
                        .icon(Lucide::RotateCcw)
                        .label(tr(p, "Restore defaults", "Restaurar padrão"))
                        .on_click(|_, _, cx| {
                            app::update_settings(cx, |s| {
                                s.ring.items = keywright_core::settings::RingCfg::default().items
                            })
                        }),
                ),
        );
        section(
            tr(p, "Mouse ring", "Menu no mouse"),
            tr(
                p,
                "Up to eight actions in a circle around the pointer, clockwise from the top.",
                "Até oito ações num círculo em volta do ponteiro, em sentido horário a partir do topo.",
            ),
            c,
            cx,
        )
    }

    // --- Desks -------------------------------------------------------------

    pub(super) fn desks_card(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let busy = k.restoring;
        let list = k.desks.desks.clone();
        let mut c = card(cx);
        for d in list {
            let n = d.windows.len();
            let desc = if p {
                format!(
                    "{n} janela(s) · {} · salva {}",
                    d.summary(),
                    ago(d.saved, p)
                )
            } else {
                format!(
                    "{n} window(s) · {} · saved {}",
                    d.summary(),
                    ago(d.saved, p)
                )
            };
            let action = format!("desk.restore:{}", d.name);
            let (go, again, gone) = (action.clone(), d.name.clone(), d.name.clone());
            let control = h_flex()
                .gap_1()
                .items_center()
                .child(self.keys_control(&action, cx))
                .child(
                    Button::new(sid("desk-go", &d.name))
                        .outline()
                        .small()
                        .loading(busy)
                        .label(tr(p, "Restore", "Restaurar"))
                        .on_click(move |_, _, cx| {
                            let go = go.clone();
                            cx.defer(move |cx| {
                                app::run_reported(&go, keywright_core::usage::Via::Menu, cx)
                            });
                        }),
                )
                .child(
                    Button::new(sid("desk-again", &d.name))
                        .ghost()
                        .small()
                        .icon(Lucide::Save)
                        .accessibility_label(tr(p, "Save again", "Salvar de novo"))
                        .tooltip(tr(
                            p,
                            "Replace with the windows open now",
                            "Trocar pelas janelas abertas agora",
                        ))
                        .on_click(move |_, _, cx| {
                            let _ = tasks::desk_save(&again, cx);
                        }),
                )
                .child(trash(sid("desk-del", &d.name), p).on_click(cx.listener(
                    move |this, _, _, cx| {
                        let key = format!("ddel-{gone}");
                        let p = pt(cx);
                        if this.confirm.as_deref() == Some(key.as_str()) {
                            this.confirm = None;
                            tasks::desk_delete(&gone, cx);
                            this.say(tr(p, "Desk deleted.", "Mesa apagada."), Tone::Success, cx);
                        } else {
                            this.confirm = Some(key);
                            this.say(
                                tr(
                                    p,
                                    "Click the trash again to delete the desk.",
                                    "Clique na lixeira de novo para apagar a mesa.",
                                ),
                                Tone::Warning,
                                cx,
                            );
                        }
                    },
                )));
            c = c.child(row(desks::label(&d.name, p), &desc, control, narrow, cx));
        }
        c = c.child(
            form().child(field(&self.desk_name, 180.)).child(
                Button::new("desk-save")
                    .primary()
                    .small()
                    .icon(Lucide::Save)
                    .label(tr(p, "Save the desk now", "Salvar a mesa agora"))
                    .on_click(cx.listener(|this, _, window, cx| {
                        let name = this.desk_name.read(cx).value().trim().replace(':', " ");
                        let name = if name.is_empty() {
                            desks::QUICK.to_string()
                        } else {
                            name
                        };
                        let _ = tasks::desk_save(&name, cx);
                        this.desk_name
                            .update(cx, |s, cx| s.set_value("", window, cx));
                    })),
            ),
        );
        section(
            tr(p, "Saved desks", "Mesas salvas"),
            tr(
                p,
                "Remembers which apps are open and where their windows are, and puts everything back. Documents and browser tabs are up to each app. Kept encrypted on this PC.",
                "Guarda quais apps estão abertos e onde ficam as janelas, e põe tudo de volta. Documentos e abas do navegador dependem de cada app. Fica criptografado neste PC.",
            ),
            c,
            cx,
        )
    }

    // --- Text from the screen ----------------------------------------------

    pub(super) fn screen_text_card(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        if cx.global::<Keywright>().ocr_languages.is_none() {
            cx.defer(tasks::load_ocr_languages);
        }
        let cfg = st(cx).screen_text.clone();
        let mut langs = vec![(
            "auto".to_string(),
            tr(
                p,
                "Automatic (Windows languages)",
                "Automático (idiomas do Windows)",
            )
            .to_string(),
        )];
        langs.extend(
            cx.global::<Keywright>()
                .ocr_languages
                .clone()
                .unwrap_or_default(),
        );
        let c = card(cx)
            .child(row(
                tr(p, "Language", "Idioma"),
                tr(
                    p,
                    "Languages come from Windows: Settings → Time & language → Language & region.",
                    "Os idiomas vêm do Windows: Configurações → Hora e idioma → Idioma e região.",
                ),
                widgets::choice("ocr-lang", langs, &cfg.language, |v, cx| {
                    app::update_settings(cx, |s| s.screen_text.language = v)
                }),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Keep line breaks", "Manter quebras de linha"),
                tr(
                    p,
                    "Off: everything becomes one paragraph.",
                    "Desligado: tudo vira um parágrafo só.",
                ),
                widgets::switch("ocr-lines", cfg.keep_lines, |v, cx| {
                    app::update_settings(cx, |s| s.screen_text.keep_lines = v)
                }),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Shortcut", "Atalho"),
                "",
                self.action_control("screen.copy_text", cx),
                narrow,
                cx,
            ));
        section(
            tr(p, "Text from the screen", "Texto da tela"),
            tr(
                p,
                "Select an area and the text in it is copied: images, videos, error windows. Windows reads it on this PC; the picture is never saved.",
                "Selecione uma área e o texto dela é copiado: imagens, vídeos, janelas de erro. O Windows lê neste PC; a imagem nunca é salva.",
            ),
            c,
            cx,
        )
    }

    // --- DNS ---------------------------------------------------------------

    pub(super) fn dns_card(
        &self,
        adapters: &[Adapter],
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let busy = k.dns_busy;
        let custom = k.settings.network.dns.clone();
        let choices = tasks::dns_choices(&k.settings);
        let main = main_adapter(adapters);
        let current = main.and_then(|a| dns::current(&a.dns, a.manual_dns, &custom));
        let mut c = card(cx);
        if let Some(a) = main {
            let used: Vec<String> = a.dns.iter().map(ToString::to_string).collect();
            c = c.child(row(
                tr(p, "In use now", "Em uso agora"),
                &format!("{} · {}", a.name, used.join(", ")),
                div().text_sm().child(match &current {
                    Some(id) => dns::label(id, p),
                    None => tr(p, "Set by hand", "Definido à mão").to_string(),
                }),
                narrow,
                cx,
            ));
        }
        for id in choices {
            let mine = custom.iter().find(|x| x.name == id);
            let desc = if id == dns::AUTO {
                tr(
                    p,
                    "The servers your router gives.",
                    "Os servidores que o seu roteador informa.",
                )
                .to_string()
            } else if let Some(x) = mine {
                x.servers.clone()
            } else {
                dns::PRESETS
                    .iter()
                    .find(|x| x.id == id)
                    .map(|x| {
                        let about = if p { x.pt } else { x.en };
                        format!("{about} · {}, {}", x.servers[0], x.servers[1])
                    })
                    .unwrap_or_default()
            };
            let action = format!("dns.set:{id}");
            let on = current.as_deref() == Some(id.as_str());
            let go = action.clone();
            let mut control = h_flex()
                .gap_1()
                .items_center()
                .child(self.keys_control(&action, cx))
                .child(
                    Button::new(sid("dns-use", &id))
                        .small()
                        .loading(busy)
                        .when(on, |b| b.primary())
                        .when(!on, |b| b.outline())
                        .label(if on {
                            tr(p, "In use", "Em uso")
                        } else {
                            tr(p, "Use", "Usar")
                        })
                        .on_click(move |_, _, cx| {
                            let go = go.clone();
                            cx.defer(move |cx| {
                                app::run_reported(&go, keywright_core::usage::Via::Menu, cx)
                            });
                        }),
                );
            if mine.is_some() {
                let gone = id.clone();
                control = control.child(trash(sid("dns-del", &id), p).on_click(move |_, _, cx| {
                    let gone = gone.clone();
                    app::update_settings(cx, move |s| {
                        s.network.dns.retain(|x| x.name != gone);
                        let action = format!("dns.set:{gone}");
                        s.shortcuts.retain(|x| x.action != action);
                    })
                }));
            }
            c = c.child(row(&dns::label(&id, p), &desc, control, narrow, cx));
        }
        c = c.child(
            form()
                .child(field(&self.dns_name, 130.))
                .child(field(&self.dns_servers, 200.))
                .child(
                    Button::new("dns-add")
                        .primary()
                        .small()
                        .icon(Lucide::Plus)
                        .label(tr(p, "Add", "Adicionar"))
                        .on_click(cx.listener(|this, _, window, cx| this.add_dns(window, cx))),
                ),
        );
        section(
            "DNS",
            tr(
                p,
                "Windows only lets an administrator change this, so it asks for permission at each switch. Keywright itself keeps running without administrator rights. Company networks may need their own DNS: Automatic goes back.",
                "O Windows só deixa um administrador mudar isso, então pede permissão a cada troca. O Keywright em si continua sem direitos de administrador. Redes de empresa podem precisar do DNS delas: Automático volta ao normal.",
            ),
            c,
            cx,
        )
    }

    fn add_dns(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let p = pt(cx);
        let name = self.dns_name.read(cx).value().trim().replace(':', " ");
        let servers = self.dns_servers.read(cx).value().trim().to_string();
        let taken = tasks::dns_choices(st(cx))
            .iter()
            .any(|i| i.eq_ignore_ascii_case(&name) || dns::label(i, p) == name);
        if name.is_empty() || taken {
            self.say(
                tr(
                    p,
                    "That name is empty or already used.",
                    "Esse nome está vazio ou já existe.",
                ),
                Tone::Danger,
                cx,
            );
            return;
        }
        if let Err(e) = dns::parse_servers(&servers) {
            self.say(
                format!("{} {e}", tr(p, "Servers:", "Servidores:")),
                Tone::Danger,
                cx,
            );
            return;
        }
        app::update_settings(cx, move |s| {
            s.network.dns.push(dns::Custom { name, servers })
        });
        for i in [&self.dns_name, &self.dns_servers] {
            i.update(cx, |s, cx| s.set_value("", window, cx));
        }
        self.say(tr(p, "Added.", "Adicionado."), Tone::Success, cx);
    }

    // --- Usage summary -----------------------------------------------------

    pub(super) fn usage_card(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let on = k.settings.general.usage_stats;
        let today = tasks::today();
        let days = k.usage.days_counted(today);
        let names = |list: Vec<String>| -> String {
            list.into_iter().take(6).collect::<Vec<_>>().join("\n")
        };
        let with_keys = |id: &str| match k.keys_label_for(id) {
            Some(keys) => format!("{} ({keys})", k.action_label(id)),
            None => k.action_label(id),
        };
        let bound: Vec<&str> = k
            .settings
            .shortcuts
            .iter()
            .map(|s| s.action.as_str())
            .collect();
        let times = |c: &Count| format!("{}×", c.shortcut + c.menu);
        let top = names(
            k.usage
                .totals(today, 30)
                .iter()
                .map(|(id, c)| format!("{} {}", times(c), with_keys(id)))
                .collect(),
        );
        let forgotten: Vec<String> = k
            .usage
            .forgotten(today, &bound)
            .into_iter()
            .map(with_keys)
            .collect();
        let more = forgotten.len().saturating_sub(6);
        let faster = names(
            k.usage
                .could_use_keys(today, &bound)
                .into_iter()
                .map(|(id, n)| {
                    if p {
                        format!("{}: {n}× pelo menu", with_keys(id))
                    } else {
                        format!("{}: {n}× from a menu", with_keys(id))
                    }
                })
                .collect(),
        );
        let mut c = card(cx).child(row(
            tr(p, "Count which commands run", "Contar quais comandos rodam"),
            tr(
                p,
                "Only the names of Keywright commands and how many times, for 90 days, encrypted on this PC. Keys and texts are never recorded.",
                "Só os nomes dos comandos do Keywright e quantas vezes, por 90 dias, criptografado neste PC. Teclas e textos nunca são registrados.",
            ),
            widgets::switch("us-on", on, |v, cx| {
                app::update_settings(cx, |s| s.general.usage_stats = v)
            }),
            narrow,
            cx,
        ));
        if on {
            c = c.child(row(
                tr(p, "Most used in 30 days", "Mais usados em 30 dias"),
                if top.is_empty() {
                    tr(p, "Nothing counted yet.", "Nada contado ainda.")
                } else {
                    &top
                },
                Button::new("us-clear")
                    .ghost()
                    .small()
                    .icon(Lucide::Trash)
                    .label(tr(p, "Clear", "Limpar"))
                    .on_click(|_, _, cx| tasks::clear_usage(cx)),
                narrow,
                cx,
            ));
            let text = if days < FORGOTTEN_AFTER {
                let left = FORGOTTEN_AFTER - days;
                if p {
                    format!("Aparece depois de {FORGOTTEN_AFTER} dias de contagem (faltam {left}).")
                } else {
                    format!("Shown after {FORGOTTEN_AFTER} days of counting ({left} to go).")
                }
            } else if forgotten.is_empty() {
                tr(
                    p,
                    "None: you use every shortcut you set.",
                    "Nenhum: você usa todos os atalhos que definiu.",
                )
                .to_string()
            } else {
                let mut s = names(forgotten);
                if more > 0 {
                    s.push_str(&format!("\n+{more}"));
                }
                s
            };
            c = c.child(row(
                tr(p, "Shortcuts you forgot", "Atalhos que você esqueceu"),
                &text,
                div(),
                narrow,
                cx,
            ));
            if !faster.is_empty() {
                c = c.child(row(
                    tr(p, "Faster with the keys", "Mais rápido pelas teclas"),
                    &faster,
                    div(),
                    narrow,
                    cx,
                ));
            }
        }
        section(tr(p, "Usage summary", "Resumo de uso"), "", c, cx)
    }
}

/// Every action a ring slot can hold, as (id, label).
fn action_options(cx: &App) -> Vec<(String, String)> {
    let k = cx.global::<Keywright>();
    let lang = if k.pt() { Lang::Pt } else { Lang::En };
    let own = k
        .settings
        .launchers
        .iter()
        .map(|l| format!("launch:{}", l.id))
        .chain(
            k.macros
                .macros
                .iter()
                .map(|m| format!("macro.play:{}", m.name)),
        )
        .chain(
            k.desks
                .desks
                .iter()
                .map(|d| format!("desk.restore:{}", d.name)),
        )
        .chain(
            tasks::dns_choices(&k.settings)
                .into_iter()
                .map(|d| format!("dns.set:{d}")),
        )
        .map(|id| {
            let label = k.action_label(&id);
            (id, label)
        });
    ACTIONS
        .iter()
        .filter(|a| a.id != "ring.open")
        .map(|a| {
            (
                a.id.to_string(),
                format!("{}: {}", a.group.label(lang), a.label(lang)),
            )
        })
        .chain(own)
        .collect()
}
