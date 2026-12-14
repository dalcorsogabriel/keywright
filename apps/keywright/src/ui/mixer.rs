//! Volume mixer popup (Hyper+M): device volume and one slider per app.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{ContextMenuExt as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::slider::{Slider, SliderEvent, SliderState, SliderValue};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use super::{Nav, Navigable, Popup};
use crate::ui::assets::Lucide;
use crate::win::app::Keywright;
use crate::win::audio::{self, Mixer};

struct Row {
    name: String,
    muted: bool,
    slider: Entity<SliderState>,
}

pub struct MixerView {
    mixer: Result<Mixer, String>,
    master: Entity<SliderState>,
    rows: Vec<Row>,
    /// Output and input devices, read when the popup opens.
    outputs: Vec<audio::Output>,
    inputs: Vec<audio::Output>,
    mic_muted: Option<bool>,
    _subs: Vec<Subscription>,
}

fn value(v: &SliderValue) -> f32 {
    match v {
        SliderValue::Single(x) => *x,
        SliderValue::Range(_, x) => *x,
    }
}

impl MixerView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let t = cx.global::<Keywright>().t;
        let mixer = audio::read(t.mixer_system);
        let mut subs = vec![super::intercept(window, cx)];
        let mv = mixer.as_ref().map(|m| m.volume).unwrap_or(0.0) * 100.0;
        let master = cx.new(|_| {
            SliderState::new()
                .min(0.)
                .max(100.)
                .step(1.)
                .default_value(mv)
        });
        subs.push(cx.subscribe(&master, |_, _, ev: &SliderEvent, _| {
            if let SliderEvent::Change(v) = ev {
                audio::set_master(value(v) / 100.0);
            }
        }));
        let mut rows = Vec::new();
        if let Ok(m) = &mixer {
            for s in &m.sessions {
                let slider = cx.new(|_| {
                    SliderState::new()
                        .min(0.)
                        .max(100.)
                        .step(1.)
                        .default_value(s.volume * 100.0)
                });
                let name = s.name.clone();
                let label = t.mixer_system;
                subs.push(cx.subscribe(&slider, move |_, _, ev: &SliderEvent, _| {
                    if let SliderEvent::Change(v) = ev {
                        audio::set_session(&name, label, Some(value(v) / 100.0), None);
                    }
                }));
                rows.push(Row {
                    name: s.name.clone(),
                    muted: s.muted,
                    slider,
                });
            }
        }
        super::close_on_blur(Popup::Mixer, window, cx);
        MixerView {
            mixer,
            master,
            rows,
            outputs: audio::outputs(),
            inputs: audio::inputs(),
            mic_muted: audio::mic_muted(),
            _subs: subs,
        }
    }
}

impl Navigable for MixerView {
    fn nav(&mut self, nav: Nav, _window: &mut Window, cx: &mut Context<Self>) -> bool {
        if nav == Nav::Escape {
            cx.defer(|cx| super::close(Popup::Mixer, cx));
            return true;
        }
        false
    }
}

impl Render for MixerView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let t = cx.global::<Keywright>().t;
        let _ = window;
        let (device, master_muted) = match &self.mixer {
            Ok(m) => (m.device.clone(), m.muted),
            Err(_) => (t.mixer_error.to_string(), false),
        };
        let mute_icon = |muted: bool| -> Icon {
            if muted {
                Lucide::VolumeX.into()
            } else {
                Lucide::Volume2.into()
            }
        };
        let mut body = v_flex()
            .id("mixer")
            .flex_1()
            .p_3()
            .gap_3()
            .overflow_y_scroll();
        body = body.child(
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(t.mixer_master),
                )
                .child(
                    h_flex()
                        .gap_2()
                        .child(
                            Button::new("mute-master")
                                .ghost()
                                .icon(mute_icon(master_muted))
                                .accessibility_label(if master_muted { t.unmute } else { t.mute })
                                .tooltip(if master_muted { t.unmute } else { t.mute })
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    audio::set_master_mute(!master_muted);
                                    if let Ok(m) = &mut this.mixer {
                                        m.muted = !master_muted;
                                    }
                                    cx.notify();
                                })),
                        )
                        .child(div().flex_1().child(Slider::new(&self.master)))
                        .child(
                            div()
                                .w(px(36.))
                                .text_sm()
                                .child(format!("{:.0}", value(&self.master.read(cx).value()))),
                        ),
                )
                .child(div().text_sm().truncate().child(device)),
        );
        if self.rows.is_empty() {
            body = body.child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(t.mixer_no_apps),
            );
        }
        let pt = cx.global::<Keywright>().pt();
        for (i, r) in self.rows.iter().enumerate() {
            let muted = r.muted;
            let name = r.name.clone();
            let view = cx.entity().downgrade();
            body = body.child(
                v_flex()
                    .id(("app", i))
                    .gap_1()
                    .context_menu(move |menu, _, _| session_menu(menu, view.clone(), i, muted, pt))
                    .child(div().text_sm().truncate().child(r.name.clone()))
                    .child(
                        h_flex()
                            .gap_2()
                            .child(
                                Button::new(("mute", i))
                                    .ghost()
                                    .icon(mute_icon(muted))
                                    .accessibility_label(if muted { t.unmute } else { t.mute })
                                    .tooltip(if muted { t.unmute } else { t.mute })
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        audio::set_session(
                                            &name,
                                            t.mixer_system,
                                            None,
                                            Some(!muted),
                                        );
                                        if let Some(r) = this.rows.get_mut(i) {
                                            r.muted = !muted;
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(div().flex_1().child(Slider::new(&r.slider)))
                            .child(
                                div()
                                    .w(px(36.))
                                    .text_sm()
                                    .child(format!("{:.0}", value(&r.slider.read(cx).value()))),
                            ),
                    ),
            );
        }
        let st = cx.global::<Keywright>();
        let devices = |list: &[audio::Output]| -> Vec<(String, String)> {
            list.iter()
                .map(|o| (o.id.clone(), o.name.clone()))
                .collect()
        };
        let current = |list: &[audio::Output]| -> String {
            list.iter()
                .find(|o| o.is_default)
                .map(|o| o.id.clone())
                .unwrap_or_default()
        };
        let mic_muted = self.mic_muted.unwrap_or(false);
        // Labels never wrap: the device menu next to them shrinks instead.
        let label = |s: &'static str| {
            div()
                .flex_none()
                .w(px(76.))
                .text_xs()
                .whitespace_nowrap()
                .child(s)
        };
        let footer =
            v_flex()
                .px_3()
                .py_2()
                .gap_1p5()
                .border_t_1()
                .border_color(theme.border)
                .when(self.outputs.len() > 1, |d| {
                    d.child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().flex_none().w(px(24.)).flex().justify_center().child(
                                Icon::new(Lucide::Volume2).text_color(theme.muted_foreground),
                            ))
                            .child(label(st.tr("Output", "Saída")))
                            .child(super::widgets::choice_fill(
                                "mx-out",
                                devices(&self.outputs),
                                &current(&self.outputs),
                                |id, cx| {
                                    if let Err(e) = audio::set_default_output(&id) {
                                        crate::ui::osd::show(&e, cx);
                                    }
                                    super::close(Popup::Mixer, cx);
                                },
                            )),
                    )
                })
                .when(!self.inputs.is_empty(), |d| {
                    d.child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(
                                Button::new("mx-mic")
                                    .ghost()
                                    .xsmall()
                                    .flex_none()
                                    .icon(if mic_muted {
                                        Lucide::MicOff
                                    } else {
                                        Lucide::Mic
                                    })
                                    .accessibility_label(if mic_muted {
                                        st.tr("Turn the microphone on", "Ligar o microfone")
                                    } else {
                                        st.tr("Mute the microphone", "Silenciar o microfone")
                                    })
                                    .tooltip(if mic_muted {
                                        st.tr("Turn the microphone on", "Ligar o microfone")
                                    } else {
                                        st.tr("Mute the microphone", "Silenciar o microfone")
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        if let Ok(m) = audio::toggle_mic() {
                                            this.mic_muted = Some(m);
                                        }
                                        cx.notify();
                                    })),
                            )
                            .child(label(st.tr("Microphone", "Microfone")))
                            .child(super::widgets::choice_fill(
                                "mx-in",
                                devices(&self.inputs),
                                &current(&self.inputs),
                                |id, cx| {
                                    if let Err(e) = audio::set_default_output(&id) {
                                        crate::ui::osd::show(&e, cx);
                                    }
                                    super::close(Popup::Mixer, cx);
                                },
                            )),
                    )
                });
        super::frame(cx)
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(Icon::new(Lucide::Volume2))
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(t.mixer_title)),
            )
            .child(body)
            .child(footer)
    }
}

pub fn toggle(cx: &mut App) {
    let options = super::popup_options(380., 500., cx);
    super::toggle(Popup::Mixer, options, cx, |window, cx| {
        cx.new(|cx| MixerView::new(window, cx))
    });
}

impl MixerView {
    /// Sets one app's volume (0–1) and/or mute, here and in Windows.
    fn apply(
        &mut self,
        i: usize,
        volume: Option<f32>,
        mute: Option<bool>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let system = cx.global::<Keywright>().t.mixer_system;
        let Some(r) = self.rows.get_mut(i) else {
            return;
        };
        audio::set_session(&r.name, system, volume, mute);
        if let Some(m) = mute {
            r.muted = m;
        }
        if let Some(v) = volume {
            r.slider
                .update(cx, |s, cx| s.set_value(v * 100.0, window, cx));
        }
        cx.notify();
    }
}

/// Right-click menu of an app in the mixer.
fn session_menu(
    menu: PopupMenu,
    view: WeakEntity<MixerView>,
    i: usize,
    muted: bool,
    pt: bool,
) -> PopupMenu {
    let tr = move |en: &'static str, p: &'static str| if pt { p } else { en };
    let v1 = view.clone();
    let act = move |volume: Option<f32>, mute: Option<bool>| {
        let view = v1.clone();
        move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let _ = view.update(cx, |v, cx| v.apply(i, volume, mute, window, cx));
        }
    };
    let solo = {
        let view = view.clone();
        move |only: bool| {
            let view = view.clone();
            move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
                let _ = view.update(cx, |v, cx| {
                    for j in 0..v.rows.len() {
                        let mute = only && j != i;
                        v.apply(j, None, Some(mute), window, cx);
                    }
                });
            }
        }
    };
    menu.item(
        PopupMenuItem::new(if muted {
            tr("Unmute", "Tirar o mudo")
        } else {
            tr("Mute", "Silenciar")
        })
        .icon(if muted {
            Lucide::Volume2
        } else {
            Lucide::VolumeX
        })
        .on_click(act(None, Some(!muted))),
    )
    .item(
        PopupMenuItem::new(tr(
            "Only this app (mute the others)",
            "Só este app (silenciar os outros)",
        ))
        .on_click(solo(true)),
    )
    .item(PopupMenuItem::new(tr("Unmute every app", "Tirar o mudo de todos")).on_click(solo(false)))
    .separator()
    .item(PopupMenuItem::new("100 %").on_click(act(Some(1.0), Some(false))))
    .item(PopupMenuItem::new("75 %").on_click(act(Some(0.75), Some(false))))
    .item(PopupMenuItem::new("50 %").on_click(act(Some(0.5), Some(false))))
    .item(PopupMenuItem::new("25 %").on_click(act(Some(0.25), Some(false))))
}
