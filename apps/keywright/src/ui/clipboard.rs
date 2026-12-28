//! Clipboard history popup (Hyper+V by default; Win+V stays Windows' own).
//! Search, type filters, image previews, quick paste with Ctrl+1..9, plain
//! paste with Shift+Enter and text transformations. Part of a text can be
//! selected in the preview, then copied or pasted on its own.

use std::ops::Range;
use std::sync::Arc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::actions;
use keywright_core::clip::{Content, Special, special};
use keywright_core::text::{Stats, TRANSFORMS, count, stats};

use super::theme::Hue;
use super::{Anchor, Nav, Navigable, Popup, widgets};
use crate::ui::assets::Lucide;
use crate::win::app::{self, Keywright};
use crate::win::{shell, tasks};

/// Longest text laid out in the preview; pasting always uses all of it.
const PREVIEW_CHARS: usize = 20_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Filter {
    All,
    Text,
    Images,
    Files,
    Pinned,
}

impl Filter {
    const ALL: [Filter; 5] = [
        Filter::All,
        Filter::Text,
        Filter::Images,
        Filter::Files,
        Filter::Pinned,
    ];
    fn kind(self) -> Option<&'static str> {
        match self {
            Filter::All => None,
            Filter::Text => Some("text"),
            Filter::Images => Some("image"),
            Filter::Files => Some("files"),
            Filter::Pinned => Some("pinned"),
        }
    }
    fn label(self, pt: bool) -> &'static str {
        match (self, pt) {
            (Filter::All, false) => "All",
            (Filter::All, true) => "Tudo",
            (Filter::Text, false) => "Text",
            (Filter::Text, true) => "Texto",
            (Filter::Images, false) => "Images",
            (Filter::Images, true) => "Imagens",
            (Filter::Files, false) => "Files",
            (Filter::Files, true) => "Arquivos",
            (Filter::Pinned, false) => "Pinned",
            (Filter::Pinned, true) => "Fixados",
        }
    }
}

pub struct ClipboardView {
    input: Entity<InputState>,
    filter: Filter,
    ids: Vec<u64>,
    selected: usize,
    /// Decoded preview of the selected image, by blob id.
    preview: Option<(String, Arc<Image>)>,
    /// Text of the preview and its size, by item id and length: a copy can
    /// be megabytes, too much to read again for every frame.
    shown: Option<((u64, usize), SharedString, Stats)>,
    list: UniformListScrollHandle,
    preview_scroll: ScrollHandle,
    /// Item and point where the left button went down, until it moves far
    /// enough to start dragging the item out to another app.
    drag_from: Option<(u64, Point<Pixels>)>,
    _subs: Vec<Subscription>,
}

impl ClipboardView {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let pt = cx.global::<Keywright>().pt();
        let input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(if pt {
                "Buscar no histórico…"
            } else {
                "Search the history…"
            })
        });
        let subs = vec![
            cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    this.restart(cx);
                }
            }),
            cx.observe_global::<Keywright>(|this, cx| this.refresh(cx)),
            super::intercept(window, cx),
        ];
        input.update(cx, |i, cx| i.focus(window, cx));
        super::close_on_blur(Popup::Clipboard, window, cx);
        let mut v = ClipboardView {
            input,
            filter: Filter::All,
            ids: Vec::new(),
            selected: 0,
            preview: None,
            shown: None,
            list: UniformListScrollHandle::new(),
            preview_scroll: ScrollHandle::new(),
            drag_from: None,
            _subs: subs,
        };
        v.refresh(cx);
        // Images copied before reading them was possible.
        cx.defer(tasks::read_images);
        v
    }

    /// Another search or filter: starts again from the first item.
    fn restart(&mut self, cx: &mut Context<Self>) {
        self.ids.clear();
        self.selected = 0;
        self.refresh(cx);
        self.select(0, cx);
    }

    /// Reads the list again. The selected item stays selected when others
    /// came in above it.
    fn refresh(&mut self, cx: &mut Context<Self>) {
        let q = self.input.read(cx).value().to_string();
        let was = self.current();
        let st = cx.global::<Keywright>();
        self.ids = st
            .history
            .view(&q, self.filter.kind())
            .iter()
            .take(500)
            .map(|i| i.id)
            .collect();
        self.selected = was
            .and_then(|id| self.ids.iter().position(|i| *i == id))
            .unwrap_or(self.selected.min(self.ids.len().saturating_sub(1)));
        cx.notify();
    }

    fn current(&self) -> Option<u64> {
        self.ids.get(self.selected).copied()
    }

    fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        self.selected = i;
        self.list.scroll_to_item(i, ScrollStrategy::Nearest);
        self.preview_scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    /// The text of the preview, with line ends the text layout understands.
    fn text_for(&mut self, id: u64, cx: &App) -> Option<(SharedString, Stats)> {
        let text = cx.global::<Keywright>().history.get(id)?.any_text()?;
        let key = (id, text.len());
        if let Some((k, t, s)) = &self.shown
            && *k == key
        {
            return Some((t.clone(), *s));
        }
        let t: String = text.chars().take(PREVIEW_CHARS).collect();
        let t = SharedString::from(t.replace("\r\n", "\n").replace('\r', "\n"));
        let s = stats(text);
        self.shown = Some((key, t.clone(), s));
        Some((t, s))
    }

    /// The part of the preview selected with the mouse, with Windows' line
    /// ends.
    fn part(window: &mut Window, cx: &mut App) -> Option<String> {
        let t = base::TextSelection::selected_text(window, cx);
        (!t.trim().is_empty()).then(|| t.replace("\r\n", "\n").replace('\n', "\r\n"))
    }

    /// Copies the selected part as an item of its own. The window stays
    /// open, so more parts can follow.
    fn copy_part(window: &mut Window, cx: &mut App) -> bool {
        let Some(text) = Self::part(window, cx) else {
            return false;
        };
        cx.defer(move |cx| super::menus::copy_text(text, cx));
        true
    }

    fn paste_part(window: &mut Window, cx: &mut App) -> bool {
        let Some(text) = Self::part(window, cx) else {
            return false;
        };
        cx.defer(move |cx| app::paste_part(text, cx));
        true
    }

    fn image_for(&mut self, blob: &str, cx: &App) -> Option<Arc<Image>> {
        if let Some((b, img)) = &self.preview
            && b == blob
        {
            return Some(img.clone());
        }
        let png = cx.global::<Keywright>().store.load_blob(blob)?;
        let img = Arc::new(Image::from_bytes(ImageFormat::Png, png));
        self.preview = Some((blob.to_string(), img.clone()));
        Some(img)
    }

    /// Starts an OLE drag of the item once the pointer moved a few pixels
    /// with the button held. The drop target gets text, files, or the image
    /// (as PNG, bitmap and a temporary file).
    fn maybe_drag(&mut self, ev: &MouseMoveEvent, window: &mut Window, cx: &mut Context<Self>) {
        let Some((id, from)) = self.drag_from else {
            return;
        };
        if ev.pressed_button != Some(MouseButton::Left) {
            self.drag_from = None;
            return;
        }
        let d = ev.position - from;
        if d.x.abs() < px(6.) && d.y.abs() < px(6.) {
            return;
        }
        self.drag_from = None;
        use crate::win::dragout::Payload;
        let st = cx.global::<Keywright>();
        let Some(item) = st.history.get(id) else {
            return;
        };
        let payload = match &item.content {
            Content::Text(t) | Content::Rich { text: t, .. } => Payload::Text(t.clone()),
            Content::Files(f) => Payload::Files(f.clone()),
            Content::Image { blob, .. } => match st.store.load_blob(blob) {
                Some(png) => Payload::Image { id, png },
                None => return,
            },
        };
        let hwnd = super::hwnd_of(window);
        // The drag runs its own message loop: start it from a task, outside
        // this event handler (see win/dragout.rs).
        cx.spawn(async move |_, cx| {
            if crate::win::dragout::run(hwnd, payload) {
                cx.update(|cx| super::close(Popup::Clipboard, cx));
            }
        })
        .detach();
    }

    fn pick(&self, plain: bool, cx: &mut Context<Self>) {
        if let Some(id) = self.current() {
            cx.defer(move |cx| app::pick_clip(id, plain, cx));
        }
    }
}

impl Navigable for ClipboardView {
    fn nav(&mut self, nav: Nav, window: &mut Window, cx: &mut Context<Self>) -> bool {
        match nav {
            Nav::Up | Nav::Down => {
                let i = super::step(self.selected, self.ids.len(), nav == Nav::Down);
                self.select(i, cx);
            }
            Nav::Enter { shift, .. } => {
                if !Self::paste_part(window, cx) {
                    self.pick(shift, cx);
                }
            }
            Nav::Ctrl('c') => {
                if Self::copy_part(window, cx) {
                    return true;
                }
                // Text selected in the search field is copied as usual.
                if !self.input.read(cx).selected_range().is_empty() {
                    return false;
                }
                if let Some(id) = self.current() {
                    cx.defer(move |cx| app::copy_clip(id, cx));
                }
            }
            Nav::Tab { shift } => {
                let n = Filter::ALL.len();
                let i = Filter::ALL
                    .iter()
                    .position(|f| *f == self.filter)
                    .unwrap_or(0);
                self.filter = Filter::ALL[if shift { (i + n - 1) % n } else { (i + 1) % n }];
                self.restart(cx);
            }
            Nav::Escape => cx.defer(|cx| super::close(Popup::Clipboard, cx)),
            Nav::Delete => {
                // While typing a search, Delete edits the text.
                if !self.input.read(cx).value().is_empty() {
                    return false;
                }
                if let Some(id) = self.current() {
                    cx.defer(move |cx| app::remove_clip(id, cx));
                }
            }
            Nav::Ctrl('p') => {
                if let Some(id) = self.current() {
                    cx.defer(move |cx| app::toggle_pin(id, cx));
                }
            }
            Nav::Ctrl(c @ '1'..='9') => {
                let i = c as usize - '1' as usize;
                if let Some(id) = self.ids.get(i).copied() {
                    cx.defer(move |cx| app::pick_clip(id, false, cx));
                }
            }
            _ => return false,
        }
        true
    }
}

fn ago(secs: u64, now: u64, pt: bool) -> String {
    let d = now.saturating_sub(secs);
    match d {
        0..60 => if pt { "agora" } else { "now" }.into(),
        60..3600 => format!("{} min", d / 60),
        3600..86_400 => format!("{} h", d / 3600),
        _ => format!("{} d", d / 86_400),
    }
}

fn size_label(bytes: u64) -> String {
    if bytes >= 1 << 20 {
        format!("{:.1} MB", bytes as f64 / f64::from(1u32 << 20))
    } else {
        format!("{} KB", bytes.div_ceil(1024))
    }
}

impl ClipboardView {
    /// The visible rows of the list.
    fn rows(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let theme = cx.theme().clone();
        let now = app::now_secs();
        range
            .filter_map(|row| Some((row, *self.ids.get(row)?)))
            .filter_map(|(row, id)| {
                let st = cx.global::<Keywright>();
                let pt = st.pt();
                let item = st.history.get(id)?;
                let special = item.content.text().and_then(special);
                let icon: Icon = match (&item.content, special) {
                    (_, Some(Special::Link(_))) => Lucide::Globe.into(),
                    (Content::Text(_) | Content::Rich { .. }, _) => Lucide::Type.into(),
                    (Content::Files(_), _) => IconName::Folder.into(),
                    (Content::Image { .. }, _) => Lucide::Image.into(),
                };
                let active = row == self.selected;
                let muted = if active {
                    widgets::chosen_muted(cx)
                } else {
                    theme.muted_foreground
                };
                // A copied colour shows itself.
                let mark = match special {
                    Some(Special::Colour(c)) => div()
                        .size(px(16.))
                        .flex_shrink_0()
                        .rounded(px(5.))
                        .border_1()
                        .border_color(theme.border)
                        .bg(super::theme::hex(c))
                        .into_any_element(),
                    _ if active => icon.small().into_any_element(),
                    _ => icon
                        .small()
                        .text_color(Hue::Text.icon(cx))
                        .into_any_element(),
                };
                let el = h_flex()
                    .id(("c", row))
                    .w_full()
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .items_center()
                    .map(|d| {
                        if active {
                            widgets::chosen(d, cx)
                        } else {
                            widgets::not_chosen(d, cx).hover(|d| d.bg(theme.list_hover))
                        }
                    })
                    .child(
                        div()
                            .w(px(12.))
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(muted)
                            .when(row < 9, |d| d.child(format!("{}", row + 1))),
                    )
                    .child(mark)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .child(item.title()),
                    )
                    .when(item.pinned, |d| {
                        d.child(Icon::new(Lucide::Pin).xsmall().when(!active, |i| {
                            i.text_color(super::theme::look(cx).accent_text())
                        }))
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(muted)
                            .child(ago(item.time, now, pt)),
                    )
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _, _| {
                            this.drag_from = Some((id, ev.position));
                        }),
                    )
                    .on_mouse_move(cx.listener(move |this, ev: &MouseMoveEvent, window, cx| {
                        this.maybe_drag(ev, window, cx);
                    }))
                    .on_click(cx.listener(move |this, ev: &ClickEvent, _, cx| {
                        this.drag_from = None;
                        this.select(row, cx);
                        if ev.click_count() >= 2 || ev.modifiers().control {
                            cx.defer(move |cx| app::pick_clip(id, false, cx));
                        }
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            this.selected = row;
                            cx.notify();
                        }),
                    )
                    .context_menu(move |menu, window, cx| {
                        // Read when it opens: a copy can be megabytes.
                        let st = cx.global::<Keywright>();
                        match st.history.get(id).map(|i| (i.content.clone(), i.pinned)) {
                            Some((c, pinned)) => item_menu(menu, window, cx, id, &c, pinned, pt),
                            None => menu,
                        }
                    });
                Some(el.into_any_element())
            })
            .collect()
    }

    /// The text under or instead of the picture: selectable, in the font
    /// that keeps columns aligned.
    fn selectable(id: u64, shown: SharedString, cx: &App) -> Div {
        let t = cx.theme();
        div()
            .w_full()
            .min_w_0()
            .whitespace_normal()
            .text_sm()
            .font_family("Cascadia Mono")
            .cursor_text()
            .child(base::SelectableText::new(("clip-text", id), shown).selection_color(t.selection))
    }

    /// The right side: what the item is, its buttons and its content.
    fn detail(&mut self, id: u64, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let theme = cx.theme().clone();
        let has_part = base::TextSelection::has_selection(window, cx);
        let st = cx.global::<Keywright>();
        let (pt, lang) = (st.pt(), st.lang);
        let tr = move |en: &'static str, p: &'static str| if pt { p } else { en };
        let item = st.history.get(id)?;
        let pinned = item.pinned;
        let is_text = item.content.text().is_some();
        let rich = matches!(item.content, Content::Rich { .. });
        let image = match &item.content {
            Content::Image {
                blob,
                width,
                height,
                bytes,
            } => Some((blob.clone(), *width, *height, *bytes)),
            _ => None,
        };
        let files = match &item.content {
            Content::Files(f) => f.clone(),
            _ => Vec::new(),
        };
        // Only the text read from a picture is offered whole; it is short.
        let seen = image.as_ref().and(item.any_text()).map(str::to_string);
        let (link, colour) = match item.content.text().and_then(special) {
            Some(Special::Link(l)) => (Some(l.to_string()), None),
            Some(Special::Colour(c)) => (None, Some(c)),
            None => (None, None),
        };
        let mut meta = vec![ago(item.time, app::now_secs(), pt)];
        meta.extend(item.source.clone());

        let mut content = v_flex().w_full().gap_2();
        if let Some((blob, w, h, bytes)) = &image {
            meta.push(format!("{w} × {h}"));
            meta.push(size_label(*bytes));
            content = match self.image_for(blob, cx) {
                Some(image) => content.child(
                    img(ImageSource::Image(image))
                        .max_w_full()
                        .max_h(px(250.))
                        .rounded(super::theme::look(cx).small_radius())
                        .object_fit(ObjectFit::Contain),
                ),
                None => content.child(div().text_sm().text_color(theme.danger).child(tr(
                    "The image is no longer in the vault.",
                    "A imagem não está mais no cofre.",
                ))),
            };
        }
        if let Some((text, s)) = self.text_for(id, cx) {
            if let Some(copy) = seen {
                content = content.child(
                    h_flex()
                        .gap_1()
                        .items_center()
                        .child(
                            div()
                                .flex_1()
                                .text_xs()
                                .text_color(theme.muted_foreground)
                                .child(tr("Text in the image", "Texto na imagem")),
                        )
                        .child(
                            Button::new("p-imgtext")
                                .ghost()
                                .xsmall()
                                .icon(Lucide::Copy)
                                .label(tr("Copy text", "Copiar texto"))
                                .on_click(move |_, _, cx| {
                                    super::menus::copy_text(copy.clone(), cx)
                                }),
                        ),
                );
            }
            meta.push(if pt {
                format!(
                    "{} · {}",
                    count(s.chars, "caractere", "caracteres"),
                    count(s.lines, "linha", "linhas")
                )
            } else {
                format!(
                    "{} · {}",
                    count(s.chars, "character", "characters"),
                    count(s.lines, "line", "lines")
                )
            });
            if let Some(c) = colour {
                let (r, g, b) = ((c >> 16) & 0xFF, (c >> 8) & 0xFF, c & 0xFF);
                let rgb = format!("rgb({r}, {g}, {b})");
                let copy = rgb.clone();
                content = content
                    .child(
                        div()
                            .w_full()
                            .h(px(120.))
                            .rounded(super::theme::look(cx).small_radius())
                            .border_1()
                            .border_color(theme.border)
                            .bg(super::theme::hex(c)),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(div().flex_1().text_sm().child(rgb))
                            .child(
                                Button::new("p-rgb")
                                    .ghost()
                                    .xsmall()
                                    .icon(Lucide::Copy)
                                    .label(tr("Copy as RGB", "Copiar em RGB"))
                                    .on_click(move |_, _, cx| {
                                        super::menus::copy_text(copy.clone(), cx)
                                    }),
                            ),
                    );
            }
            content = content.child(Self::selectable(id, text, cx));
            if s.chars > PREVIEW_CHARS {
                content = content.child(widgets::muted(
                    tr(
                        "Showing the first 20,000 characters.",
                        "Mostrando os primeiros 20.000 caracteres.",
                    ),
                    cx,
                ));
            }
        }
        if !files.is_empty() {
            content = content.text_sm().children(
                files
                    .iter()
                    .take(40)
                    .map(|p| div().truncate().child(p.clone())),
            );
        }

        let buttons = h_flex().gap_1().flex_wrap().items_center();
        let buttons = if has_part {
            buttons
                .child(
                    Button::new("p-part-copy")
                        .primary()
                        .xsmall()
                        .icon(Lucide::Copy)
                        .label(tr("Copy selection", "Copiar seleção"))
                        .tooltip("Ctrl+C")
                        .on_click(|_, window, cx| {
                            Self::copy_part(window, cx);
                        }),
                )
                .child(
                    Button::new("p-part-paste")
                        .xsmall()
                        .label(tr("Paste selection", "Colar seleção"))
                        .tooltip("Enter")
                        .on_click(|_, window, cx| {
                            Self::paste_part(window, cx);
                        }),
                )
        } else {
            let transforms: Vec<(&'static str, String)> = TRANSFORMS
                .iter()
                .filter(|t| **t != "plain")
                .map(|t| {
                    let label = actions::find(&format!("text.{t}"))
                        .map_or_else(|| (*t).to_string(), |a| a.label(lang).to_string());
                    (*t, label)
                })
                .collect();
            buttons
                .child(
                    Button::new("p-paste")
                        .primary()
                        .xsmall()
                        .label(tr("Paste", "Colar"))
                        .tooltip("Enter")
                        .on_click(move |_, _, cx| app::pick_clip(id, false, cx)),
                )
                .child(
                    Button::new("p-copy")
                        .xsmall()
                        .label(tr("Copy", "Copiar"))
                        .tooltip("Ctrl+C")
                        .on_click(move |_, _, cx| app::copy_clip(id, cx)),
                )
                .when_some(link, |d, l| {
                    d.child(
                        Button::new("p-open")
                            .xsmall()
                            .icon(IconName::ExternalLink)
                            .label(tr("Open", "Abrir"))
                            .on_click(move |_, _, cx| {
                                shell::open_str(&l);
                                cx.defer(|cx| super::close(Popup::Clipboard, cx));
                            }),
                    )
                })
                .when(rich, |d| {
                    d.child(
                        Button::new("p-plain")
                            .xsmall()
                            .label(tr("Plain text", "Texto puro"))
                            .tooltip("Shift+Enter")
                            .on_click(move |_, _, cx| app::pick_clip(id, true, cx)),
                    )
                })
                .when(is_text, |d| {
                    d.child(
                        Button::new("p-tf")
                            .xsmall()
                            .label(tr("Transform", "Transformar"))
                            .dropdown_caret(true)
                            .dropdown_menu(move |mut menu, _, _| {
                                for (t, label) in &transforms {
                                    let t = *t;
                                    menu = menu.item(PopupMenuItem::new(label.clone()).on_click(
                                        move |_, _, cx| app::pick_clip_transformed(id, t, cx),
                                    ));
                                }
                                menu
                            }),
                    )
                })
        };
        let buttons = buttons
            .child(div().flex_1())
            .child(
                Button::new("p-pin")
                    .ghost()
                    .xsmall()
                    .icon(if pinned { Lucide::PinOff } else { Lucide::Pin })
                    .accessibility_label(if pinned {
                        tr("Unpin", "Desafixar")
                    } else {
                        tr("Pin", "Fixar")
                    })
                    .tooltip(if pinned {
                        tr("Unpin (Ctrl+P)", "Desafixar (Ctrl+P)")
                    } else {
                        tr("Pin (Ctrl+P)", "Fixar (Ctrl+P)")
                    })
                    .on_click(move |_, _, cx| app::toggle_pin(id, cx)),
            )
            .child(
                Button::new("p-del")
                    .ghost()
                    .xsmall()
                    .icon(Lucide::Trash)
                    .accessibility_label(tr("Delete (Del)", "Apagar (Del)"))
                    .tooltip(tr("Delete (Del)", "Apagar (Del)"))
                    .on_click(move |_, _, cx| app::remove_clip(id, cx)),
            );
        Some(
            v_flex()
                .size_full()
                .child(div().w_full().p_2().child(buttons))
                .child(
                    div()
                        .relative()
                        .flex_1()
                        .min_h_0()
                        .w_full()
                        .child(
                            div()
                                .id("clip-preview")
                                .size_full()
                                .pl_3()
                                .pr_4()
                                .pb_3()
                                .overflow_y_scroll()
                                .track_scroll(&self.preview_scroll)
                                .child(content),
                        )
                        .child(widgets::bar("clip-preview-bar", &self.preview_scroll)),
                )
                .child(
                    div()
                        .w_full()
                        .px_3()
                        .py_1p5()
                        .truncate()
                        .text_xs()
                        .text_color(theme.muted_foreground)
                        .child(meta.join(" · ")),
                ),
        )
    }
}

impl Render for ClipboardView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let st = cx.global::<Keywright>();
        let pt = st.pt();
        let tr = move |en: &'static str, p: &'static str| if pt { p } else { en };
        let enabled = st.settings.clipboard.enabled;
        let paused = st.capture_paused;
        let total = st.history.items.len();
        let filters: Vec<(Filter, Option<Lucide>, &'static str)> = Filter::ALL
            .into_iter()
            .map(|f| (f, None, f.label(pt)))
            .collect();
        let me = cx.weak_entity();
        let tabs = widgets::tabs("f", &filters, self.filter, cx, move |f, _, cx| {
            let _ = me.update(cx, |this, cx| {
                this.filter = f;
                this.restart(cx);
            });
        });

        let message = |text: &'static str| {
            div()
                .flex_1()
                .p_4()
                .text_sm()
                .text_color(theme.muted_foreground)
                .whitespace_normal()
                .child(text)
                .into_any_element()
        };
        let body: AnyElement = if !enabled {
            message(tr(
                "The history is off. Turn it on in Settings → Clipboard.",
                "O histórico está desligado. Ligue em Configurações → Área de transferência.",
            ))
        } else if self.ids.is_empty() {
            message(if total == 0 {
                tr(
                    "Nothing copied yet. Text, screenshots and files show up here.",
                    "Nada copiado ainda. Textos, prints e arquivos aparecem aqui.",
                )
            } else {
                tr("Nothing found.", "Nada encontrado.")
            })
        } else {
            let detail = self
                .current()
                .and_then(|id| self.detail(id, window, cx))
                .unwrap_or_else(div);
            let rows = uniform_list(
                "clip-list",
                self.ids.len(),
                cx.processor(|this, range, _, cx| this.rows(range, cx)),
            )
            .track_scroll(&self.list)
            .size_full()
            .pl_2()
            .pr_4()
            .py_2();
            h_flex()
                .flex_1()
                .min_h_0()
                .items_start()
                .child(
                    div()
                        .relative()
                        .w(relative(0.46))
                        .h_full()
                        .child(rows)
                        .child(widgets::bar("clip-list-bar", &self.list)),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .border_l_1()
                        .border_color(theme.border)
                        .child(detail),
                )
                .into_any_element()
        };
        let hint = tr(
            "Enter paste · Ctrl+C copy · select text to take a part · Tab filter · Esc close",
            "Enter cola · Ctrl+C copia · selecione um trecho para levar só ele · Tab filtra · Esc fecha",
        );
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
                super::search_bar(Lucide::Clipboard, Hue::Text, &self.input, cx)
                    .when(paused, |d| {
                        d.child(
                            div()
                                .text_xs()
                                .text_color(theme.warning)
                                .child(tr("Paused", "Pausado")),
                        )
                    })
                    .child(tabs),
            )
            .child(body)
            .child(super::hint(hint, cx))
    }
}

pub fn toggle(cx: &mut App) {
    let anchor = Anchor::from_setting(&cx.global::<Keywright>().settings.clipboard.position);
    let options = super::popup_options_at(860., 500., anchor, cx);
    super::toggle(Popup::Clipboard, options, cx, |window, cx| {
        cx.new(|cx| ClipboardView::new(window, cx))
    });
}

/// Label of a "Paste as" format.
fn paste_as_label(format: &str, pt: bool) -> &'static str {
    let (en, p) = match format {
        "table_markdown" => ("Table (Markdown)", "Tabela (Markdown)"),
        "table_csv" => ("Table as CSV (,)", "Tabela em CSV (,)"),
        "table_csv_semicolon" => ("Table as CSV (;) for Excel", "Tabela em CSV (;) para Excel"),
        "bullets" => ("Bulleted list", "Lista com marcadores"),
        "numbered" => ("Numbered list", "Lista numerada"),
        "one_line" => ("One line", "Uma linha só"),
        _ => ("Text", "Texto"),
    };
    if pt { p } else { en }
}

/// Right-click menu of a history item.
fn item_menu(
    mut menu: PopupMenu,
    window: &mut Window,
    cx: &mut Context<PopupMenu>,
    id: u64,
    content: &Content,
    pinned: bool,
    pt: bool,
) -> PopupMenu {
    let tr = move |en: &'static str, p: &'static str| if pt { p } else { en };
    menu = menu.item(
        PopupMenuItem::new(tr("Paste", "Colar"))
            .icon(Lucide::ClipboardPaste)
            .on_click(move |_, _, cx| app::pick_clip(id, false, cx)),
    );
    if matches!(content, Content::Rich { .. }) {
        menu = menu.item(
            PopupMenuItem::new(tr("Paste as plain text", "Colar como texto simples"))
                .on_click(move |_, _, cx| app::pick_clip(id, true, cx)),
        );
    }
    if let Content::Text(t) | Content::Rich { text: t, .. } = content {
        let t = t.clone();
        menu = menu.item(
            PopupMenuItem::new(tr("Copy without pasting", "Copiar sem colar"))
                .icon(IconName::Copy)
                .on_click(move |_, _, cx| super::menus::copy_text(t.clone(), cx)),
        );
        let t2 = content.text().map(str::to_string).unwrap_or_default();
        // Only on request: a submenu that lists what fits this text.
        let formats = keywright_core::text::paste_as_options(&t2);
        if !formats.is_empty() {
            menu = menu.submenu(
                tr("Paste as", "Colar como"),
                window,
                cx,
                move |mut m, _, _| {
                    for f in &formats {
                        let f = *f;
                        m = m.item(
                            PopupMenuItem::new(paste_as_label(f, pt))
                                .on_click(move |_, _, cx| app::pick_clip_as(id, f, cx)),
                        );
                    }
                    m
                },
            );
        }
        if t2.starts_with("http://") || t2.starts_with("https://") {
            let url = t2.trim().to_string();
            menu = menu.item(
                PopupMenuItem::new(tr("Open link", "Abrir link"))
                    .icon(Lucide::Globe)
                    .on_click(move |_, _, _| shell::open_str(&url)),
            );
        }
    }
    if let Content::Files(files) = content {
        let (open, first) = (files.clone(), files.first().cloned().unwrap_or_default());
        let shelf = files.clone();
        menu = menu
            .item(
                PopupMenuItem::new(tr("Open", "Abrir"))
                    .icon(IconName::ExternalLink)
                    .on_click(move |_, _, _| {
                        for f in &open {
                            shell::open_str(f);
                        }
                    }),
            )
            .item(
                PopupMenuItem::new(tr("Show in folder", "Mostrar na pasta"))
                    .icon(IconName::FolderOpen)
                    .on_click(move |_, _, _| shell::reveal(&first)),
            )
            .item(
                PopupMenuItem::new(tr("Add to the shelf", "Pôr na prateleira"))
                    .icon(IconName::Inbox)
                    .on_click(move |_, _, cx| app::shelf_add(shelf.clone(), cx)),
            );
    }
    menu.separator()
        .item(
            PopupMenuItem::new(if pinned {
                tr("Unpin", "Desafixar")
            } else {
                tr("Pin", "Fixar")
            })
            .icon(Lucide::Pin)
            .on_click(move |_, _, cx| app::toggle_pin(id, cx)),
        )
        .item(
            PopupMenuItem::new(tr("Delete", "Apagar"))
                .icon(Lucide::Trash)
                .on_click(move |_, _, cx| app::remove_clip(id, cx)),
        )
}
