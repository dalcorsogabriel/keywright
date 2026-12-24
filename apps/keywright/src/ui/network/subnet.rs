//! The subnet calculator: what a network contains, and how it splits.

use keywright_core::tools::{self, Subnet};

use super::*;

/// Networks listed when one is split.
const MAX_LISTED: usize = 1024;

impl NetworkView {
    pub(super) fn subnet_tab(&self, narrow: bool, cx: &mut Context<Self>) -> AnyElement {
        let p = pt(cx);
        let text = Self::text(&self.fields.subnet, cx);
        let field = div()
            .w_full()
            .child(Input::new(&self.fields.subnet).prefix(Icon::new(Lucide::Calculator).small()));
        let body = v_flex().flex_1().min_h_0().p_3().gap_3().child(field);
        let Some(net) = tools::subnet(&text) else {
            // The networks this PC is in are the ones people ask about.
            let own: Vec<String> = self
                .adapters
                .iter()
                .filter(|a| a.up)
                .flat_map(|a| &a.addresses)
                .filter(|(ip, _)| ip.is_ipv4())
                .map(|(ip, prefix)| format!("{ip}/{prefix}"))
                .take(4)
                .collect();
            return body
                .when(!text.is_empty(), |d| {
                    d.child(widgets::muted(
                        tr(
                            p,
                            "Write it as 192.168.1.10/24 or 192.168.1.10 255.255.255.0.",
                            "Escreva como 192.168.1.10/24 ou 192.168.1.10 255.255.255.0.",
                        ),
                        cx,
                    ))
                })
                .when(!own.is_empty(), |d| {
                    d.child(
                        h_flex()
                            .gap_2()
                            .flex_wrap()
                            .items_center()
                            .child(widgets::muted(tr(p, "This PC:", "Este PC:"), cx))
                            .children(own.into_iter().enumerate().map(|(i, n)| {
                                Button::new(("own-net", i))
                                    .outline()
                                    .small()
                                    .label(n.clone())
                                    .on_click(cx.listener(move |this, _, window, cx| {
                                        this.fields
                                            .subnet
                                            .update(cx, |f, cx| f.set_value(n.clone(), window, cx));
                                        cx.notify();
                                    }))
                            })),
                    )
                })
                .into_any_element();
        };
        let facts = widgets::card(cx).p_2().children(
            net.lines(p)
                .into_iter()
                .enumerate()
                .map(|(i, (label, value))| copy_line(("sub", i), label, value, cx)),
        );
        let split = self.split_card(&net, cx);
        body.child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .gap_3()
                .items_start()
                .when(narrow, |d| d.flex_col())
                .child(facts.flex_1().min_w_0())
                .child(split.flex_1().min_w_0().h_full().min_h(px(200.))),
        )
        .into_any_element()
    }

    fn split_card(&self, net: &Subnet, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let next = (net.prefix + 1).min(32);
        let to = self.split.unwrap_or(next).clamp(net.prefix, 32);
        let options: Vec<(String, String)> = (net.prefix..=32)
            .map(|n| (n.to_string(), format!("/{n}")))
            .collect();
        let me = cx.weak_entity();
        let choice = widgets::choice("split-to", options, &to.to_string(), move |v, cx| {
            let _ = me.update(cx, |this, cx| {
                this.split = v.parse().ok();
                cx.notify();
            });
        });
        let (count, list) = net.split(to, MAX_LISTED).unwrap_or_default();
        let shown = list.len();
        let mut about = if p {
            format!("{count} redes")
        } else {
            format!("{count} networks")
        };
        if (shown as u64) < count {
            about.push_str(&if p {
                format!(", {shown} na lista")
            } else {
                format!(", {shown} listed")
            });
        }
        let rows = uniform_list("net-split", shown, move |range, _, cx| {
            range
                .filter_map(|i| {
                    let n = list.get(i)?;
                    let text = format!("{}/{}", n.network(), n.prefix);
                    Some(copy_line(("split", i), &(i + 1).to_string(), text, cx))
                })
                .collect::<Vec<_>>()
        })
        .track_scroll(&self.split_scroll)
        .size_full()
        .px_2()
        .pr_4();
        widgets::card(cx)
            .child(
                h_flex()
                    .p_3()
                    .gap_2()
                    .items_center()
                    .child(div().text_sm().font_weight(FontWeight::SEMIBOLD).child(tr(
                        p,
                        "Split into",
                        "Dividir em",
                    )))
                    .child(choice)
                    .child(widgets::muted(about, cx)),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .pb_2()
                    .child(rows)
                    .child(widgets::bar("net-split-bar", &self.split_scroll)),
            )
    }
}
