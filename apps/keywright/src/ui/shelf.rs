//! Floating shelf (Hyper+S): drop files on it, pick them up later.
//!
//! Items can be selected like in File Explorer (click, Ctrl+click,
//! Shift+click, or a rectangle drawn with the mouse from an empty spot) and
//! the selection dragged out to another app together.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::ContextMenuExt as _;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Icon, IconName, Sizable as _, h_flex, v_flex,
};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::clip::Content;

use super::menus::{self, FileMenuFrom};
use super::{Nav, Navigable, Popup, widgets};
use crate::ui::assets::Lucide;
use crate::win::app::{self, Keywright};
use crate::win::shell;

/// How far the mouse moves with the button down before a drag starts.
const DRAG_START: f32 = 6.;

pub struct ShelfView {
    focus: FocusHandle,
    /// Selected paths (paths, not rows: rows shift when items come and go).
    selected: BTreeSet<String>,
    /// Row Shift+click extends from.
    anchor: Option<usize>,
    /// Row and point where the left button went down on a row.
    drag_from: Option<(usize, Point<Pixels>)>,
    /// Selection rectangle (start, current), in window coordinates.
    band: Option<(Point<Pixels>, Point<Pixels>)>,
    /// Selection before the rectangle started (kept with Ctrl).
    band_base: BTreeSet<String>,
    /// A row handled the current mouse press (rows see it before the list).
    row_pressed: bool,
    /// Folder or file, looked up once per path: render runs on every mouse
    /// move while selecting, and a path on a disconnected network drive can
    /// take seconds to answer.
    folders: HashMap<String, bool>,
    /// Where each row was drawn last frame, for the rectangle.
    row_bounds: Rc<RefCell<Vec<Bounds<Pixels>>>>,
    scroll: ScrollHandle,
    _subs: Vec<Subscription>,
}

impl ShelfView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let subs = vec![
            cx.observe_global::<Keywright>(|this: &mut ShelfView, cx| {
                // Forget paths that left the shelf.
                let files = &cx.global::<Keywright>().shelf;
                this.selected.retain(|p| files.contains(p));
                cx.notify();
            }),
            super::intercept(window, cx),
        ];
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        ShelfView {
            focus,
            selected: BTreeSet::new(),
            anchor: None,
            drag_from: None,
            band: None,
            band_base: BTreeSet::new(),
            row_pressed: false,
            folders: HashMap::new(),
            row_bounds: Rc::default(),
            scroll: ScrollHandle::new(),
            _subs: subs,
        }
    }

    fn files(cx: &App) -> Vec<String> {
        cx.global::<Keywright>().shelf.clone()
    }

    /// The selected paths in shelf order.
    fn selection(&self, cx: &App) -> Vec<String> {
        Self::files(cx)
            .into_iter()
            .filter(|p| self.selected.contains(p))
            .collect()
    }

    /// What a menu or a drag on `row` acts on: the selection when the row
    /// is part of it, otherwise the row alone.
    fn targets(&self, row: usize, cx: &App) -> Vec<String> {
        let files = Self::files(cx);
        match files.get(row) {
            Some(p) if self.selected.contains(p) => self.selection(cx),
            Some(p) => vec![p.clone()],
            None => Vec::new(),
        }
    }

    fn press_row(&mut self, row: usize, mods: Modifiers, cx: &mut Context<Self>) {
        let files = Self::files(cx);
        let Some(path) = files.get(row).cloned() else {
            return;
        };
        if mods.shift {
            let a = self
                .anchor
                .unwrap_or(row)
                .min(files.len().saturating_sub(1));
            let (lo, hi) = (a.min(row), a.max(row));
            if !mods.control {
                self.selected.clear();
            }
            self.selected.extend(files[lo..=hi].iter().cloned());
        } else if mods.control {
            if !self.selected.remove(&path) {
                self.selected.insert(path);
            }
            self.anchor = Some(row);
        } else {
            // A plain press on a selected item keeps the selection, so the
            // whole group can be dragged; the click (no drag) narrows it.
            if !self.selected.contains(&path) {
                self.selected.clear();
                self.selected.insert(path);
            }
            self.anchor = Some(row);
        }
        cx.notify();
    }

    fn mouse_move(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        if ev.pressed_button != Some(MouseButton::Left) {
            if self.band.take().is_some() || self.drag_from.take().is_some() {
                cx.notify();
            }
            return;
        }
        if let Some((start, _)) = self.band {
            self.band = Some((start, ev.position));
            let rect = Bounds::from_corners(
                point(start.x.min(ev.position.x), start.y.min(ev.position.y)),
                point(start.x.max(ev.position.x), start.y.max(ev.position.y)),
            );
            let files = Self::files(cx);
            let mut sel = self.band_base.clone();
            for (i, b) in self.row_bounds.borrow().iter().enumerate() {
                if b.intersects(&rect)
                    && let Some(p) = files.get(i)
                {
                    sel.insert(p.clone());
                }
            }
            self.selected = sel;
            cx.notify();
            return;
        }
        let Some((row, from)) = self.drag_from else {
            return;
        };
        let d = ev.position - from;
        if d.x.abs() < px(DRAG_START) && d.y.abs() < px(DRAG_START) {
            return;
        }
        self.drag_from = None;
        let paths = self.targets(row, cx);
        if paths.is_empty() {
            return;
        }
        let hwnd = super::hwnd_of(window);
        // The drag runs its own message loop: start it from a task, outside
        // this event handler (see win/dragout.rs).
        cx.spawn(async move |_, _| {
            crate::win::dragout::run(hwnd, crate::win::dragout::Payload::Files(paths));
        })
        .detach();
    }

    fn open_selection(&self, cx: &App) {
        for p in self.selection(cx) {
            shell::open_str(&p);
        }
    }
}

impl Navigable for ShelfView {
    fn nav(&mut self, nav: Nav, _window: &mut Window, cx: &mut Context<Self>) -> bool {
        match nav {
            Nav::Escape if !self.selected.is_empty() => {
                self.selected.clear();
                cx.notify();
            }
            Nav::Escape => cx.defer(|cx| super::close(Popup::Shelf, cx)),
            Nav::Ctrl('a') => {
                self.selected = Self::files(cx).into_iter().collect();
                cx.notify();
            }
            Nav::Ctrl('c') if !self.selected.is_empty() => {
                let files = self.selection(cx);
                cx.defer(move |cx| app::copy_content(Content::Files(files), cx));
            }
            Nav::Delete if !self.selected.is_empty() => {
                let files = self.selection(cx);
                self.selected.clear();
                cx.defer(move |cx| {
                    for p in &files {
                        app::shelf_remove(p, cx);
                    }
                });
            }
            Nav::Enter { .. } if !self.selected.is_empty() => self.open_selection(cx),
            _ => return false,
        }
        true
    }
}

impl Render for ShelfView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let st = cx.global::<Keywright>();
        let t = st.t;
        let pt = st.pt();
        let files = st.shelf.clone();
        self.folders.retain(|p, _| files.contains(p));
        for p in &files {
            if !self.folders.contains_key(p) {
                self.folders.insert(p.clone(), shell::is_folder(p));
            }
        }
        let view = cx.entity().downgrade();
        {
            let mut b = self.row_bounds.borrow_mut();
            b.clear();
            b.resize(files.len(), Bounds::default());
        }
        let rows: Vec<AnyElement> = files
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let name = p.rsplit(['\\', '/']).next().unwrap_or(p).to_string();
                let is_dir = self.folders.get(p).copied().unwrap_or(false);
                let icon: Icon = if is_dir {
                    IconName::Folder.into()
                } else {
                    IconName::File.into()
                };
                let selected = self.selected.contains(p);
                let (p1, p2, p3) = (p.clone(), p.clone(), p.clone());
                let bounds = self.row_bounds.clone();
                let view = view.clone();
                h_flex()
                    .id(("f", i))
                    .relative()
                    .gap_2()
                    .px_2()
                    .py_1()
                    .map(|d| {
                        if selected {
                            widgets::chosen(d, cx)
                        } else {
                            widgets::not_chosen(d, cx).hover(|d| d.bg(theme.list_hover))
                        }
                    })
                    // Records where the row is, for the selection rectangle.
                    .child(
                        canvas(
                            move |b, _, _| {
                                if let Some(slot) = bounds.borrow_mut().get_mut(i) {
                                    *slot = b;
                                }
                            },
                            |_, _, _, _| {},
                        )
                        .absolute()
                        .size_full(),
                    )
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
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                            this.focus.focus(window, cx);
                            this.press_row(i, ev.modifiers, cx);
                            this.drag_from = Some((i, ev.position));
                            this.row_pressed = true;
                        }),
                    )
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            let files = Self::files(cx);
                            if let Some(p) = files.get(i)
                                && !this.selected.contains(p)
                            {
                                this.selected.clear();
                                this.selected.insert(p.clone());
                                this.anchor = Some(i);
                                cx.notify();
                            }
                        }),
                    )
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                        this.drag_from = None;
                        let mods = ev.modifiers();
                        if ev.click_count() >= 2 {
                            this.open_selection(cx);
                        } else if !mods.control && !mods.shift {
                            let files = Self::files(cx);
                            if let Some(p) = files.get(i) {
                                this.selected.clear();
                                this.selected.insert(p.clone());
                                cx.notify();
                            }
                        }
                    }))
                    .context_menu(move |menu, _, cx| {
                        let targets = view
                            .upgrade()
                            .map(|v| v.read(cx).targets(i, cx))
                            .unwrap_or_default();
                        if targets.is_empty() {
                            return menu;
                        }
                        menus::files(menu, targets, FileMenuFrom::Shelf, pt, |_| {})
                    })
                    .into_any_element()
            })
            .collect();
        let all = files.clone();
        let count = self.selected.len();
        let footer = if files.is_empty() {
            None
        } else if count > 0 {
            Some(if pt {
                let some = keywright_core::text::count(count, "selecionado", "selecionados");
                format!("{some} · arraste para levar · Del tira · Esc desmarca")
            } else {
                format!("{count} selected · drag to move them out · Del removes · Esc clears")
            })
        } else {
            Some(
                st.tr(
                    "Click, Ctrl+click or draw a box to select · right-click for more",
                    "Clique, Ctrl+clique ou desenhe um retângulo · botão direito para mais",
                )
                .to_string(),
            )
        };
        let band = self.band.map(|(a, b)| {
            Bounds::from_corners(
                point(a.x.min(b.x), a.y.min(b.y)),
                point(a.x.max(b.x), a.y.max(b.y)),
            )
        });
        v_flex()
            .relative()
            .size_full()
            .track_focus(&self.focus)
            .text_color(theme.foreground)
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    this.drag_from = None;
                    if this.band.take().is_some() {
                        cx.notify();
                    }
                }),
            )
            .child(
                super::title_bar(t.shelf_title, cx).child(
                    // The title bar moves the window; its buttons do not.
                    h_flex()
                        .occlude()
                        .child(
                            Button::new("copy-all")
                                .ghost()
                                .small()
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
                                .small()
                                .icon(Lucide::Trash)
                                .accessibility_label(t.shelf_clear)
                                .tooltip(t.shelf_clear)
                                .disabled(files.is_empty())
                                .on_click(|_, _, cx| app::shelf_clear(cx)),
                        ),
                ),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(
                        v_flex()
                            .id("shelf-drop")
                            .size_full()
                            .p_1()
                            .pr_3()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll)
                            .drag_over::<ExternalPaths>(|d, _, _, cx| d.bg(cx.theme().drop_target))
                            .on_drop(cx.listener(|_, paths: &ExternalPaths, _, cx| {
                                let list: Vec<String> = paths
                                    .paths()
                                    .iter()
                                    .map(|p| p.display().to_string())
                                    .collect();
                                app::shelf_add(list, cx);
                            }))
                            // A press on an empty spot starts a selection rectangle
                            // (a press on a row reaches the row first and says so).
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, ev: &MouseDownEvent, window, cx| {
                                    if std::mem::take(&mut this.row_pressed) {
                                        return;
                                    }
                                    this.focus.focus(window, cx);
                                    this.band_base = if ev.modifiers.control {
                                        this.selected.clone()
                                    } else {
                                        BTreeSet::new()
                                    };
                                    this.selected = this.band_base.clone();
                                    this.band = Some((ev.position, ev.position));
                                    cx.notify();
                                }),
                            )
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
                    .child(widgets::bar("shelf-bar", &self.scroll)),
            )
            .when_some(footer, |d, text| d.child(super::hint(&text, cx)))
            .when_some(band, |d, b| {
                d.child(
                    div()
                        .absolute()
                        .left(b.origin.x)
                        .top(b.origin.y)
                        .w(b.size.width)
                        .h(b.size.height)
                        .border_1()
                        .border_color(theme.primary)
                        .bg(theme.primary.opacity(0.12)),
                )
            })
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
        titlebar: Some(super::own_title_bar(title)),
        kind: if on_top {
            WindowKind::PopUp
        } else {
            WindowKind::Normal
        },
        is_minimizable: false,
        window_min_size: Some(size(px(240.), px(200.))),
        window_background: super::theme::behind(cx),
        ..WindowOptions::default()
    };
    super::toggle(Popup::Shelf, options, cx, |window, cx| {
        cx.new(|cx| ShelfView::new(window, cx))
    });
}
