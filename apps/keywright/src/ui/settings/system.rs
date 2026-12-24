//! System & network page: this PC at a glance, its addresses, the public
//! IP on request and every system command with a button.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::net::{Adapter, Listener};
use keywright_core::sys::{Battery, PowerPlan, SysInfo, uptime_text};

use super::{SettingsView, pt, tr};
use crate::ui::assets::Lucide;
use crate::ui::menus::copy_text;
use crate::ui::widgets::{self, card, group, row};
use crate::win::app::Keywright;
use crate::win::tasks::{self, Check};
use crate::win::{net, power, shell, system};

/// What the page shows, read when it opens and on Refresh.
#[derive(Clone)]
pub(super) struct Snapshot {
    info: SysInfo,
    adapters: Vec<Adapter>,
    listeners: Vec<Listener>,
    plans: Vec<PowerPlan>,
    battery: Option<Battery>,
}

impl Snapshot {
    pub(super) fn read() -> Snapshot {
        Snapshot {
            info: system::info(),
            adapters: net::adapters(),
            listeners: net::listeners(),
            plans: power::plans(),
            battery: power::battery(),
        }
    }
}

/// A value that copies itself when clicked.
fn value(id: (&'static str, usize), text: String, cx: &App) -> Stateful<Div> {
    let t = cx.theme();
    let copy = text.clone();
    div()
        .id(id)
        .px_1p5()
        .py_0p5()
        .rounded(px(4.))
        .text_sm()
        .font_family("Cascadia Mono")
        .cursor_pointer()
        .hover(|d| d.bg(t.list_hover))
        .child(text)
        .on_click(move |_, _, cx| copy_text(copy.clone(), cx))
}

/// A thin bar for a share in percent.
fn meter(percent: u8, cx: &App) -> Div {
    let t = cx.theme();
    let color = if percent >= 90 { t.danger } else { t.primary };
    div()
        .w(px(140.))
        .h(px(6.))
        .rounded(px(3.))
        .bg(t.border)
        .child(
            div()
                .h_full()
                .rounded(px(3.))
                .bg(color)
                .w(relative(f32::from(percent.min(100)) / 100.)),
        )
}

impl SettingsView {
    pub(super) fn system(&mut self, narrow: bool, _: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        // Read again when a DNS change finished meanwhile.
        let generation = cx.global::<Keywright>().net_generation;
        if self.system_gen != generation {
            self.system_gen = generation;
            self.system = None;
        }
        let snap = self.system.get_or_insert_with(Snapshot::read).clone();
        let i = &snap.info;

        // This PC.
        let mut pc = card(cx)
            .child(row(
                tr(p, "Computer", "Computador"),
                &format!("{} {}", tr(p, "Signed in as", "Conectado como"), i.user),
                value(("sys-v", 0), i.computer.clone(), cx),
                narrow,
                cx,
            ))
            .child(row(
                "Windows",
                &uptime_text(i.uptime_secs, p),
                value(("sys-v", 1), i.windows.clone(), cx),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Processor", "Processador"),
                &format!("{} {}", i.cores, tr(p, "logical cores", "núcleos lógicos")),
                div()
                    .text_sm()
                    .whitespace_normal()
                    .max_w(px(320.))
                    .child(i.cpu.clone()),
                narrow,
                cx,
            ));
        let used = i.ram_total.saturating_sub(i.ram_free);
        let ram_pct = used
            .saturating_mul(100)
            .checked_div(i.ram_total)
            .unwrap_or(0) as u8;
        pc = pc.child(row(
            tr(p, "Memory", "Memória"),
            &i.memory_text(p),
            meter(ram_pct, cx),
            narrow,
            cx,
        ));
        for (n, d) in i.disks.iter().enumerate() {
            let letter = d.letter.clone();
            pc = pc.child(row(
                &format!("{} {}", tr(p, "Drive", "Unidade"), d.letter),
                &format!(
                    "{} · {}% {}",
                    d.text(p),
                    d.used_percent(),
                    tr(p, "used", "em uso")
                ),
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(meter(d.used_percent(), cx))
                    .child(
                        Button::new(("disk-open", n))
                            .ghost()
                            .small()
                            .icon(Lucide::FolderOpen)
                            .accessibility_label(tr(p, "Open", "Abrir"))
                            .tooltip(tr(p, "Open in Explorer", "Abrir no Explorador"))
                            .on_click(move |_, _, _| shell::open_str(&format!("{letter}\\"))),
                    ),
                narrow,
                cx,
            ));
        }

        // Network.
        let up: Vec<&Adapter> = snap
            .adapters
            .iter()
            .filter(|a| a.up && a.main_ip().is_some())
            .collect();
        let mut nw = card(cx).child(
            div()
                .p_3()
                .child(crate::ui::network::public_ip_row("sys-pub", cx)),
        );
        if up.is_empty() {
            nw = nw.child(div().px_4().py_3().child(widgets::muted(
                tr(p, "No connected adapter.", "Nenhum adaptador conectado."),
                cx,
            )));
        }
        for (n, a) in up.into_iter().enumerate() {
            let ip = a.main_ip().map(|x| x.to_string()).unwrap_or_default();
            let mut desc = a.kind.label(p).to_string();
            if let Some(g) = a.gateways.first() {
                desc.push_str(&format!(" · {} {g}", tr(p, "gateway", "gateway")));
            }
            if !a.description.is_empty() {
                desc.push_str(&format!(" · {}", a.description));
            }
            nw = nw.child(row(
                &a.name,
                &desc,
                value(("sys-ip", n), ip, cx),
                narrow,
                cx,
            ));
        }
        let open_ports = snap.listeners.len();
        let exposed = snap.listeners.iter().filter(|l| l.is_public()).count();
        let ports_desc = if p {
            format!("{open_ports} portas abertas, {exposed} acessíveis por outros PCs da rede.")
        } else {
            format!("{open_ports} open ports, {exposed} reachable from other PCs on the network.")
        };
        let check = &cx.global::<Keywright>().check;
        let last = match check {
            Check::Done(when, probe) => format!(
                "{} · {}",
                keywright_core::diag::judge(probe).title(p),
                super::ago(*when, p)
            ),
            _ => tr(
                p,
                "Tests Wi-Fi or cable, router, internet, DNS and web pages, and says where the problem is.",
                "Testa Wi-Fi ou cabo, roteador, internet, DNS e páginas, e diz onde está o problema.",
            )
            .to_string(),
        };
        let running = matches!(check, Check::Running);
        nw = nw
            .child(row(
                tr(
                    p,
                    "Is it the internet or is it me?",
                    "É a internet ou sou eu?",
                ),
                &last,
                Button::new("sys-check")
                    .primary()
                    .small()
                    .loading(running)
                    .label(tr(p, "Test", "Testar"))
                    .on_click(|_, _, cx| {
                        cx.defer(|cx| {
                            let _ = tasks::check_network(cx);
                        })
                    }),
                narrow,
                cx,
            ))
            .child(row(
                tr(p, "Network and ports window", "Janela de rede e portas"),
                &ports_desc,
                Button::new("sys-net-open")
                    .outline()
                    .small()
                    .icon(Lucide::Network)
                    .label(tr(p, "Open", "Abrir"))
                    .on_click(|_, _, cx| cx.defer(crate::ui::network::show)),
                narrow,
                cx,
            ))
            .child(row(
                tr(
                    p,
                    "Windows network settings",
                    "Configurações de rede do Windows",
                ),
                "",
                Button::new("sys-net-ms")
                    .ghost()
                    .small()
                    .label(tr(p, "Open", "Abrir"))
                    .on_click(|_, _, _| shell::open_str("ms-settings:network")),
                narrow,
                cx,
            ));

        // Power.
        let mut pw = card(cx);
        if let Some(b) = &snap.battery {
            let pct = b.percent;
            pw = pw.child(row(
                tr(p, "Battery", "Bateria"),
                &b.health_text(p).unwrap_or_else(|| {
                    tr(
                        p,
                        "Health not reported by the battery.",
                        "A bateria não informa a saúde.",
                    )
                    .to_string()
                }),
                h_flex()
                    .gap_2()
                    .items_center()
                    .child(meter(pct, cx))
                    .child(div().text_sm().child(b.status_text(p))),
                narrow,
                cx,
            ));
        }
        let plan_desc = if snap.plans.len() < 2 {
            tr(
                p,
                "Windows offers only this plan here (common on laptops with Modern Standby); the power mode in Windows Settings still works.",
                "O Windows só oferece este plano aqui (comum em notebooks com Modern Standby); o modo de energia nas Configurações do Windows continua valendo.",
            )
        } else {
            tr(
                p,
                "Click to switch. No administrator rights needed.",
                "Clique para trocar. Não precisa de administrador.",
            )
        };
        let mut plans = h_flex().gap_1().flex_wrap();
        for (n, plan) in snap.plans.iter().enumerate() {
            let id = plan.id.clone();
            plans = plans.child(
                Button::new(("plan", n))
                    .small()
                    .when(plan.active, |b| b.primary())
                    .when(!plan.active, |b| b.outline())
                    .label(plan.name.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if let Err(e) = power::set_plan(&id) {
                            crate::ui::osd::show(&e, cx);
                        }
                        this.system = None;
                        cx.notify();
                    })),
            );
        }
        pw = pw
            .child(row(
                tr(p, "Power plan", "Plano de energia"),
                plan_desc,
                plans,
                narrow,
                cx,
            ))
            .child(row(
                tr(
                    p,
                    "Windows power settings",
                    "Configurações de energia do Windows",
                ),
                "",
                Button::new("sys-power-ms")
                    .ghost()
                    .small()
                    .label(tr(p, "Open", "Abrir"))
                    .on_click(|_, _, _| shell::open_str("ms-settings:powersleep")),
                narrow,
                cx,
            ));

        let refresh = Button::new("sys-refresh")
            .ghost()
            .small()
            .icon(Lucide::RefreshCw)
            .label(tr(p, "Refresh", "Atualizar"))
            .on_click(cx.listener(|this, _, _, cx| {
                this.system = None;
                cx.notify();
            }));

        v_flex()
            .gap_5()
            .child(
                v_flex()
                    .gap_2()
                    .child(
                        h_flex()
                            .items_end()
                            .child(div().flex_1().child(group(
                                tr(p, "This PC", "Este PC"),
                                Some(tr(
                                    p,
                                    "Read on this PC when the page opens. Click a value to copy it.",
                                    "Lido neste PC quando a página abre. Clique num valor para copiar.",
                                )),
                                cx,
                            )))
                            .child(refresh),
                    )
                    .child(pc),
            )
            .child(
                v_flex()
                    .gap_2()
                    .child(group(
                        tr(p, "Network", "Rede"),
                        Some(tr(
                            p,
                            "Local addresses come from Windows. The public IP needs one request to api.ipify.org, and only when you press Show.",
                            "Os endereços locais vêm do Windows. O IP público precisa de uma consulta ao api.ipify.org, e só quando você aperta Mostrar.",
                        )),
                        cx,
                    ))
                    .child(nw),
            )
            .child(self.dns_card(&snap.adapters, narrow, cx))
            .child(
                v_flex()
                    .gap_2()
                    .child(group(tr(p, "Power", "Energia"), None, cx))
                    .child(pw),
            )
    }
}
