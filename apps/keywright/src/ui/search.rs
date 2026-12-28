//! File search popup (Hyper+E) backed by a running Everything.

use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::clip::Content;

use super::menus::{self, FileMenuFrom};
use super::theme::Hue;
use super::{Nav, Navigable, Popup, widgets};
use crate::ui::assets::Lucide;
use crate::win::app::{self, Keywright};
use crate::win::{dragout, shell};

pub struct SearchView {
    input: Entity<InputState>,
    selected: usize,
    generation: u64,
    scroll: ScrollHandle,
    /// Path and point where the left button went down, until it moves far
    /// enough to drag the file out to another app.
    drag_from: Option<(String, Point<Pixels>)>,
    _subs: Vec<Subscription>,
}

impl SearchView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let t = cx.global::<Keywright>().t;
        cx.global_mut::<Keywright>().search_results.clear();
        let input = cx.new(|cx| InputState::new(window, cx).placeholder(t.search_placeholder));
        let subs = vec![
            cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.schedule(cx);
                }
            }),
            cx.observe_global::<Keywright>(|this, cx| {
                let n = cx.global::<Keywright>().search_results.len();
                this.selected = this.selected.min(n.saturating_sub(1));
                cx.notify();
            }),
            super::intercept(window, cx),
        ];
        input.update(cx, |i, cx| i.focus(window, cx));
        super::close_on_blur(Popup::Search, window, cx);
        SearchView {
            input,
            selected: 0,
            generation: 0,
            scroll: ScrollHandle::new(),
            drag_from: None,
            _subs: subs,
        }
    }

    /// Queries Everything shortly after typing stops.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let g = self.generation;
        self.selected = 0;
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(120))
                .await;
            let _ = this.update(cx, |this, cx| {
                if this.generation == g {
                    let q = this.input.read(cx).value().to_string();
                    app::search(&q, cx);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn path(&self, cx: &App) -> Option<String> {
        cx.global::<Keywright>()
            .search_results
            .get(self.selected)
            .map(|h| h.path.clone())
    }

    /// Drags the file out once the pointer moved a few pixels with the
    /// button held.
    fn maybe_drag(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if ev.pressed_button != Some(MouseButton::Left) {
            self.drag_from = None;
            return;
        }
        let Some((path, from)) = self.drag_from.clone() else {
            return;
        };
        let d = ev.position - from;
        if d.x.abs() < px(6.) && d.y.abs() < px(6.) {
            return;
        }
        self.drag_from = None;
        let hwnd = super::hwnd_of(window);
        // The drag runs its own message loop: outside this event handler.
        cx.spawn(async move |_, cx| {
            if dragout::run(hwnd, dragout::Payload::Files(vec![path])) {
                cx.update(|cx| super::close(Popup::Search, cx));
            }
        })
        .detach();
    }
}

impl Navigable for SearchView {
    fn nav(&mut self, nav: Nav, _window: &mut Window, cx: &mut Context<Self>) -> bool {
        let n = cx.global::<Keywright>().search_results.len();
        match nav {
            Nav::Up | Nav::Down => {
                self.selected = super::step(self.selected, n, nav == Nav::Down);
                self.scroll.scroll_to_item(self.selected);
                cx.notify();
            }
            Nav::Enter { ctrl, .. } => {
                if let Some(p) = self.path(cx) {
                    if ctrl {
                        shell::reveal(&p);
                    } else {
                        shell::open_str(&p);
                    }
                    cx.defer(|cx| super::close(Popup::Search, cx));
                }
            }
            // Text selected in the search field is copied as usual.
            Nav::Ctrl('c') if !self.input.read(cx).selected_range().is_empty() => return false,
            Nav::Ctrl('c') => {
                if let Some(p) = self.path(cx) {
                    cx.defer(move |cx| {
                        app::copy_content(Content::Text(p), cx);
                    });
                }
            }
            Nav::Escape => cx.defer(|cx| super::close(Popup::Search, cx)),
            _ => return false,
        }
        true
    }
}

impl Render for SearchView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let st = cx.global::<Keywright>();
        let t = st.t;
        let pt = st.pt();
        let running = st.everything_running;
        let body: AnyElement = if !running {
            v_flex()
                .flex_1()
                .items_start()
                .p_4()
                .gap_2()
                .child(
                    div()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(t.search_missing),
                )
                .child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(t.search_missing_body),
                )
                .child(
                    Button::new("get-everything")
                        .primary()
                        .label(t.search_get)
                        .on_click(|_, _, _| shell::open_str("https://www.voidtools.com/")),
                )
                .into_any_element()
        } else {
            let rows: Vec<AnyElement> = st
                .search_results
                .iter()
                .enumerate()
                .map(|(row, h)| {
                    let active = row == self.selected;
                    let (name, dir) = match h.path.rsplit_once('\\') {
                        Some((d, n)) => (n.to_string(), d.to_string()),
                        None => (h.path.clone(), String::new()),
                    };
                    let icon: Icon = if h.folder {
                        IconName::Folder.into()
                    } else {
                        IconName::File.into()
                    };
                    let path = h.path.clone();
                    let for_menu = h.path.clone();
                    let for_drag = h.path.clone();
                    h_flex()
                        .id(("s", row))
                        .gap_3()
                        .px_3()
                        .py_1()
                        .items_center()
                        .map(|d| {
                            if active {
                                widgets::chosen(d, cx)
                            } else {
                                widgets::not_chosen(d, cx).hover(|d| d.bg(theme.list_hover))
                            }
                        })
                        .child(if active {
                            icon
                        } else {
                            icon.text_color(Hue::Files.icon(cx))
                        })
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().text_sm().truncate().child(name))
                                .child(
                                    div()
                                        .text_xs()
                                        .truncate()
                                        .text_color(if active {
                                            widgets::chosen_muted(cx)
                                        } else {
                                            theme.muted_foreground
                                        })
                                        .child(dir),
                                ),
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, ev: &MouseDownEvent, _, _| {
                                this.drag_from = Some((for_drag.clone(), ev.position));
                            }),
                        )
                        .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                            this.maybe_drag(ev, window, cx);
                            if this.selected != row {
                                this.selected = row;
                                cx.notify();
                            }
                        }))
                        .on_click(move |_, _, cx| {
                            shell::open_str(&path);
                            cx.defer(|cx| super::close(Popup::Search, cx));
                        })
                        .context_menu(move |menu, _, _| {
                            menus::files(
                                menu,
                                vec![for_menu.clone()],
                                FileMenuFrom::Search,
                                pt,
                                |cx| cx.defer(|cx| super::close(Popup::Search, cx)),
                            )
                        })
                        .into_any_element()
                })
                .collect();
            let empty = rows.is_empty();
            let typed = !self.input.read(cx).value().trim().is_empty();
            div()
                .relative()
                .flex_1()
                .min_h_0()
                .child(
                    v_flex()
                        .id("search-list")
                        .size_full()
                        .pl_2()
                        .pr_4()
                        .py_2()
                        .gap_0p5()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .children(rows)
                        .when(empty, |d| {
                            d.child(
                                div()
                                    .p_4()
                                    .text_sm()
                                    .text_color(theme.muted_foreground)
                                    .child(match (typed, pt) {
                                        (true, false) => "Nothing found.",
                                        (true, true) => "Nada encontrado.",
                                        (false, false) => "Type part of a name.",
                                        (false, true) => "Digite uma parte do nome.",
                                    }),
                            )
                        }),
                )
                .child(widgets::bar("search-bar", &self.scroll))
                .into_any_element()
        };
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
                super::search_bar(Lucide::FolderSearch, Hue::Files, &self.input, cx)
                    .child(widgets::keys("Esc", cx)),
            )
            .child(body)
            .when(running, |d| d.child(super::hint(t.search_hint, cx)))
    }
}

pub fn toggle(cx: &mut App) {
    let options = super::popup_options(700., 440., cx);
    super::toggle(Popup::Search, options, cx, |window, cx| {
        cx.new(|cx| SearchView::new(window, cx))
    });
}
