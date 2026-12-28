//! The Home page: what is going on right now in blocks that also act, then a
//! switch for every part of the app.

use std::time::{Duration, Instant};

use futures::StreamExt as _;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::slider::Slider;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::clip::{Content, file_name};
use keywright_core::home::{self as model, Block, Room, Rows};
use keywright_core::macros;
use keywright_core::net::speed;
use keywright_core::rest::Rest;
use keywright_core::route::{millis, percent};
use keywright_core::usage::Via;
use keywright_core::watch::Item;
use keywright_core::zones::{self, Rect};

use super::pages::{ago, hyper_name, install_button};
use super::{Page, SettingsView, arrange, pt, st, tr};
use crate::ui::assets::Lucide;
use crate::ui::palette::action_icon;
use crate::ui::theme::{self, Hue, hex};
use crate::ui::widgets::{self, Tone, group};
use crate::ui::{backdrop, chart};
use crate::win::app::{self, Keywright};
use crate::win::live::{self, PingState};
use crate::win::pulse::{self, Pulse, Wants};
use crate::win::{audio, crash, setup, shell};

/// The address the delay is measured to, when the user turns that on: the
/// one the connection test already uses.
const FAR: &str = "1.1.1.1";

/// What the blocks show, read while the page is open.
pub(super) struct Live {
    pulse: live::Live<Pulse>,
    wants: Wants,
    delay: Option<live::Live<PingState>>,
    changed: UnboundedSender<()>,
    window: isize,
    rest: Rest,
    /// The delay is not measured: nobody looked for a while.
    resting: bool,
    _redraw: Task<()>,
}

impl Live {
    /// `wants` is known before the first look.
    fn start(wants: Wants, window: &mut Window, cx: &mut Context<SettingsView>) -> Self {
        let (changed, mut news) = unbounded();
        let redraw = cx.spawn(async move |this, cx| {
            while news.next().await.is_some() {
                while news.try_recv().is_ok() {}
                let told = this.update(cx, |this, cx| {
                    let minutes = st(cx).network.rest_minutes;
                    if this.live.as_mut().is_none_or(|l| l.seen(minutes)) {
                        cx.notify();
                    }
                });
                if told.is_err() {
                    return;
                }
                cx.background_executor()
                    .timer(Duration::from_millis(400))
                    .await;
            }
        });
        let system = cx.global::<Keywright>().t.mixer_system;
        let window = crate::ui::hwnd_of(window).unwrap_or_default();
        Live {
            pulse: pulse::start(window, system, wants.clone(), changed.clone()),
            wants,
            delay: None,
            changed,
            window,
            rest: Rest::default(),
            resting: false,
            _redraw: redraw,
        }
    }

    /// Whether someone can see the page. Stops the delay when nobody could
    /// for long; it goes on with the page.
    fn seen(&mut self, minutes: u32) -> bool {
        let hidden = crate::ui::out_of_sight(self.window);
        self.resting = self.rest.due(hidden, minutes, Instant::now());
        if self.resting {
            self.delay = None;
        }
        !hidden
    }

    /// Follows the button of the Internet block.
    fn measure(&mut self, on: bool) {
        let on = on && !self.resting;
        if on && self.delay.is_none() {
            self.delay = Some(live::ping(FAR.into(), None, self.changed.clone()));
        } else if !on {
            self.delay = None;
        }
    }
}

/// Elements in rows of the same width.
pub(super) fn grid(list: Vec<AnyElement>, per_row: usize) -> Div {
    let mut rows = v_flex().gap_2p5();
    let mut list = list.into_iter().peekable();
    while list.peek().is_some() {
        let mut row = h_flex().gap_2p5().items_stretch();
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

/// Blocks in their rows. `cell` draws one.
pub(super) fn lay(rows: &Rows, gap: Pixels, mut cell: impl FnMut(Block) -> AnyElement) -> Div {
    let mut out = v_flex().gap(gap);
    if rows.tall {
        let internet = cell(Block::Internet);
        let copies = cell(Block::Copies);
        let (sound, macros) = (cell(Block::Sound), cell(Block::Macros));
        out = out.child(
            h_flex()
                .gap(gap)
                .items_stretch()
                .child(part(5., internet))
                .child(part(
                    7.,
                    v_flex().w_full().gap(gap).child(copies).child(
                        h_flex()
                            .flex_1()
                            .gap(gap)
                            .items_stretch()
                            .child(part(7., sound))
                            .child(part(5., macros)),
                    ),
                )),
        );
    }
    out.children(rows.rows.iter().map(|row| {
        h_flex()
            .gap(gap)
            .items_stretch()
            .children(row.iter().map(|(b, w)| part(*w, cell(*b))))
    }))
}

/// A share of a row, in twelfths.
fn part(twelfths: f32, e: impl IntoElement) -> Div {
    div()
        .flex()
        .flex_basis(relative(twelfths / 12.))
        .flex_shrink(1.)
        .min_w_0()
        .child(e)
}

fn run(action: &'static str) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    move |_, _, cx| cx.defer(move |cx| app::run_reported(action, Via::Menu, cx))
}

/// A small icon button of a block.
fn tool(id: &'static str, icon: Lucide, name: &'static str) -> Button {
    Button::new(id)
        .ghost()
        .small()
        .icon(icon)
        .accessibility_label(name)
        .tooltip(name)
}

/// The keys of a command, which also open it.
fn open_keys(action: &'static str, name: &'static str, cx: &App) -> Stateful<Div> {
    let keys = cx.global::<Keywright>().keys_label_for(action);
    div()
        .id(action)
        .role(Role::Button)
        .aria_label(name)
        .flex_shrink_0()
        .cursor_pointer()
        .hover(|d| d.opacity(0.8))
        .child(match keys {
            Some(k) => widgets::keys(&k, cx),
            None => div().p_1().child(
                Icon::new(Lucide::ExternalLink)
                    .with_size(px(14.))
                    .text_color(cx.theme().muted_foreground),
            ),
        })
        .tooltip(move |window, cx| Tooltip::new(name).build(window, cx))
        .on_click(run(action))
}

fn quiet(text: impl Into<SharedString>, cx: &App) -> Div {
    widgets::muted(text, cx).font_features(theme::tabular())
}

/// One module with its switch.
struct Module {
    title: &'static str,
    icon: Lucide,
    hue: Hue,
    keys: Option<String>,
    page: Page,
    on: bool,
    set: fn(&mut keywright_core::settings::Settings, bool),
}

impl SettingsView {
    /// A block: its icon and name open the page that sets it up.
    #[allow(clippy::too_many_arguments)]
    fn block(
        &self,
        icon: Lucide,
        hue: Hue,
        title: &'static str,
        under: Option<String>,
        page: Page,
        right: impl IntoElement,
        cx: &mut Context<Self>,
    ) -> Div {
        let head = h_flex()
            .gap_2()
            .items_center()
            .child(
                h_flex()
                    .id(SharedString::from(format!("block-{title}")))
                    .role(Role::Button)
                    .aria_label(title)
                    .flex_1()
                    .min_w_0()
                    .gap_2()
                    .items_center()
                    .cursor_pointer()
                    .child(widgets::chip(icon, hue, 24.))
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_sm()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .children(under.map(|u| quiet(u, cx).flex_1().min_w_0().truncate()))
                    .on_click(cx.listener(move |this, _, _, cx| this.go(page, cx))),
            )
            .child(right);
        widgets::card(cx).h_full().p_3().gap_2p5().child(head)
    }

    fn internet(&mut self, tall: bool, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let measuring = st(cx).network.home_delay;
        let Some(live) = &mut self.live else {
            return div();
        };
        live.measure(measuring);
        let (link, down, up, log) = live
            .pulse
            .read(|x| (x.link.clone(), x.down, x.up, x.log.clone()));
        let delay = live
            .delay
            .as_ref()
            .map(|d| d.read(|x| (x.stats.clone(), x.error.is_some() && x.ip.is_none())));
        let toggle = tool(
            "home-measure",
            if measuring {
                Lucide::Pause
            } else {
                Lucide::Activity
            },
            if measuring {
                tr(p, "Stop measuring the delay", "Parar de medir a latência")
            } else {
                tr(
                    p,
                    "Measure the delay: pings 1.1.1.1 once a second while this page is open",
                    "Medir a latência: faz ping no 1.1.1.1 uma vez por segundo com esta página aberta",
                )
            },
        )
        .on_click(move |_, _, cx| {
            app::update_settings(cx, |s| s.network.home_delay = !measuring)
        });
        let more = tool(
            "home-net",
            Lucide::Route,
            tr(p, "Network tools", "Ferramentas de rede"),
        )
        .on_click(cx.listener(|this, _, _, cx| this.go(Page::Network, cx)));
        let name = match &link {
            Some((name, _)) => name.clone(),
            None => tr(p, "not connected", "sem conexão").to_string(),
        };
        let block = self.block(
            Lucide::Globe,
            Hue::Network,
            "Internet",
            Some(name),
            Page::Network,
            h_flex().child(toggle).child(more),
            cx,
        );
        let (value, unit, under, data, top);
        let (d, du) = speed(down);
        let (u, uu) = speed(up);
        match delay {
            Some((stats, failed)) => {
                value = match stats.last {
                    Some(ms) => millis(Some(ms as f32)),
                    None => "–".into(),
                };
                unit = "ms";
                under = if failed {
                    tr(p, "no answer", "sem resposta").to_string()
                } else {
                    format!(
                        "{} {} · jitter {} ms",
                        tr(p, "loss", "perda"),
                        percent(stats.loss()),
                        millis(stats.jitter())
                    )
                };
                data = stats
                    .recent
                    .iter()
                    .map(|v| v.map(|x| x as f32))
                    .collect::<Vec<_>>();
            }
            None => {
                value = d.clone();
                unit = du;
                under = tr(p, "download now", "download agora").to_string();
                data = log.iter().map(|v| Some(*v)).collect::<Vec<_>>();
            }
        }
        top = {
            let n = data.len().saturating_sub(pulse::LOG);
            let most = data[n..].iter().flatten().copied().fold(0., f32::max);
            // Air above the line; a quiet network stays a quiet line.
            (most * 1.25).max(if measuring { 5. } else { 20_000. })
        };
        let arrow = |up: bool, v: String, unit: &str| {
            h_flex()
                .gap_1()
                .items_center()
                .child(
                    Icon::new(if up {
                        Lucide::ArrowUp
                    } else {
                        Lucide::ArrowDown
                    })
                    .with_size(px(13.))
                    .text_color(theme::look(cx).accent_text()),
                )
                .child(quiet(format!("{v} {unit}"), cx))
        };
        block
            .child(
                v_flex()
                    .child(widgets::big(value, unit, cx))
                    .child(quiet(under, cx)),
            )
            .child(
                chart::draw(data, pulse::LOG, top, cx)
                    .flex_1()
                    .min_h(px(if tall { 84. } else { 60. })),
            )
            .child(
                h_flex()
                    .gap_4()
                    .child(arrow(false, d, du))
                    .child(arrow(true, u, uu)),
            )
    }

    fn copies(&self, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let shown = k.settings.general.home_copies;
        let on = k.settings.clipboard.enabled && !k.capture_paused;
        let items: Vec<_> = k
            .history
            .items
            .iter()
            .take(3)
            .map(|i| {
                let icon = match &i.content {
                    Content::Image { .. } => Lucide::Image,
                    Content::Files(_) => Lucide::FileText,
                    _ if i.title().starts_with("http") => Lucide::Globe,
                    _ => Lucide::Type,
                };
                (i.id, icon, i.title(), ago(i.time, p))
            })
            .collect();
        let hide = tool(
            "home-hide",
            if shown { Lucide::EyeOff } else { Lucide::Eye },
            if shown {
                tr(p, "Hide the copies here", "Esconder as cópias aqui")
            } else {
                tr(p, "Show the copies here", "Mostrar as cópias aqui")
            },
        )
        .on_click(move |_, _, cx| app::update_settings(cx, |s| s.general.home_copies = !shown));
        let keys = open_keys(
            "clipboard.open",
            tr(p, "Open the history", "Abrir o histórico"),
            cx,
        );
        let block = self.block(
            Lucide::Clipboard,
            Hue::Text,
            tr(p, "Latest copies", "Últimas cópias"),
            None,
            Page::Clipboard,
            h_flex().gap_1p5().items_center().child(hide).child(keys),
            cx,
        );
        let empty = if !on {
            Some(tr(
                p,
                "The history is off: nothing new is kept.",
                "O histórico está desligado: nada novo é guardado.",
            ))
        } else if !shown {
            Some(tr(p, "Hidden.", "Escondidas."))
        } else if items.is_empty() {
            Some(tr(
                p,
                "What you copy shows up here.",
                "O que você copiar aparece aqui.",
            ))
        } else {
            None
        };
        if let Some(text) = empty.filter(|_| items.is_empty() || !shown) {
            return block.child(div().px_1().py_2().child(quiet(text, cx)));
        }
        let t = cx.theme();
        let tip = tr(p, "Click to copy again", "Clique para copiar de novo");
        block.child(
            v_flex()
                .gap_0p5()
                .children(items.into_iter().map(|(id, icon, title, age)| {
                    h_flex()
                        .id(("copy", id as usize))
                        .role(Role::Button)
                        .aria_label(title.clone())
                        .px_2()
                        .py_1p5()
                        .gap_2p5()
                        .items_center()
                        .rounded(theme::look(cx).small_radius())
                        .bg(t.foreground.opacity(0.035))
                        .cursor_pointer()
                        .hover(|d| d.bg(t.list_hover))
                        .active(|d| d.bg(t.list_active))
                        .child(
                            Icon::new(icon)
                                .with_size(px(15.))
                                .text_color(t.muted_foreground),
                        )
                        .child(div().flex_1().min_w_0().truncate().text_sm().child(title))
                        .child(quiet(age, cx).flex_shrink_0())
                        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                        .on_click(move |_, _, cx| {
                            cx.defer(move |cx| {
                                let k = cx.global::<Keywright>();
                                let Some(content) = k.history.get(id).map(|i| i.content.clone())
                                else {
                                    return;
                                };
                                let said = k.tr("Copied", "Copiado");
                                app::copy_content(content, cx);
                                crate::ui::osd::show(said, cx);
                            })
                        })
                })),
        )
    }

    fn sound(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let (mixer, mic, ready) = self
            .live
            .as_ref()
            .map(|l| l.pulse.read(|x| (x.mixer.clone(), x.mic_muted, x.ready)))
            .unwrap_or_default();
        let me = cx.weak_entity();
        let mic_button = mic.map(|muted| {
            let me = me.clone();
            tool(
                "home-mic",
                if muted { Lucide::MicOff } else { Lucide::Mic },
                if muted {
                    tr(
                        p,
                        "Microphone is muted: turn it on",
                        "Microfone mudo: ligar",
                    )
                } else {
                    tr(p, "Mute the microphone", "Silenciar o microfone")
                },
            )
            .on_click(move |_, _, cx| {
                let me = me.clone();
                cx.defer(move |cx| {
                    app::run_reported("audio.mic_mute", Via::Menu, cx);
                    let _ = me.update(cx, |v, cx| {
                        if let Some(l) = &v.live {
                            l.pulse.edit(|x| x.mic_muted = audio::mic_muted());
                        }
                        cx.notify();
                    });
                })
            })
        });
        let keys = open_keys("audio.mixer", tr(p, "Open the mixer", "Abrir o mixer"), cx);
        let block = self.block(
            Lucide::Volume2,
            Hue::Sound,
            tr(p, "Sound", "Som"),
            None,
            Page::Audio,
            h_flex()
                .gap_1p5()
                .items_center()
                .children(mic_button)
                .child(keys),
            cx,
        );
        let Some(m) = mixer else {
            let text = if ready {
                tr(p, "No sound device.", "Sem dispositivo de som.")
            } else {
                "…"
            };
            return block.child(div().px_1().py_2().child(quiet(text, cx)));
        };
        // The whole PC first, then what is playing.
        let system = cx.global::<Keywright>().t.mixer_system;
        let mut lines = vec![(None, m.volume, m.muted)];
        lines.extend(
            m.sessions
                .iter()
                .filter(|s| s.name != system)
                .chain(m.sessions.iter().filter(|s| s.name == system))
                .take(2)
                .map(|s| (Some(s.name.clone()), s.volume, s.muted)),
        );
        let mut list = v_flex().gap_1();
        let me_too = me.clone();
        for (i, (name, volume, muted)) in lines.into_iter().enumerate() {
            let label = name
                .clone()
                .unwrap_or_else(|| tr(p, "Everything", "Tudo").to_string());
            let (me, who) = (me.clone(), name.clone());
            let state = widgets::slide_state(
                format!("home-{label}"),
                volume * 100.,
                (0., 100.),
                move |v, _, cx| {
                    match &who {
                        None => audio::set_master(v / 100.),
                        Some(n) => audio::set_session(n, system, Some(v / 100.), None),
                    }
                    let _ = me.update(cx, |s, cx| {
                        if let Some(l) = &s.live {
                            l.pulse
                                .edit(|x| heard(x, who.as_deref(), |a, _| *a = v / 100.));
                        }
                        cx.notify();
                    });
                },
                window,
                cx,
            );
            let (me, who) = (me_too.clone(), name);
            list = list.child(
                h_flex()
                    .gap_1p5()
                    .items_center()
                    .child(
                        Button::new(("home-mute", i))
                            .ghost()
                            .xsmall()
                            .icon(if muted {
                                Lucide::VolumeX
                            } else {
                                Lucide::Volume2
                            })
                            .accessibility_label(tr(p, "Mute", "Silenciar"))
                            .tooltip(tr(p, "Mute", "Silenciar"))
                            .on_click(move |_, _, cx| {
                                match &who {
                                    None => audio::set_master_mute(!muted),
                                    Some(n) => audio::set_session(n, system, None, Some(!muted)),
                                }
                                let _ = me.update(cx, |s, cx| {
                                    if let Some(l) = &s.live {
                                        l.pulse
                                            .edit(|x| heard(x, who.as_deref(), |_, m| *m = !muted));
                                    }
                                    cx.notify();
                                });
                            }),
                    )
                    .child(div().w(px(64.)).text_xs().truncate().child(label))
                    .child(div().flex_1().min_w_0().child(Slider::new(&state)))
                    .child(
                        quiet(format!("{:.0}", volume * 100.), cx)
                            .w(px(24.))
                            .text_right(),
                    ),
            );
        }
        block.child(list)
    }

    fn macros_block(&self, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let (recording, playing) = (k.recording, k.playing);
        let last = k.last_macro.as_deref().and_then(|n| k.macros.get(n));
        let (name, about) = match last {
            Some(m) => (
                m.name.clone(),
                format!(
                    "{} {} · {:.1} s",
                    m.steps.len(),
                    tr(p, "steps", "passos"),
                    macros::duration_ms(m) as f32 / 1000.
                ),
            ),
            None => (
                tr(p, "None yet", "Nenhuma ainda").to_string(),
                tr(
                    p,
                    "Record the keys and clicks you repeat.",
                    "Grave as teclas e cliques que você repete.",
                )
                .to_string(),
            ),
        };
        let has = last.is_some();
        let on = k.settings.macros.enabled;
        let record = Button::new("home-record")
            .small()
            .map(|b| {
                if recording {
                    b.danger()
                        .icon(Lucide::Square)
                        .label(tr(p, "Stop", "Parar"))
                } else {
                    b.primary()
                        .icon(Lucide::Circle)
                        .label(tr(p, "Record", "Gravar"))
                }
            })
            .on_click(run("macro.record_toggle"));
        let play = Button::new("home-play")
            .outline()
            .small()
            .icon(if playing {
                Lucide::Square
            } else {
                Lucide::Play
            })
            .accessibility_label(tr(p, "Play the last one", "Tocar a última"))
            .tooltip(tr(p, "Play the last one", "Tocar a última"))
            .on_click(run(if playing {
                "macro.stop"
            } else {
                "macro.play_last"
            }));
        self.block(
            Lucide::Play,
            Hue::Macros,
            "Macros",
            None,
            Page::Macros,
            div(),
            cx,
        )
        .child(
            v_flex()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::MEDIUM)
                        .truncate()
                        .child(if recording {
                            tr(p, "Recording…", "Gravando…").to_string()
                        } else {
                            name
                        }),
                )
                .child(quiet(about, cx)),
        )
        .child(
            h_flex()
                .gap_1p5()
                .when(on, |d| {
                    d.child(record).when(has && !recording, |d| d.child(play))
                })
                .when(!on, |d| {
                    d.child(quiet(tr(p, "Turned off", "Desligadas"), cx))
                }),
        )
    }

    fn windows_block(&self, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let w = &st(cx).windows;
        let on = w.enabled;
        let modifier = match w.modifier.as_str() {
            "win" => "Win",
            "lalt+win" => "Alt + Win",
            _ => "Alt",
        };
        let layout = zones::layout(&w.zones, Rect::new(0, 0, 1000, 300), 0);
        let l = theme::look(cx);
        let picture = div()
            .relative()
            .w_full()
            .h(px(58.))
            .when(!on, |d| d.opacity(0.4))
            .children(layout.into_iter().enumerate().map(|(i, r)| {
                div()
                    .absolute()
                    .left(relative(r.x as f32 / 1000.))
                    .top(relative(r.y as f32 / 300.))
                    .w(relative(r.w as f32 / 1000.))
                    .h(relative(r.h as f32 / 300.))
                    .p(px(2.))
                    .child(div().size_full().rounded(px(5.)).map(|d| {
                        if i == 0 {
                            d.bg(l.gradient())
                        } else {
                            d.bg(l.quiet())
                        }
                    }))
            }));
        self.block(
            Lucide::AppWindow,
            Hue::Windows,
            tr(p, "Windows", "Janelas"),
            None,
            Page::Windows,
            widgets::switch("home-windows", on, |v, cx| {
                app::update_settings(cx, |s| s.windows.enabled = v)
            })
            .accessibility_label(tr(
                p,
                "Move windows with the mouse",
                "Mover janelas com o mouse",
            )),
            cx,
        )
        .child(picture)
        .child(quiet(
            format!(
                "{modifier} + {}",
                tr(p, "drag any point", "arrastar qualquer ponto")
            ),
            cx,
        ))
    }

    fn shelf_block(&self, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let files = k.shelf.clone();
        let more = files.len().saturating_sub(2);
        let keys = open_keys(
            "shelf.toggle",
            tr(p, "Open the shelf", "Abrir a prateleira"),
            cx,
        );
        let block = self
            .block(
                Lucide::Layers,
                Hue::Files,
                tr(p, "Shelf", "Prateleira"),
                (more > 0).then(|| format!("+{more}")),
                Page::Search,
                keys,
                cx,
            )
            .drag_over::<ExternalPaths>(|d, _, _, cx| d.bg(cx.theme().drop_target))
            .on_drop(|paths: &ExternalPaths, _, cx| {
                let list = paths
                    .paths()
                    .iter()
                    .map(|p| p.display().to_string())
                    .collect();
                app::shelf_add(list, cx);
            });
        if files.is_empty() {
            return block.child(div().px_1().py_2().child(quiet(
                tr(
                    p,
                    "Drop files here to keep them at hand.",
                    "Solte arquivos aqui para deixar à mão.",
                ),
                cx,
            )));
        }
        let t = cx.theme();
        let tip = tr(p, "Click to open", "Clique para abrir");
        block.child(
            v_flex()
                .gap_0p5()
                .children(files.into_iter().take(2).enumerate().map(|(i, f)| {
                    h_flex()
                        .id(("home-file", i))
                        .role(Role::Button)
                        .px_2()
                        .py_1p5()
                        .gap_2()
                        .items_center()
                        .rounded(theme::look(cx).small_radius())
                        .bg(t.foreground.opacity(0.035))
                        .cursor_pointer()
                        .hover(|d| d.bg(t.list_hover))
                        .child(
                            Icon::new(Lucide::FileText)
                                .with_size(px(15.))
                                .text_color(t.muted_foreground),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_sm()
                                .child(file_name(&f).to_string()),
                        )
                        .tooltip(move |window, cx| Tooltip::new(tip).build(window, cx))
                        .on_click(move |_, _, _| shell::open_str(&f))
                })),
        )
    }

    fn pc_block(&self, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let (battery, cpu, memory) = self
            .live
            .as_ref()
            .map(|l| l.pulse.read(|x| (x.battery.clone(), x.cpu, x.memory)))
            .unwrap_or_default();
        let block = self.block(
            Lucide::Monitor,
            Hue::Pc,
            tr(p, "This PC", "Este PC"),
            None,
            Page::System,
            div(),
            cx,
        );
        let load = cpu.map_or("–".into(), |c| c.to_string());
        let (value, state, share, rest) = match battery {
            Some(b) => (
                b.percent.to_string(),
                if b.on_ac {
                    tr(p, "battery, plugged in", "bateria, na tomada")
                } else {
                    tr(p, "battery", "bateria")
                },
                b.percent,
                format!(
                    "{} {load}% · {} {memory}%",
                    tr(p, "Processor", "Processador"),
                    tr(p, "memory", "memória")
                ),
            ),
            None => (
                load,
                tr(p, "processor", "processador"),
                cpu.unwrap_or(0),
                format!("{} {memory}%", tr(p, "Memory", "Memória")),
            ),
        };
        block
            .child(
                h_flex()
                    .gap_2()
                    .items_baseline()
                    .child(widgets::big(value, "%", cx))
                    .child(quiet(state, cx).flex_1().min_w_0().truncate()),
            )
            .child(chart::meter(f32::from(share) / 100., 7., cx))
            .child(quiet(rest, cx))
    }

    /// Reads what the blocks on the page need, and only that.
    fn follow(&mut self, rows: &Rows, window: &mut Window, cx: &mut Context<Self>) {
        let has = |b: Block| {
            rows.rows.iter().flatten().any(|(x, _)| *x == b)
                || rows.tall
                    && matches!(
                        b,
                        Block::Internet | Block::Copies | Block::Sound | Block::Macros
                    )
        };
        let (net, sound, pc) = (has(Block::Internet), has(Block::Sound), has(Block::Pc));
        if !(net || sound || pc) {
            self.live = None;
            return;
        }
        match &mut self.live {
            Some(live) => {
                live.wants.set(net, sound, pc);
                if !net {
                    live.measure(false);
                }
            }
            None => {
                let wants = Wants::default();
                wants.set(net, sound, pc);
                self.live = Some(Live::start(wants, window, cx));
            }
        }
    }

    pub(super) fn home(
        &mut self,
        narrow: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        if self.arranging {
            return self.arrange(narrow, cx);
        }
        let p = pt(cx);
        let wide = self.room >= 700.;
        let cfg = st(cx).home.clone();
        let rows = model::rows(
            &model::read(&cfg.blocks),
            match (wide, narrow) {
                (true, _) => Room::Wide,
                (_, false) => Room::Two,
                _ => Room::One,
            },
        );
        self.follow(&rows, window, cx);
        let turn = self.turns;
        let mut out = v_flex().gap_3();

        // Things that need attention first.
        let k = cx.global::<Keywright>();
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
        if k.store.locked() {
            alerts.push(
                v_flex()
                    .gap_2()
                    .child(widgets::note(
                        tr(
                            p,
                            "The encrypted files were made on another PC or Windows account and cannot be opened here. Until you begin new ones, the history, macros and shelf are not saved. The old files are kept.",
                            "Os arquivos criptografados foram feitos em outro PC ou conta do Windows e não abrem aqui. Até começar novos, o histórico, as macros e a prateleira não são salvos. Os arquivos antigos ficam guardados.",
                        ),
                        Tone::Warning,
                        cx,
                    ))
                    .child(
                        h_flex().child(
                            Button::new("vault-new")
                                .outline()
                                .small()
                                .icon(Lucide::KeyRound)
                                .label(tr(p, "Begin new files", "Começar arquivos novos"))
                                .on_click(|_, _, cx| {
                                    if let Err(e) = app::start_over(cx) {
                                        crate::ui::osd::show(&e, cx);
                                    }
                                }),
                        ),
                    ),
            );
        }
        if let Some(e) = k.config_error() {
            let msg = if p {
                format!(
                    "Há um erro em um arquivo de configuração. O Keywright usa a última versão boa e guardou a sua ao lado, com “broken” no nome.\n{e}"
                )
            } else {
                format!(
                    "There is a mistake in a settings file. Keywright uses the last good version and kept yours next to it, with “broken” in its name.\n{e}"
                )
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

        // The key everything starts with, and the two lists of everything.
        let k = cx.global::<Keywright>();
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
                .items_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Hyper =")
                .child(widgets::keys(&hyper, cx))
                .child(widgets::why("home-hyper", &about_hyper, cx))
        });
        let opener = |action: &'static str, icon: Lucide, name: &'static str| {
            let keys = cx.global::<Keywright>().keys_label_for(action);
            let t = cx.theme();
            h_flex()
                .id(SharedString::from(format!("go-{action}")))
                .role(Role::Button)
                .aria_label(name)
                .gap_2()
                .px_2()
                .py_1()
                .items_center()
                .rounded(theme::look(cx).small_radius())
                .cursor_pointer()
                .hover(|d| d.bg(t.list_hover))
                .child(
                    Icon::new(icon)
                        .with_size(px(15.))
                        .text_color(theme::look(cx).accent_text()),
                )
                .child(div().text_sm().child(name))
                .children(keys.map(|k| widgets::keys(&k, cx)))
                .on_click(run(action))
        };
        let line = cfg.hyper_line.then(|| {
            h_flex()
                .flex_wrap()
                .gap_x_3()
                .gap_y_1()
                .px_1()
                .items_center()
                .children(hyper_line)
                .child(div().flex_1())
                .child(opener(
                    "palette.open",
                    Lucide::Command,
                    tr(p, "Commands", "Comandos"),
                ))
                .child(opener(
                    "help.cheatsheet",
                    Lucide::Keyboard,
                    tr(p, "All shortcuts", "Todos os atalhos"),
                ))
        });
        out = out.children(line);

        let mut order = 0;
        let tall = rows.tall;
        let blocks = lay(&rows, if wide { px(12.) } else { px(10.) }, |b| {
            let e = match b {
                Block::Internet => self.internet(tall, cx),
                Block::Copies => self.copies(cx),
                Block::Sound => self.sound(window, cx),
                Block::Macros => self.macros_block(cx),
                Block::Windows => self.windows_block(cx),
                Block::Shelf => self.shelf_block(cx),
                Block::Pc => self.pc_block(cx),
                Block::Servers => self.servers_block(cx),
                Block::Commands => self.commands_block(cx),
            };
            order += 1;
            backdrop::enter(
                SharedString::from(format!("block-{turn}-{}", b.id())),
                e.w_full(),
                order - 1,
                cx,
            )
            .into_any_element()
        });
        out.child(blocks).when(cfg.switches, |d| {
            d.child(
                v_flex()
                    .gap_2()
                    .pt_2()
                    .child(group(tr(p, "On and off", "Ligar e desligar"), None, cx))
                    .child(self.modules(narrow, cx)),
            )
        })
    }

    /// The servers being watched.
    fn servers_block(&self, cx: &mut Context<Self>) -> Div {
        const SHOWN: usize = 4;
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let cfg = &k.settings.network.watch;
        let on = cfg.enabled && !cfg.items.is_empty();
        let up = |i: &Item| k.watch.state(&i.target).and_then(|s| s.up);
        // What is down comes first.
        let mut items: Vec<&Item> = cfg.items.iter().collect();
        items.sort_by_key(|i| up(i) != Some(false));
        let more = items.len().saturating_sub(SHOWN);
        let count = items.iter().filter(|i| up(i) == Some(true)).count();
        let under = on.then(|| {
            if k.watch.offline {
                tr(p, "this PC is offline", "este PC está sem rede").to_string()
            } else {
                format!("{count}/{}", items.len())
            }
        });
        let rows: Vec<(String, Option<bool>, String)> = items
            .iter()
            .take(SHOWN)
            .map(|i| {
                let last = k.watch.state(&i.target).and_then(|s| s.last.clone());
                let value = match (up(i), last) {
                    (Some(false), _) => tr(p, "down", "fora do ar").to_string(),
                    (_, Some(Ok(ms))) => format!("{ms} ms"),
                    _ => "–".into(),
                };
                (i.label().to_string(), up(i), value)
            })
            .collect();
        let keys = open_keys(
            "network.watch",
            tr(p, "Open the servers", "Abrir os servidores"),
            cx,
        );
        let block = self.block(
            Lucide::Radar,
            Hue::Network,
            arrange::name(Block::Servers, p),
            under,
            Page::Network,
            keys,
            cx,
        );
        if !on {
            return block.child(div().px_1().py_2().child(quiet(
                tr(
                    p,
                    "Add a server to know when it stops answering.",
                    "Adicione um servidor para saber quando ele parar de responder.",
                ),
                cx,
            )));
        }
        let t = cx.theme();
        block.child(
            v_flex()
                .gap_1()
                .children(rows.into_iter().map(|(name, up, value)| {
                    let dot = match up {
                        Some(true) => t.success,
                        Some(false) => t.danger,
                        None => t.muted_foreground,
                    };
                    h_flex()
                        .gap_2()
                        .px_1()
                        .items_center()
                        .child(div().flex_none().size(px(7.)).rounded_full().bg(dot))
                        .child(div().flex_1().min_w_0().truncate().text_sm().child(name))
                        .child(quiet(value, cx).flex_none())
                }))
                .when(more > 0, |d| d.child(quiet(format!("+{more}"), cx).px_1())),
        )
    }

    /// Commands to click: the chosen ones, or the most used.
    fn commands_block(&self, cx: &mut Context<Self>) -> Div {
        const MOST_USED: usize = 6;
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let mut ids = k.settings.home.commands.clone();
        if ids.is_empty() {
            let today = (app::now_secs() / 86_400) as u32;
            ids = k
                .usage
                .totals(today, 30)
                .into_iter()
                .map(|(id, _)| id)
                // Counted without the name they need.
                .filter(|id| arrange::fits(id) && !matches!(id.as_str(), "desk.restore"))
                .take(MOST_USED)
                .collect();
        }
        let buttons: Vec<(String, String, Option<String>)> = ids
            .into_iter()
            .map(|id| {
                let (label, keys) = (k.action_label(&id), k.keys_label_for(&id));
                (id, label, keys)
            })
            .collect();
        let block = self.block(
            Lucide::Command,
            Hue::Keyboard,
            arrange::name(Block::Commands, p),
            None,
            Page::Shortcuts,
            div(),
            cx,
        );
        if buttons.is_empty() {
            return block.child(div().px_1().py_2().child(quiet(
                tr(
                    p,
                    "What you use most shows up here; or choose it with Customize.",
                    "O que você mais usa aparece aqui; ou escolha em Personalizar.",
                ),
                cx,
            )));
        }
        block.child(
            h_flex()
                .flex_wrap()
                .gap_1p5()
                .children(
                    buttons
                        .into_iter()
                        .enumerate()
                        .map(|(i, (id, label, keys))| {
                            Button::new(("home-cmd", i))
                                .outline()
                                .small()
                                .icon(action_icon(&id))
                                .label(label)
                                .when_some(keys, |b, k| b.tooltip(k))
                                .on_click(move |_, _, cx| {
                                    let id = id.clone();
                                    cx.defer(move |cx| app::run_reported(&id, Via::Menu, cx));
                                })
                        }),
                ),
        )
    }

    /// Every part of the app: a click configures, the switch turns off.
    fn modules(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let k = cx.global::<Keywright>();
        let keys = |id: &str| k.keys_label_for(id);
        let s = &k.settings;
        let list: Vec<Module> = vec![
            Module {
                title: tr(p, "Windows", "Janelas"),
                icon: Lucide::AppWindow,
                hue: Hue::Windows,
                keys: None,
                page: Page::Windows,
                on: s.windows.enabled,
                set: |s, v| s.windows.enabled = v,
            },
            Module {
                title: tr(p, "Copies", "Cópias"),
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
                title: tr(p, "Files", "Arquivos"),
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
                title: tr(p, "Servers", "Servidores"),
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
        let t = cx.theme().clone();
        let tiles: Vec<AnyElement> = list
            .into_iter()
            .enumerate()
            .map(|(i, m)| {
                let (page, set) = (m.page, m.set);
                h_flex()
                    .id(("module", i))
                    .role(Role::Button)
                    .aria_label(m.title)
                    .flex_1()
                    .min_w_0()
                    .gap_2p5()
                    .px_2p5()
                    .py_2()
                    .items_center()
                    .rounded(theme::look(cx).small_radius())
                    .border_1()
                    .border_color(theme::look(cx).edge())
                    .bg(theme::look(cx).card())
                    .cursor_pointer()
                    .hover(|d| d.border_color(hex(theme::look(cx).c.accent).opacity(0.6)))
                    .when(!m.on, |d| d.opacity(0.72))
                    .child(widgets::chip(m.icon, m.hue, 26.))
                    .child(
                        v_flex()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .text_sm()
                                    .truncate()
                                    .font_weight(FontWeight::MEDIUM)
                                    .child(m.title),
                            )
                            .children(m.keys.map(|k| {
                                div()
                                    .text_xs()
                                    .truncate()
                                    .text_color(t.muted_foreground)
                                    .child(k)
                            })),
                    )
                    .child(
                        // The switch is not a click on the tile.
                        div()
                            .id(("module-on", i))
                            .occlude()
                            .flex_shrink_0()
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
        grid(tiles, if narrow { 2 } else { 4 })
    }
}

/// Puts a volume the user just set into what the page shows, before the
/// next look at the real one. `who` is an app; None = the whole PC.
fn heard(x: &mut Pulse, who: Option<&str>, f: impl FnOnce(&mut f32, &mut bool)) {
    let Some(m) = &mut x.mixer else { return };
    match who {
        None => f(&mut m.volume, &mut m.muted),
        Some(n) => {
            if let Some(s) = m.sessions.iter_mut().find(|s| s.name == n) {
                f(&mut s.volume, &mut s.muted);
            }
        }
    }
}
