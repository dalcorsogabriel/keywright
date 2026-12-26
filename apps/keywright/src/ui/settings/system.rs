//! "This PC" page: the machine at a glance, power, and every system command
//! with a button.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::sys::{Battery, PowerPlan, SysInfo, uptime_text};

use super::{SettingsView, pt, st, tr};
use crate::ui::assets::Lucide;
use crate::ui::menus::copy_text;
use crate::ui::widgets::{self, card, fact, group, row};
use crate::win::{app, power, shell, system};

/// What the page shows, read when it opens and on Refresh.
#[derive(Clone)]
pub(super) struct Snapshot {
    info: SysInfo,
    plans: Vec<PowerPlan>,
    battery: Option<Battery>,
}

impl Snapshot {
    pub(super) fn read() -> Snapshot {
        Snapshot {
            info: system::info(),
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
        .rounded(crate::ui::theme::look(cx).small_radius())
        .max_w(px(270.))
        .whitespace_normal()
        .text_right()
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
        let snap = self.system.get_or_insert_with(Snapshot::read).clone();
        let i = &snap.info;

        // This PC.
        let mut pc = card(cx)
            .child(fact(
                tr(p, "Computer", "Computador"),
                &format!("{} {}", tr(p, "Signed in as", "Conectado como"), i.user),
                value(("sys-v", 0), i.computer.clone(), cx),
                narrow,
                cx,
            ))
            .child(fact(
                "Windows",
                &uptime_text(i.uptime_secs, p),
                value(("sys-v", 1), i.windows.clone(), cx),
                narrow,
                cx,
            ))
            .child(fact(
                tr(p, "Processor", "Processador"),
                &format!("{} {}", i.cores, tr(p, "logical cores", "núcleos lógicos")),
                div()
                    .text_sm()
                    .whitespace_normal()
                    .text_right()
                    .max_w(px(270.))
                    .child(i.cpu.clone()),
                narrow,
                cx,
            ));
        let used = i.ram_total.saturating_sub(i.ram_free);
        let ram_pct = used
            .saturating_mul(100)
            .checked_div(i.ram_total)
            .unwrap_or(0) as u8;
        pc = pc.child(fact(
            tr(p, "Memory", "Memória"),
            &i.memory_text(p),
            meter(ram_pct, cx),
            narrow,
            cx,
        ));
        for (n, d) in i.disks.iter().enumerate() {
            let letter = d.letter.clone();
            pc = pc.child(fact(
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

        // Power.
        let mut pw = card(cx);
        if let Some(b) = &snap.battery {
            let pct = b.percent;
            pw = pw.child(fact(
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
                tr(p, "Keep awake turns off", "Manter acordado desliga"),
                tr(
                    p,
                    "The command that keeps the PC and the screen on can end by itself. Counts from the next time you turn it on.",
                    "O comando que mantém o PC e a tela ligados pode terminar sozinho. Conta a partir da próxima vez que você ligar.",
                ),
                widgets::choice(
                    "sys-awake",
                    widgets::options(
                        p,
                        &[
                            ("0", "Only by hand", "Só na mão"),
                            ("1", "After 1 hour", "Depois de 1 hora"),
                            ("2", "After 2 hours", "Depois de 2 horas"),
                            ("4", "After 4 hours", "Depois de 4 horas"),
                            ("8", "After 8 hours", "Depois de 8 horas"),
                        ],
                    ),
                    &st(cx).general.awake_hours.to_string(),
                    |v, cx| {
                        app::update_settings(cx, |s| {
                            s.general.awake_hours = v.parse().unwrap_or(0)
                        })
                    },
                ),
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
                                tr(p, "Machine", "Máquina"),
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
                    .child(group(tr(p, "Power", "Energia"), None, cx))
                    .child(pw),
            )
    }
}
