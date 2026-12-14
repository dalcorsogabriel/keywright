//! Floating shelf (Hyper+S): drop files on it, pick them up later.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Icon, IconName, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::clip::Content;

use super::{Nav, Navigable, Popup};
use crate::ui::assets::Lucide;
use crate::win::app::{self, Keywright};
use crate::win::shell;

pub struct ShelfView {
    _subs: Vec<Subscription>,
}

impl ShelfView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subs = vec![
            cx.observe_global::<Keywright>(|_, cx| cx.notify()),
            super::intercept(window, cx),
        ];
        ShelfView { _subs: subs }
    }
}

impl Navigable for ShelfView {
    fn nav(&mut self, nav: Nav, _window: &mut Window, cx: &mut Context<Self>) -> bool {
        if nav == Nav::Escape {
            cx.defer(|cx| super::close(Popup::Shelf, cx));
            return true;
        }
        false
    }
}

impl Render for ShelfView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let st = cx.global::<Keywright>();
        let t = st.t;
        let files = st.shelf.clone();
        let rows: Vec<AnyElement> = files
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let name = p.rsplit(['\\', '/']).next().unwrap_or(p).to_string();
                let is_dir = std::path::Path::new(p).is_dir();
                let icon: Icon = if is_dir {
                    IconName::Folder.into()
                } else {
                    IconName::File.into()
                };
                let (p1, p2, p3) = (p.clone(), p.clone(), p.clone());
                h_flex()
                    .id(("f", i))
                    .group("row")
                    .gap_2()
                    .px_2()
                    .py_1()
                    .rounded(px(6.))
                    .hover(|d| d.bg(theme.list_hover))
                    .child(icon.text_color(theme.muted_foreground))
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(
                        h_flex()
                            .gap_0p5()
                            .child(
                                Button::new(("o", i))
                                    .ghost()
                                    .compact()
                                    .icon(IconName::ExternalLink)
                                    .accessibility_label(t.open)
                                    .tooltip(t.open)
                                    .on_click(move |_, _, _| shell::open_str(&p1)),
                            )
                            .child(
                                Button::new(("r", i))
                                    .ghost()
                                    .compact()
                                    .icon(IconName::FolderOpen)
                                    .accessibility_label(t.reveal)
                                    .tooltip(t.reveal)
                                    .on_click(move |_, _, _| shell::reveal(&p2)),
                            )
                            .child(
                                Button::new(("x", i))
                                    .ghost()
                                    .compact()
                                    .icon(IconName::Close)
                                    .accessibility_label(t.remove)
                                    .tooltip(t.remove)
                                    .on_click(move |_, _, cx| app::shelf_remove(&p3, cx)),
                            ),
                    )
                    .on_click({
                        let p = p.clone();
                        move |ev: &ClickEvent, _, _| {
                            if ev.click_count() >= 2 {
                                shell::open_str(&p);
                            }
                        }
                    })
                    .into_any_element()
            })
            .collect();
        let all = files.clone();
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(
                h_flex()
                    .px_3()
                    .py_2()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(Icon::new(IconName::Inbox))
                    .child(
                        div()
                            .flex_1()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(t.shelf_title),
                    )
                    .child(
                        Button::new("copy-all")
                            .ghost()
                            .compact()
                            .icon(IconName::Copy)
                            .accessibility_label(t.shelf_copy_all)
                            .tooltip(t.shelf_copy_all)
                            .disabled(files.is_empty())
                            .on_click(move |_, _, cx| {
                                app::copy_content(Content::Files(all.clone()), cx);
                            }),
                    )
                    .child(
                        Button::new("clear")
                            .ghost()
                            .compact()
                            .icon(Lucide::Trash)
                            .accessibility_label(t.shelf_clear)
                            .tooltip(t.shelf_clear)
                            .disabled(files.is_empty())
                            .on_click(|_, _, cx| app::shelf_clear(cx)),
                    ),
            )
            .child(
                v_flex()
                    .id("shelf-drop")
                    .flex_1()
                    .p_1()
                    .overflow_y_scroll()
                    .drag_over::<ExternalPaths>(|d, _, _, cx| d.bg(cx.theme().drop_target))
                    .on_drop(cx.listener(|_, paths: &ExternalPaths, _, cx| {
                        let list: Vec<String> = paths
                            .paths()
                            .iter()
                            .map(|p| p.display().to_string())
                            .collect();
                        app::shelf_add(list, cx);
                    }))
                    .children(rows)
                    .when(files.is_empty(), |d| {
                        d.child(
                            div()
                                .m_3()
                                .p_6()
                                .border_2()
                                .border_dashed()
                                .border_color(theme.border)
                                .rounded(px(8.))
                                .text_sm()
                                .text_center()
                                .text_color(theme.muted_foreground)
                                .child(t.shelf_empty),
                        )
                    }),
            )
    }
}

pub fn toggle(cx: &mut App) {
    let st = cx.global::<Keywright>();
    let on_top = st.settings.shelf.always_on_top;
    let title = st.t.shelf_title;
    let sz = size(px(320.), px(440.));
    let mut bounds = Bounds::centered(None, sz, cx);
    if let Some(d) = cx.primary_display() {
        let db = d.bounds();
        bounds.origin.x = db.origin.x + db.size.width - sz.width - px(24.);
        bounds.origin.y = db.origin.y + px(80.);
    }
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.into()),
            ..Default::default()
        }),
        kind: if on_top {
            WindowKind::PopUp
        } else {
            WindowKind::Normal
        },
        is_minimizable: false,
        window_min_size: Some(size(px(240.), px(200.))),
        window_background: WindowBackgroundAppearance::MicaBackdrop,
        ..WindowOptions::default()
    };
    super::toggle(Popup::Shelf, options, cx, |window, cx| {
        cx.new(|cx| ShelfView::new(window, cx))
    });
}
