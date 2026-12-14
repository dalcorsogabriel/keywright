//! File search popup (Hyper+E) backed by a running Everything.

use std::time::Duration;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::clip::Content;

use super::menus::{self, FileMenuFrom};
use super::{Nav, Navigable, Popup};
use crate::ui::assets::Lucide;
use crate::win::app::{self, Keywright};
use crate::win::shell;

pub struct SearchView {
    input: Entity<InputState>,
    selected: usize,
    generation: u64,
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
            _subs: subs,
        }
    }

    /// Queries Everything shortly after typing stops.
    fn schedule(&mut self, cx: &mut Context<Self>) {
        self.generation += 1;
        let g = self.generation;
        self.selected = 0;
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
}

impl Navigable for SearchView {
    fn nav(&mut self, nav: Nav, _window: &mut Window, cx: &mut Context<Self>) -> bool {
        let n = cx.global::<Keywright>().search_results.len();
        match nav {
            Nav::Up | Nav::Down => {
                self.selected = super::step(self.selected, n, nav == Nav::Down);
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
        let body: AnyElement = if !st.everything_running {
            v_flex()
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
                    h_flex()
                        .id(("s", row))
                        .gap_2()
                        .px_3()
                        .py_1()
                        .rounded(px(6.))
                        .when(active, |d| d.bg(theme.list_active))
                        .hover(|d| d.bg(theme.list_hover))
                        .child(icon.text_color(theme.muted_foreground))
                        .child(
                            v_flex()
                                .flex_1()
                                .min_w_0()
                                .child(div().truncate().child(name))
                                .child(
                                    div()
                                        .text_xs()
                                        .truncate()
                                        .text_color(theme.muted_foreground)
                                        .child(dir),
                                ),
                        )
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
            v_flex()
                .id("search-list")
                .flex_1()
                .p_1()
                .overflow_y_scroll()
                .children(rows)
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
                div().p_2().border_b_1().border_color(theme.border).child(
                    Input::new(&self.input)
                        .appearance(false)
                        .prefix(Icon::new(Lucide::FolderSearch)),
                ),
            )
            .child(body)
            .child(super::hint(t.search_hint, cx))
    }
}

pub fn toggle(cx: &mut App) {
    let options = super::popup_options(640., 420., cx);
    super::toggle(Popup::Search, options, cx, |window, cx| {
        cx.new(|cx| SearchView::new(window, cx))
    });
}
