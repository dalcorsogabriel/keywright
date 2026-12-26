//! Questions to a DNS server (what `dig` and `nslookup` do), and the DNS
//! servers this PC uses.

use std::net::IpAddr;

use gpui_kit::component::Disableable as _;
use keywright_core::dns;
use keywright_core::dnsq::{self, Kind, Record, Reply};
use keywright_core::net::{Fault, main_adapter};
use keywright_core::tools;

use super::*;
use crate::win::{app, probe};

/// Asked together when no type is chosen.
const COMMON: [Kind; 6] = [
    Kind::A,
    Kind::Aaaa,
    Kind::Cname,
    Kind::Mx,
    Kind::Ns,
    Kind::Txt,
];

type Answer = (Kind, Result<(Reply, u32), Fault>);

#[derive(Default)]
pub(super) struct Lookup {
    /// `None`: the common types at once.
    kind: Option<Kind>,
    /// Id of the DNS choice to ask; empty: the one this PC uses.
    server: String,
    running: bool,
    /// Grows with every question, so a late answer to an old one is dropped.
    turn: u64,
    asked: String,
    from: Option<IpAddr>,
    answers: Vec<Answer>,
}

impl NetworkView {
    /// Address of the server to ask.
    fn dns_server(&self, cx: &App) -> Option<IpAddr> {
        let own = || main_adapter(&self.adapters).and_then(|a| a.dns.first().copied());
        if self.lookup.server.is_empty() {
            return own();
        }
        let custom = &cx.global::<Keywright>().settings.network.dns;
        dns::servers(&self.lookup.server, custom)
            .ok()
            .and_then(|l| l.first().copied())
            .or_else(own)
    }

    pub(super) fn ask_dns(&mut self, name: &str, cx: &mut Context<Self>) {
        let p = pt(cx);
        // An address asks for its name.
        let ip = name.trim().parse::<IpAddr>().ok();
        let host = match ip {
            Some(ip) => Some(dnsq::reverse(&ip)),
            // Names with an underscore (`_dmarc.example.com`) are fine here.
            None => tools::host(name.trim()).or_else(|| {
                let n = name.trim().trim_end_matches('.');
                (n.contains('.') && !n.contains(char::is_whitespace)).then(|| n.to_lowercase())
            }),
        };
        let Some(host) = host else {
            self.problem = Some(
                tr(
                    p,
                    "Type a name such as example.com, or an address to get its name.",
                    "Digite um nome como exemplo.com, ou um endereço para achar o nome dele.",
                )
                .to_string(),
            );
            return;
        };
        let Some(server) = self.dns_server(cx) else {
            self.problem = Some(
                tr(
                    p,
                    "This PC has no DNS server that can be asked directly. Choose one.",
                    "Este PC não tem um servidor DNS que dê para consultar direto. Escolha um.",
                )
                .to_string(),
            );
            return;
        };
        let kinds: Vec<Kind> = match (ip, self.lookup.kind) {
            (Some(_), _) => vec![Kind::Ptr],
            (None, Some(k)) => vec![k],
            (None, None) => COMMON.to_vec(),
        };
        let l = &mut self.lookup;
        l.turn += 1;
        l.running = true;
        l.asked = name.trim().to_string();
        l.from = Some(server);
        l.answers.clear();
        let turn = l.turn;
        let (tx, rx) = futures::channel::oneshot::channel();
        std::thread::spawn(move || {
            let answers: Vec<Answer> = std::thread::scope(|s| {
                let jobs: Vec<_> = kinds
                    .into_iter()
                    .map(|k| {
                        (
                            k,
                            s.spawn({
                                let host = &host;
                                move || probe::ask(server, host, k)
                            }),
                        )
                    })
                    .collect();
                jobs.into_iter()
                    .map(|(k, j)| (k, j.join().unwrap_or(Err(Fault::TimedOut))))
                    .collect()
            });
            let _ = tx.send(answers);
        });
        cx.spawn(async move |this, cx| {
            let Ok(answers) = rx.await else { return };
            let _ = this.update(cx, |this, cx| {
                if this.lookup.turn == turn {
                    this.lookup.running = false;
                    this.lookup.answers = answers;
                    cx.notify();
                }
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn dns_tab(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = pt(cx);
        let l = &self.lookup;
        let mut kinds = vec![(
            "".to_string(),
            tr(p, "Common types", "Tipos comuns").to_string(),
        )];
        kinds.extend(
            Kind::ALL
                .iter()
                .map(|k| (k.label().into(), k.label().into())),
        );
        let me = cx.weak_entity();
        let kind = widgets::choice(
            "dns-kind",
            kinds,
            l.kind.map_or("", Kind::label),
            move |v, cx| {
                let _ = me.update(cx, |this, cx| {
                    this.lookup.kind = Kind::ALL.into_iter().find(|k| k.label() == v);
                    this.ask_again(cx);
                });
            },
        );
        let custom = cx.global::<Keywright>().settings.network.dns.clone();
        let own = main_adapter(&self.adapters)
            .and_then(|a| a.dns.first())
            .map(|ip| format!(" ({ip})"))
            .unwrap_or_default();
        let mut servers = vec![(
            String::new(),
            format!("{}{own}", tr(p, "This PC's DNS", "DNS deste PC")),
        )];
        servers.extend(
            tasks::dns_choices(&cx.global::<Keywright>().settings)
                .into_iter()
                .filter(|id| id != dns::AUTO)
                .map(|id| {
                    let first = dns::servers(&id, &custom)
                        .ok()
                        .and_then(|l| l.first().copied())
                        .map(|ip| format!(" ({ip})"))
                        .unwrap_or_default();
                    let label = format!("{}{first}", dns::label(&id, p));
                    (id, label)
                }),
        );
        let me = cx.weak_entity();
        let server = widgets::choice("dns-server", servers, &l.server, move |v, cx| {
            let _ = me.update(cx, |this, cx| {
                this.lookup.server = v;
                this.ask_again(cx);
            });
        });
        let go = Button::new("dns-go")
            .primary()
            .loading(l.running)
            .label(tr(p, "Ask", "Consultar"))
            .on_click(cx.listener(|this, _, _, cx| {
                let host = Self::text(&this.fields.host, cx);
                this.start(&host, cx);
            }));
        let mut body = v_flex()
            .child(host_bar(&self.fields.host, go, vec![kind, server]))
            .children(self.problem_line(cx));
        if l.from.is_some() {
            body = body.child(self.answers(narrow, cx));
        }
        scrolled("net-dns", body.child(self.servers(narrow, cx)))
    }

    /// Another type or server: the same question again.
    fn ask_again(&mut self, cx: &mut Context<Self>) {
        if self.lookup.from.is_some() {
            let name = self.lookup.asked.clone();
            self.ask_dns(&name, cx);
        }
        cx.notify();
    }

    fn answers(&self, narrow: bool, cx: &App) -> Div {
        let p = pt(cx);
        let t = cx.theme();
        let l = &self.lookup;
        let server = l.from.map(|ip| ip.to_string()).unwrap_or_default();
        let mut c = widgets::card(cx);
        if l.running {
            return c.child(div().p_4().child(widgets::muted(
                format!("{} {server}…", tr(p, "Asking", "Perguntando a")),
                cx,
            )));
        }
        let records: Vec<&Record> = unique(&l.answers);
        let ms = l
            .answers
            .iter()
            .filter_map(|(_, r)| r.as_ref().ok().map(|(_, ms)| *ms))
            .max();
        let mut about = vec![l.asked.clone(), server];
        about.extend(ms.map(|ms| format!("{ms} ms")));
        let ok = || l.answers.iter().filter_map(|(_, r)| r.as_ref().ok());
        if ok().any(|(r, _)| r.verified) {
            about.push(
                tr(
                    p,
                    "signature checked (DNSSEC)",
                    "assinatura conferida (DNSSEC)",
                )
                .into(),
            );
        }
        if ok().any(|(r, _)| r.authoritative) {
            about.push(tr(p, "authoritative", "autoritativo").into());
        }
        let text: String = records
            .iter()
            .map(|r| format!("{}\t{}\t{}\t{}\r\n", r.name, r.ttl, r.kind, r.data))
            .collect();
        c = c.child(
            h_flex()
                .px_4()
                .py_2()
                .gap_2()
                .border_b_1()
                .border_color(t.border)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(widgets::muted(about.join(" · "), cx)),
                )
                .child(
                    Button::new("dns-copy")
                        .ghost()
                        .small()
                        .icon(Lucide::Copy)
                        .accessibility_label(tr(p, "Copy all", "Copiar tudo"))
                        .tooltip(tr(p, "Copy all", "Copiar tudo"))
                        .disabled(records.is_empty())
                        .on_click(move |_, _, cx| copy_text(text.clone(), cx)),
                ),
        );
        if records.is_empty() {
            let why = l
                .answers
                .iter()
                .find_map(|(_, r)| match r {
                    Ok((r, _)) => r.problem(p),
                    Err(e) => Some(e.text(p)),
                })
                .unwrap_or_default();
            return c.child(div().p_4().text_sm().whitespace_normal().child(why));
        }
        c.children(records.into_iter().enumerate().map(|(i, r)| {
            let copy = r.data.clone();
            h_flex()
                .id(("rec", i))
                .px_4()
                .py_1p5()
                .gap_3()
                .items_start()
                .cursor_pointer()
                .hover(|d| d.bg(t.list_hover))
                .child(
                    div()
                        .flex_none()
                        .w(px(52.))
                        .text_xs()
                        .pt_0p5()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(crate::ui::theme::look(cx).accent_text())
                        .child(r.kind.clone()),
                )
                .child(mono(r.data.clone()).flex_1().min_w_0().whitespace_normal())
                .when(!narrow, |d| {
                    d.child(
                        div()
                            .flex_none()
                            .max_w(px(220.))
                            .truncate()
                            .text_xs()
                            .pt_0p5()
                            .text_color(t.muted_foreground)
                            .child(r.name.clone()),
                    )
                })
                .child(
                    div()
                        .flex_none()
                        .w(px(64.))
                        .text_xs()
                        .pt_0p5()
                        .text_right()
                        .text_color(t.muted_foreground)
                        .child(format!(
                            "TTL {}",
                            keywright_core::watch::duration(u64::from(r.ttl))
                        )),
                )
                .on_click(move |_, _, cx| copy_text(copy.clone(), cx))
        }))
    }

    // --- The servers of this PC --------------------------------------------

    fn servers(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let busy = k.dns_busy;
        let custom = k.settings.network.dns.clone();
        let choices = tasks::dns_choices(&k.settings);
        let main = main_adapter(&self.adapters);
        let current = main.and_then(|a| dns::current(&a.dns, a.manual_dns, &custom));
        let in_use = main.map(|a| {
            let list: Vec<String> = a.dns.iter().map(ToString::to_string).collect();
            format!("{} · {}", a.name, list.join(", "))
        });
        let mut c = widgets::card(cx);
        for (i, id) in choices.into_iter().enumerate() {
            let mine = custom.iter().find(|x| x.name == id);
            let desc = if id == dns::AUTO {
                tr(p, "What your router says.", "O que o seu roteador informa.").to_string()
            } else if let Some(x) = mine {
                x.servers.clone()
            } else {
                dns::PRESETS
                    .iter()
                    .find(|x| x.id == id)
                    .map(|x| {
                        let about = if p { x.pt } else { x.en };
                        format!("{about} {}, {}", x.servers[0], x.servers[1])
                    })
                    .unwrap_or_default()
            };
            let on = current.as_deref() == Some(id.as_str());
            let go = format!("dns.set:{id}");
            let mut control = h_flex().gap_1().items_center().child(
                Button::new(("dns-use", i))
                    .small()
                    .loading(busy)
                    .when(on, |b| b.primary().icon(IconName::Check))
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
                control = control.child(
                    Button::new(("dns-del", i))
                        .ghost()
                        .small()
                        .icon(Lucide::Trash)
                        .accessibility_label(tr(p, "Delete", "Excluir"))
                        .tooltip(tr(p, "Delete", "Excluir"))
                        .on_click(move |_, _, cx| {
                            let gone = gone.clone();
                            app::update_settings(cx, move |s| {
                                s.network.dns.retain(|x| x.name != gone);
                                let action = format!("dns.set:{gone}");
                                s.shortcuts.retain(|x| x.action != action);
                            })
                        }),
                );
            }
            c = c.child(widgets::fact(
                &dns::label(&id, p),
                &desc,
                control,
                narrow,
                cx,
            ));
        }
        c = c.child(
            h_flex()
                .p_3()
                .gap_2()
                .flex_wrap()
                .child(
                    div()
                        .w(px(140.))
                        .child(Input::new(&self.fields.dns_name).small()),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w(px(180.))
                        .child(Input::new(&self.fields.dns_servers).small()),
                )
                .child(
                    Button::new("dns-add")
                        .outline()
                        .small()
                        .icon(Lucide::Plus)
                        .label(tr(p, "Add", "Adicionar"))
                        .on_click(cx.listener(|this, _, window, cx| this.add_dns(window, cx))),
                ),
        );
        v_flex()
            .gap_2()
            .pt_2()
            .child(widgets::group(
                tr(p, "DNS of this PC", "DNS deste PC"),
                Some(tr(
                    p,
                    "Windows only lets an administrator change this, so it asks for permission at each switch. Company networks may need their own DNS: Automatic goes back.",
                    "O Windows só deixa um administrador mudar isso, então pede permissão a cada troca. Redes de empresa podem precisar do DNS delas: Automático volta ao normal.",
                )),
                cx,
            ))
            .children(in_use.map(|t| div().px_1().child(widgets::muted(t, cx))))
            .child(c)
    }

    pub(super) fn add_dns(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let p = pt(cx);
        let name = Self::text(&self.fields.dns_name, cx).replace(':', " ");
        let servers = Self::text(&self.fields.dns_servers, cx);
        let taken = tasks::dns_choices(&cx.global::<Keywright>().settings)
            .iter()
            .any(|i| i.eq_ignore_ascii_case(&name) || dns::label(i, p) == name);
        cx.notify();
        if name.is_empty() || taken {
            self.problem = Some(
                tr(
                    p,
                    "That name is empty or already used.",
                    "Esse nome está vazio ou já existe.",
                )
                .to_string(),
            );
            return;
        }
        if let Err(e) = dns::parse_servers(&servers) {
            self.problem = Some(format!("{} {e}", tr(p, "Servers:", "Servidores:")));
            return;
        }
        self.problem = None;
        app::update_settings(cx, move |s| {
            s.network.dns.push(dns::Custom { name, servers })
        });
        for f in [&self.fields.dns_name, &self.fields.dns_servers] {
            f.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }
}

/// Every record once: a CNAME comes back with each of the other types.
fn unique(answers: &[Answer]) -> Vec<&Record> {
    let mut out: Vec<&Record> = Vec::new();
    for r in answers
        .iter()
        .filter_map(|(_, r)| r.as_ref().ok())
        .flat_map(|(r, _)| &r.answers)
    {
        if !out
            .iter()
            .any(|o| (&o.kind, &o.name, &o.data) == (&r.kind, &r.name, &r.data))
        {
            out.push(r);
        }
    }
    out
}
