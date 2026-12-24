//! The shortcut sheet: every Hyper shortcut on one screen. It appears while
//! Hyper is held alone for a moment (and goes away on release), or on demand
//! from the palette.

use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::actions::{self, Group};
use keywright_core::keyboard::Chord;

use super::{Popup, widgets};
use crate::win::app::Keywright;

pub struct Sheet {
    /// Opened by holding Hyper (closes on release) rather than on demand.
    auto: bool,
    _sub: Option<Subscription>,
}

impl super::Navigable for Sheet {
    fn nav(&mut self, nav: super::Nav, _: &mut Window, cx: &mut Context<Self>) -> bool {
        if nav == super::Nav::Escape {
            cx.defer(hide);
            return true;
        }
        false
    }
}

impl Render for Sheet {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let t = cx.theme().clone();
        let st = cx.global::<Keywright>();
        // Shortcuts limited to another app don't apply here; one limited to
        // this app hides the everywhere one on the same keys.
        let focused = st.focused_app.as_deref().unwrap_or_default();
        let here = |s: &&keywright_core::settings::Shortcut| {
            if s.app.is_empty() {
                !st.settings
                    .shortcuts
                    .iter()
                    .any(|o| o.keys == s.keys && !o.app.is_empty() && o.app == focused)
            } else {
                s.app == focused
            }
        };
        let mut entries: Vec<(Group, String, String)> = st
            .settings
            .shortcuts
            .iter()
            .filter(here)
            .filter_map(|s| {
                let c = Chord::parse(&s.keys).ok()?;
                let group = actions::find(&s.action).map_or(Group::Tools, |a| a.group);
                Some((group, st.action_label(&s.action), c.label()))
            })
            .collect();
        entries.sort_by_key(|e| (e.0 as u8, e.1.to_lowercase()));
        let groups = [
            Group::General,
            Group::Clipboard,
            Group::Windows,
            Group::Text,
            Group::Audio,
            Group::Macros,
            Group::Tools,
            Group::System,
        ];
        let columns: Vec<AnyElement> = groups
            .iter()
            .filter(|g| entries.iter().any(|e| e.0 == **g))
            .map(|g| {
                v_flex()
                    .gap_1()
                    .min_w(px(250.))
                    .child(
                        div()
                            .text_xs()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(t.primary)
                            .child(g.label(st.lang).to_uppercase()),
                    )
                    .children(entries.iter().filter(|e| e.0 == *g).map(|(_, name, keys)| {
                        h_flex()
                            .gap_2()
                            .justify_between()
                            .child(div().text_sm().truncate().child(name.clone()))
                            .child(widgets::keys(keys, cx))
                    }))
                    .into_any_element()
            })
            .collect();
        let kb = &st.settings.keyboard;
        let accents: Option<String> = (kb.accents && kb.hyper_key != "none" && !kb.advanced_file)
            .then(|| {
                kb.accent_map
                    .iter()
                    .map(|a| {
                        let first: String = a.chars.chars().take(5).collect();
                        format!("{}  {first}", keywright_core::keyboard::key_label(&a.key))
                    })
                    .collect::<Vec<_>>()
                    .join("   ·   ")
            });
        let accents_title = st.tr(
            "Accents: Hyper + Alt + letter, again for the next one",
            "Acentos: Hyper + Alt + letra, de novo para o próximo",
        );
        let title = st.tr("Hyper shortcuts", "Atalhos Hyper");
        let hint = if self.auto {
            st.tr(
                "Release Hyper to close · change them in Settings → Shortcuts",
                "Solte o Hyper para fechar · mude em Configurações → Atalhos",
            )
        } else {
            st.tr(
                "Esc to close · change them in Settings → Shortcuts",
                "Esc para fechar · mude em Configurações → Atalhos",
            )
        };
        super::frame(cx)
            .p_4()
            .gap_3()
            .child(
                h_flex()
                    .justify_between()
                    .child(
                        div()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(title),
                    )
                    .child(div().text_xs().text_color(t.muted_foreground).child(hint)),
            )
            .child(
                div()
                    .id("sheet-cols")
                    .flex()
                    .flex_wrap()
                    .gap_x_8()
                    .gap_y_4()
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(columns),
            )
            .when_some(accents, |d, a| {
                d.child(
                    v_flex()
                        .gap_1()
                        .pt_2()
                        .border_t_1()
                        .border_color(t.border)
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(t.primary)
                                .child(accents_title),
                        )
                        .child(div().text_sm().whitespace_normal().child(a)),
                )
            })
    }
}

fn options(focus: bool, cx: &App) -> WindowOptions {
    let mut o = super::popup_options(860., 520., cx);
    o.focus = focus;
    if let Some(d) = cx.primary_display() {
        let b = d.bounds();
        let w = (b.size.width - px(40.)).min(px(860.));
        let h = (b.size.height - px(80.)).min(px(520.));
        o.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(
            None,
            size(w, h),
            cx,
        )));
    }
    o
}

/// Shows the sheet. `manual`: opened on demand (takes focus, Esc closes).
pub fn show(manual: bool, cx: &mut App) {
    if super::is_open(Popup::Sheet, cx) {
        return;
    }
    super::show(Popup::Sheet, options(manual, cx), cx, move |window, cx| {
        cx.new(|cx| {
            let sub = manual.then(|| {
                super::close_on_blur(Popup::Sheet, window, cx);
                super::intercept(window, cx)
            });
            Sheet {
                auto: !manual,
                _sub: sub,
            }
        })
    });
}

pub fn toggle(cx: &mut App) {
    if super::is_open(Popup::Sheet, cx) {
        hide(cx);
    } else {
        show(true, cx);
    }
}

pub fn hide(cx: &mut App) {
    super::close(Popup::Sheet, cx);
}

/// Hyper released: close the sheet if holding Hyper opened it.
pub fn hide_auto(cx: &mut App) {
    let Some(h) = cx.global::<Keywright>().windows.get(&Popup::Sheet).copied() else {
        return;
    };
    let auto = h
        .update(cx, |view, _, cx| {
            view.downcast::<Sheet>().is_ok_and(|s| s.read(cx).auto)
        })
        .unwrap_or(true);
    if auto {
        hide(cx);
    }
}
