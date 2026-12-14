//! Command palette (Hyper+Space by default): every command, app shortcut,
//! installed app, macro, snippet and settings page in one search box, plus
//! a calculator ("12*7+3" → Enter copies 87).

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::actions::{ACTIONS, Group};
use keywright_core::clip::Content;
use keywright_core::{calc, fuzzy};

use super::settings::Page;
use super::{Nav, Navigable, Popup, widgets};
use crate::ui::assets::Lucide;
use crate::win::app::{self, Keywright};

#[derive(Clone)]
struct Entry {
    /// Action id run on Enter.
    action: String,
    label: String,
    detail: String,
    icon: Icon,
    keys: Option<String>,
    /// Lower rank sorts first when the query is empty.
    rank: u8,
}

pub struct Palette {
    input: Entity<InputState>,
    entries: Vec<Entry>,
    apps_seen: usize,
    shown: Vec<usize>,
    /// Calculator result for the current query.
    calc: Option<String>,
    selected: usize,
    scroll: ScrollHandle,
    _subs: Vec<Subscription>,
}

fn group_icon(g: Group) -> Icon {
    match g {
        Group::General => IconName::Settings.into(),
        Group::Clipboard => Lucide::Clipboard.into(),
        Group::Windows => Lucide::AppWindow.into(),
        Group::Text => Lucide::Type.into(),
        Group::Audio => Lucide::Volume2.into(),
        Group::Macros => Lucide::Circle.into(),
        Group::Tools => Lucide::Wrench.into(),
        Group::System => Lucide::Server.into(),
    }
}

fn build(cx: &App) -> Vec<Entry> {
    let st = cx.global::<Keywright>();
    let lang = st.lang;
    let pt = st.pt();
    let mut out = Vec::new();
    for l in &st.settings.launchers {
        let id = format!("launch:{}", l.id);
        out.push(Entry {
            keys: st.keys_label_for(&id),
            label: format!("{} {}", if pt { "Abrir" } else { "Open" }, l.name),
            detail: l.target.clone(),
            icon: Lucide::Rocket.into(),
            action: id,
            rank: 0,
        });
    }
    for a in ACTIONS {
        out.push(Entry {
            action: a.id.to_string(),
            label: a.label(lang).to_string(),
            detail: a.group.label(lang).to_string(),
            icon: group_icon(a.group),
            keys: st.keys_label_for(a.id),
            rank: 1,
        });
    }
    for m in &st.macros.macros {
        let id = format!("macro.play:{}", m.name);
        out.push(Entry {
            keys: st.keys_label_for(&id),
            label: format!(
                "{} {}",
                if pt { "Tocar macro" } else { "Play macro" },
                m.name
            ),
            detail: format!("{} steps", m.steps.len()),
            icon: Lucide::Play.into(),
            action: id,
            rank: 2,
        });
    }
    for s in st.snippets.iter().filter(|s| s.enabled) {
        let first: String = s
            .replace
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(60)
            .collect();
        out.push(Entry {
            action: format!("snippet.insert:{}", s.trigger),
            label: s.label.clone().filter(|l| !l.is_empty()).unwrap_or(first),
            detail: s.trigger.clone(),
            icon: Lucide::WandSparkles.into(),
            keys: None,
            rank: 3,
        });
    }
    let current = &st.settings.general.profile;
    for name in crate::win::app::list_profiles(cx) {
        if name.eq_ignore_ascii_case(current) {
            continue;
        }
        let id = format!("profile.load:{name}");
        out.push(Entry {
            keys: st.keys_label_for(&id),
            label: st.action_label(&id),
            detail: if pt { "Perfil" } else { "Profile" }.to_string(),
            icon: Lucide::CircleUser.into(),
            action: id,
            rank: 2,
        });
    }
    for p in Page::ALL {
        out.push(Entry {
            action: format!("settings.page:{}", p.id()),
            label: format!(
                "{}: {}",
                if pt { "Configurações" } else { "Settings" },
                p.title(pt)
            ),
            detail: String::new(),
            icon: IconName::Settings2.into(),
            keys: None,
            rank: 4,
        });
    }
    for a in &st.apps {
        out.push(Entry {
            action: format!("app.open:{}", a.target),
            label: a.name.clone(),
            detail: "App".into(),
            icon: IconName::SquareTerminal.into(),
            keys: None,
            rank: 5,
        });
    }
    out
}

impl Palette {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pt = cx.global::<Keywright>().pt();
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if pt {
                "Digite um comando, app, snippet ou conta…"
            } else {
                "Type a command, app, snippet or sum…"
            })
        });
        let subs = vec![
            cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.filter(cx);
                }
            }),
            // The Start menu list arrives a moment after opening.
            cx.observe_global::<Keywright>(|this, cx| {
                let n = cx.global::<Keywright>().apps.len();
                if n != this.apps_seen {
                    this.apps_seen = n;
                    this.entries = build(cx);
                    this.filter(cx);
                }
            }),
            super::intercept(window, cx),
        ];
        input.update(cx, |i, cx| i.focus(window, cx));
        super::close_on_blur(Popup::Palette, window, cx);
        cx.defer(app::refresh_apps);
        let entries = build(cx);
        let mut p = Palette {
            input,
            apps_seen: cx.global::<Keywright>().apps.len(),
            entries,
            shown: Vec::new(),
            calc: None,
            selected: 0,
            scroll: ScrollHandle::new(),
            _subs: subs,
        };
        p.filter(cx);
        p
    }

    fn filter(&mut self, cx: &mut Context<Self>) {
        let q = self.input.read(cx).value().to_string();
        let q = q.trim();
        self.calc =
            if q.chars().any(|c| c.is_ascii_digit()) && q.chars().any(|c| "+-*/^%(".contains(c)) {
                calc::eval(q).map(calc::format)
            } else {
                None
            };
        self.shown = if q.is_empty() {
            // Commands and app shortcuts first; installed apps only when searched.
            (0..self.entries.len())
                .filter(|i| self.entries[*i].rank < 5)
                .collect()
        } else {
            let keys: Vec<String> = self
                .entries
                .iter()
                .map(|e| format!("{} {}", e.label, e.detail))
                .collect();
            fuzzy::rank(q, &keys, |s| s.as_str())
        };
        self.shown.truncate(120);
        self.selected = 0;
        self.scroll.scroll_to_item(0);
        cx.notify();
    }

    fn rows(&self) -> usize {
        self.shown.len() + usize::from(self.calc.is_some())
    }

    fn run(&mut self, row: usize, cx: &mut Context<Self>) {
        let pt = cx.global::<Keywright>().pt();
        if let Some(result) = self.calc.clone()
            && row == 0
        {
            {
                cx.defer(move |cx| {
                    super::close(Popup::Palette, cx);
                    app::copy_content(Content::Text(result.clone()), cx);
                    let msg = if pt {
                        format!("{result} copiado")
                    } else {
                        format!("{result} copied")
                    };
                    super::osd::show(&msg, cx);
                });
                return;
            }
        }
        let ix = row - usize::from(self.calc.is_some());
        let Some(e) = self
            .shown
            .get(ix)
            .and_then(|i| self.entries.get(*i))
            .cloned()
        else {
            return;
        };
        cx.defer(move |cx| {
            super::close(Popup::Palette, cx);
            if let Err(err) = app::run_action(&e.action, cx) {
                let st = cx.global_mut::<Keywright>();
                st.log.line(&format!("palette: {err}"));
                super::osd::show(&err.to_string(), cx);
            }
        });
    }
}

impl Navigable for Palette {
    fn nav(&mut self, nav: Nav, _window: &mut Window, cx: &mut Context<Self>) -> bool {
        match nav {
            Nav::Up | Nav::Down => {
                self.selected = super::step(self.selected, self.rows(), nav == Nav::Down);
                self.scroll.scroll_to_item(self.selected);
                cx.notify();
            }
            Nav::Enter { .. } => self.run(self.selected, cx),
            Nav::Escape => cx.defer(|cx| super::close(Popup::Palette, cx)),
            _ => return false,
        }
        true
    }
}

impl Render for Palette {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let pt = cx.global::<Keywright>().pt();
        let mut rows: Vec<AnyElement> = Vec::new();
        if let Some(result) = &self.calc {
            let active = self.selected == 0;
            rows.push(
                h_flex()
                    .id("calc")
                    .gap_3()
                    .px_3()
                    .py_2()
                    .rounded(px(6.))
                    .when(active, |d| d.bg(theme.list_active))
                    .child(Icon::new(Lucide::Calculator).text_color(theme.primary))
                    .child(
                        div()
                            .flex_1()
                            .text_lg()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(format!("= {result}")),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(if pt { "Enter copia" } else { "Enter copies" }),
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.run(0, cx)))
                    .into_any_element(),
            );
        }
        let offset = usize::from(self.calc.is_some());
        for (i, ix) in self.shown.iter().enumerate() {
            let row = i + offset;
            let e = &self.entries[*ix];
            let active = row == self.selected;
            let keys = e.keys.as_ref().map(|k| widgets::keys(k, cx));
            rows.push(
                h_flex()
                    .id(("p", row))
                    .gap_3()
                    .px_3()
                    .py_1p5()
                    .rounded(px(6.))
                    .when(active, |d| d.bg(theme.list_active))
                    .hover(|d| d.bg(theme.list_hover))
                    .child(e.icon.clone().text_color(theme.muted_foreground))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .child(e.label.clone()),
                    )
                    .child(
                        div()
                            .max_w(px(180.))
                            .truncate()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(e.detail.clone()),
                    )
                    .children(keys)
                    .on_click(cx.listener(move |this, _, _, cx| this.run(row, cx)))
                    .into_any_element(),
            );
        }
        let empty = rows.is_empty();
        super::frame(cx)
            // A click anywhere in the popup gives the keys back to the search
            // field, so Esc, arrows and typing keep working.
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    this.input.update(cx, |i, cx| i.focus(window, cx));
                }),
            )
            .child(
                div().p_2().border_b_1().border_color(theme.border).child(
                    Input::new(&self.input)
                        .appearance(false)
                        .prefix(Icon::new(IconName::Search)),
                ),
            )
            .child(
                v_flex()
                    .id("palette-list")
                    .flex_1()
                    .min_h_0()
                    .p_1()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll)
                    .children(rows)
                    .when(empty, |d| {
                        d.child(
                            div()
                                .p_4()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(if pt {
                                    "Nada encontrado."
                                } else {
                                    "Nothing found."
                                }),
                        )
                    }),
            )
            .child(super::hint(
                if pt {
                    "↑↓ escolher · Enter rodar · Esc fechar · digite uma conta para calcular"
                } else {
                    "↑↓ choose · Enter run · Esc close · type a sum to calculate"
                },
                cx,
            ))
    }
}

pub fn toggle(cx: &mut App) {
    let options = super::popup_options(620., 420., cx);
    super::toggle(Popup::Palette, options, cx, |window, cx| {
        cx.new(|cx| Palette::new(window, cx))
    });
}
