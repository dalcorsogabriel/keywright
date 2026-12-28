//! The search of the settings: a field over the menu (Ctrl+F), and a page of
//! results where a switch can be turned and a command given keys or run
//! without going anywhere else.

use gpui_kit::component::input::Input;
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::actions::ActionInfo;
use keywright_core::find::{self, Entry};
use keywright_core::i18n::Lang;

use super::{Page, SettingsView, pt, st, tr};
use crate::ui::assets::Lucide;
use crate::ui::palette::{action_icon, hue};
use crate::ui::theme::{self, Hue};
use crate::ui::widgets::{self, card, group};
use crate::ui::{Nav, Navigable, hints};
use crate::win::app;

/// Results shown before "N more".
const SETTINGS: usize = 14;
const COMMANDS: usize = 8;

/// The page of an entry and how to get to its row: `look/Corners`.
pub(super) fn split(place: &str) -> (Option<Page>, Option<&'static Entry>) {
    let id = place.split('/').next().unwrap_or_default();
    (Page::from_id(id), find::at(place).filter(|e| !e.whole))
}

/// "Settings › Appearance".
pub(crate) fn path(page: Page, p: bool) -> String {
    let (section, name) = (page.section().title(p), page.title(p));
    if section == name {
        section.into()
    } else {
        format!("{section} › {name}")
    }
}

/// What a chosen result opens.
enum Goal {
    Setting(&'static Entry),
    Command(&'static ActionInfo),
}

impl SettingsView {
    pub(super) fn asked(&self, cx: &App) -> String {
        self.find.read(cx).value().trim().to_string()
    }

    /// Settings and commands to list, with how many were left out.
    fn found(&self, cx: &App) -> (Vec<Goal>, usize, usize) {
        let f = find::find(&self.asked(cx));
        let more = (
            f.settings.len().saturating_sub(SETTINGS),
            f.commands.len().saturating_sub(COMMANDS),
        );
        let list = f
            .settings
            .into_iter()
            .take(SETTINGS)
            .map(Goal::Setting)
            .chain(f.commands.into_iter().take(COMMANDS).map(Goal::Command))
            .collect();
        (list, more.0, more.1)
    }

    /// Ctrl+F, the icon in the narrow menu, or the command: to the field.
    pub(super) fn start_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = true;
        self.find.update(cx, |f, cx| {
            f.focus(window, cx);
            f.select_all(window, cx);
        });
        cx.notify();
    }

    pub(super) fn stop_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.finding = false;
        self.find.update(cx, |f, cx| f.set_value("", window, cx));
        window.blur(cx);
        cx.notify();
    }

    fn open_goal(&mut self, goal: &Goal, window: &mut Window, cx: &mut Context<Self>) {
        match goal {
            Goal::Setting(e) => self.visit(&e.place(), cx),
            Goal::Command(a) => {
                let name = a.label(if pt(cx) { Lang::Pt } else { Lang::En });
                self.go(Page::Shortcuts, cx);
                self.filter
                    .update(cx, |f, cx| f.set_value(name, window, cx));
            }
        }
        // The keys go to the page; the words stay, to come back to them.
        window.blur(cx);
    }

    /// Goes to a page, or to one row of it.
    pub(super) fn visit(&mut self, place: &str, cx: &mut Context<Self>) {
        let (Some(page), entry) = split(place) else {
            return;
        };
        self.go(page, cx);
        self.finding = false;
        // The settings of the Home page are behind its Customize button.
        self.arranging = page == Page::Home && entry.is_some_and(|e| !e.whole);
        let p = pt(cx);
        self.aim = entry.map(|e| {
            hints::aim(Some(e.name(p).into()));
            e.near
                .and_then(|n| find::at(&format!("{}/{n}", e.page)))
                .map(|e| e.name(p).to_string())
        });
        cx.notify();
    }

    /// After a frame: scrolls to the row that was looked for.
    pub(super) fn reach(&mut self, cx: &mut Context<Self>) {
        let Some(near) = self.aim.take() else { return };
        if let Some(y) = hints::spot() {
            let list = self.scroll.bounds();
            // A little below the top, so that what comes before shows too.
            let at = list.origin.y + list.size.height * 0.28;
            let old = self.scroll.offset();
            let new = (old.y + at - y)
                .min(px(0.))
                .max(-self.scroll.max_offset().y);
            self.scroll.set_offset(point(old.x, new));
            hints::show_words(cx);
            self.shine += 1;
            let turn = self.shine;
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(4))
                    .await;
                let _ = this.update(cx, |this, cx| {
                    if this.shine == turn {
                        hints::aim(None);
                        cx.notify();
                    }
                });
            })
            .detach();
        } else if near.is_some() {
            // The page leaves this row out right now: show what decides it.
            hints::aim(near);
            self.aim = Some(None);
        } else {
            hints::aim(None);
        }
        cx.notify();
    }

    /// The field: over the menu, or over the results when the menu is narrow.
    pub(super) fn find_field(&self, cx: &App) -> Div {
        let muted = cx.theme().muted_foreground;
        div().w_full().child(
            Input::new(&self.find)
                .small()
                .prefix(
                    Icon::new(Lucide::Search)
                        .with_size(px(14.))
                        .text_color(muted),
                )
                .cleanable(true),
        )
    }

    pub(super) fn results(&mut self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let t = cx.theme().clone();
        let lang = if p { Lang::Pt } else { Lang::En };
        let asked = self.asked(cx);
        if asked.is_empty() {
            return self.examples(cx);
        }
        let (list, more_settings, more_commands) = self.found(cx);
        if list.is_empty() {
            return v_flex()
                .gap_4()
                .child(
                    div()
                        .text_color(t.muted_foreground)
                        .whitespace_normal()
                        .child(format!(
                            "{} \u{201c}{asked}\u{201d}.",
                            tr(p, "Nothing found for", "Nada encontrado para")
                        )),
                )
                .child(self.examples(cx));
        }
        self.find_sel = self.find_sel.min(list.len() - 1);
        // The switches are read through the same door they are written by.
        let mut copy = st(cx).clone();
        let mut settings = card(cx);
        let mut commands = card(cx);
        let (mut any_setting, mut any_command) = (false, false);
        for (i, goal) in list.into_iter().enumerate() {
            let on = i == self.find_sel;
            match goal {
                Goal::Setting(e) => {
                    any_setting = true;
                    let Some(page) = Page::from_id(e.page) else {
                        continue;
                    };
                    let section = page.section();
                    let (name, under) = if e.whole {
                        (page.title(p), tr(p, "Page", "Página").to_string())
                    } else {
                        (e.name(p), path(page, p))
                    };
                    let control = match e.switch {
                        Some(f) => {
                            let now = *f(&mut copy);
                            widgets::switch(("find-sw", i), now, move |v, cx| {
                                app::update_settings(cx, |s| *f(s) = v)
                            })
                            .accessibility_label(name)
                            .into_any_element()
                        }
                        None => Icon::new(Lucide::ArrowRight)
                            .with_size(px(14.))
                            .text_color(t.muted_foreground)
                            .into_any_element(),
                    };
                    let icon = widgets::chip(section.icon(), section.hue(), 26.).into_any_element();
                    settings = settings.child(self.line(
                        i,
                        on,
                        icon,
                        name,
                        under,
                        control,
                        Goal::Setting(e),
                        false,
                        cx,
                    ));
                }
                Goal::Command(a) => {
                    any_command = true;
                    let control = self.action_control(a.id, cx).into_any_element();
                    let icon = div()
                        .w(px(26.))
                        .flex()
                        .justify_center()
                        .child(action_icon(a.id).text_color(hue(a.id).icon(cx)))
                        .into_any_element();
                    commands = commands.child(self.line(
                        i,
                        on,
                        icon,
                        a.label(lang),
                        a.help(lang).to_string(),
                        control,
                        Goal::Command(a),
                        narrow,
                        cx,
                    ));
                }
            }
        }
        let rest = |n: usize| {
            (n > 0).then(|| {
                widgets::muted(
                    if p {
                        format!("Mais {n}: escreva outra palavra para achar melhor.")
                    } else {
                        format!("{n} more: another word finds it better.")
                    },
                    cx,
                )
                .px_1()
            })
        };
        v_flex()
            .gap_5()
            .when(any_setting, |d| {
                d.child(
                    v_flex()
                        .gap_2()
                        .child(group(tr(p, "Settings", "Opções"), None, cx))
                        .child(settings)
                        .children(rest(more_settings)),
                )
            })
            .when(any_command, |d| {
                d.child(
                    v_flex()
                        .gap_2()
                        .child(group(tr(p, "Commands", "Comandos"), None, cx))
                        .child(commands)
                        .children(rest(more_commands)),
                )
            })
    }

    /// One result: a click on it goes there, its control works right here.
    #[allow(clippy::too_many_arguments)]
    fn line(
        &self,
        i: usize,
        on: bool,
        icon: AnyElement,
        name: &'static str,
        under: String,
        control: AnyElement,
        goal: Goal,
        stacked: bool,
        cx: &mut Context<Self>,
    ) -> Div {
        let t = cx.theme().clone();
        let target = h_flex()
            .id(("found", i))
            .role(Role::Button)
            .aria_label(name)
            .flex_1()
            .min_w_0()
            .gap_3()
            .py_1p5()
            .items_center()
            .cursor_pointer()
            .child(icon)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(div().text_sm().whitespace_normal().child(name))
                    .child(
                        div()
                            .text_xs()
                            .truncate()
                            .text_color(widgets::chosen_muted(cx))
                            .child(under),
                    ),
            )
            .on_click(cx.listener(move |this, _, window, cx| this.open_goal(&goal, window, cx)));
        div()
            .w_full()
            .px_1()
            .py_0p5()
            .border_b_1()
            .border_color(t.border.opacity(0.6))
            .child(
                div()
                    .flex()
                    .w_full()
                    .px_3()
                    .gap_3()
                    .map(|d| {
                        if stacked {
                            d.flex_col().pb_2()
                        } else {
                            d.flex_row().items_center()
                        }
                    })
                    .map(|d| {
                        if on {
                            widgets::chosen(d, cx)
                        } else {
                            widgets::not_chosen(d, cx).hover(|d| d.bg(t.list_hover))
                        }
                    })
                    .child(target)
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_color(t.foreground)
                            .child(control),
                    ),
            )
    }

    /// Words to try, each a click.
    fn examples(&self, cx: &mut Context<Self>) -> Div {
        let p = pt(cx);
        let radius = theme::look(cx).small_radius();
        let t = cx.theme().clone();
        let words: [&'static str; 8] = if p {
            [
                "tema",
                "letra",
                "senha",
                "acentos",
                "notificações",
                "iniciar com o Windows",
                "ping",
                "backup",
            ]
        } else {
            [
                "theme",
                "font",
                "passwords",
                "accents",
                "notifications",
                "start with Windows",
                "ping",
                "backup",
            ]
        };
        v_flex()
            .gap_3()
            .child(widgets::muted(
                tr(
                    p,
                    "Any setting or command, by its name or by what it does. For example:",
                    "Qualquer opção ou comando, pelo nome ou pelo que faz. Por exemplo:",
                ),
                cx,
            ))
            .child(
                h_flex()
                    .flex_wrap()
                    .gap_2()
                    .children(words.into_iter().enumerate().map(|(i, w)| {
                        div()
                            .id(("try", i))
                            .role(Role::Button)
                            .px_3()
                            .py_1()
                            .text_sm()
                            .rounded(radius)
                            .border_1()
                            .border_color(t.border)
                            .cursor_pointer()
                            .hover(|d| d.border_color(t.primary))
                            .child(w)
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.find.update(cx, |f, cx| f.set_value(w, window, cx));
                                this.start_find(window, cx);
                            }))
                    })),
            )
    }

    /// The icon that opens the search in the narrow menu.
    pub(super) fn find_icon(&self, p: bool, cx: &mut Context<Self>) -> Stateful<Div> {
        let name = tr(p, "Search (Ctrl+F)", "Buscar (Ctrl+F)");
        let on = self.finding;
        let hover = cx.theme().list_hover;
        h_flex()
            .id("nav-find")
            .role(Role::Button)
            .aria_label(name)
            .w_full()
            .flex_shrink_0()
            .justify_center()
            .px_1p5()
            .py_1()
            .cursor_pointer()
            .map(|d| {
                if on {
                    widgets::chosen(d, cx)
                } else {
                    widgets::not_chosen(d, cx).hover(|d| d.bg(hover))
                }
            })
            .child(widgets::chip(Lucide::Search, Hue::Home, 25.).on(on))
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(name).build(window, cx)
            })
            .on_click(cx.listener(|this, _, window, cx| this.start_find(window, cx)))
    }
}

impl Navigable for SettingsView {
    /// Ctrl+F anywhere; the rest only while the search has the keys.
    fn nav(&mut self, nav: Nav, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if nav == Nav::Ctrl('f') {
            self.start_find(window, cx);
            return true;
        }
        if nav == Nav::Escape && self.style_edit.is_some() && !self.finding {
            self.style_edit = None;
            cx.notify();
            return true;
        }
        let typing = self.find.read(cx).focus_handle(cx).is_focused(window);
        if nav == Nav::Escape && (typing || self.finding) {
            self.stop_find(window, cx);
            return true;
        }
        if !typing {
            return false;
        }
        match nav {
            Nav::Up | Nav::Down if self.finding => {
                let n = self.found(cx).0.len();
                self.find_sel = crate::ui::step(self.find_sel, n, nav == Nav::Down);
                cx.notify();
            }
            Nav::Enter { .. } if self.finding => {
                let (list, ..) = self.found(cx);
                if let Some(goal) = list.get(self.find_sel) {
                    self.open_goal(goal, window, cx);
                }
            }
            _ => return false,
        }
        true
    }
}
