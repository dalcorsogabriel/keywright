//! Clipboard history popup (Hyper+V by default; Win+V stays Windows' own).
//! Search, type filters, image previews, quick paste with Ctrl+1..9, plain
//! paste with Shift+Enter and text transformations.

use std::sync::Arc;

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::menu::{ContextMenuExt as _, DropdownMenu as _, PopupMenu, PopupMenuItem};
use gpui_kit::component::{ActiveTheme as _, Icon, IconName, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use keywright_core::actions;
use keywright_core::clip::{Content, Item};
use keywright_core::text::TRANSFORMS;

use super::{Anchor, Nav, Navigable, Popup};
use crate::ui::assets::Lucide;
use crate::win::app::{self, Keywright};
use crate::win::shell;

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
    scroll: ScrollHandle,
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
                    this.selected = 0;
                    this.refresh(cx);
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
            scroll: ScrollHandle::new(),
            drag_from: None,
            _subs: subs,
        };
        v.refresh(cx);
        v
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let q = self.input.read(cx).value().to_string();
        let st = cx.global::<Keywright>();
        self.ids = st
            .history
            .view(&q, self.filter.kind())
            .iter()
            .take(500)
            .map(|i| i.id)
            .collect();
        self.selected = self.selected.min(self.ids.len().saturating_sub(1));
        cx.notify();
    }

    fn current(&self) -> Option<u64> {
        self.ids.get(self.selected).copied()
    }

    fn select(&mut self, i: usize, cx: &mut Context<Self>) {
        self.selected = i;
        self.scroll.scroll_to_item(i);
        cx.notify();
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
    fn nav(&mut self, nav: Nav, _window: &mut Window, cx: &mut Context<Self>) -> bool {
        match nav {
            Nav::Up | Nav::Down => {
                let i = super::step(self.selected, self.ids.len(), nav == Nav::Down);
                self.select(i, cx);
            }
            Nav::Enter { shift, .. } => self.pick(shift, cx),
            Nav::Tab { shift } => {
                let n = Filter::ALL.len();
                let i = Filter::ALL
                    .iter()
                    .position(|f| *f == self.filter)
                    .unwrap_or(0);
                self.filter = Filter::ALL[if shift { (i + n - 1) % n } else { (i + 1) % n }];
                self.selected = 0;
                self.refresh(cx);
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

impl Render for ClipboardView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme().clone();
        let st = cx.global::<Keywright>();
        let pt = st.pt();
        let lang = st.lang;
        let enabled = st.settings.clipboard.enabled;
        let paused = st.capture_paused;
        let total = st.history.items.len();
        let now = app::now_secs();
        let items: Vec<Item> = self
            .ids
            .iter()
            .filter_map(|id| st.history.get(*id).cloned())
            .collect();
        let selected = items.get(self.selected).cloned();

        let mut chips = h_flex().gap_1();
        for f in Filter::ALL {
            let active = f == self.filter;
            chips = chips.child(
                div()
                    .id(SharedString::from(format!("f-{f:?}")))
                    .px_2()
                    .py_0p5()
                    .rounded(px(10.))
                    .text_xs()
                    .cursor_pointer()
                    .when(active, |d| {
                        d.bg(theme.primary).text_color(theme.primary_foreground)
                    })
                    .when(!active, |d| {
                        d.bg(theme.secondary).hover(|d| d.bg(theme.secondary_hover))
                    })
                    .child(f.label(pt))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.filter = f;
                        this.selected = 0;
                        this.refresh(cx);
                    })),
            );
        }

        let rows: Vec<AnyElement> = items
            .iter()
            .enumerate()
            .map(|(row, item)| {
                let active = row == self.selected;
                let icon: Icon = match &item.content {
                    Content::Text(_) | Content::Rich { .. } => Lucide::Type.into(),
                    Content::Files(_) => IconName::Folder.into(),
                    Content::Image { .. } => Lucide::Image.into(),
                };
                let id = item.id;
                h_flex()
                    .id(("c", row))
                    .gap_2()
                    .px_2()
                    .py_1p5()
                    .rounded(px(6.))
                    .when(active, |d| d.bg(theme.list_active))
                    .hover(|d| d.bg(theme.list_hover))
                    .child(
                        div()
                            .w(px(14.))
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(if row < 9 {
                                format!("{}", row + 1)
                            } else {
                                String::new()
                            }),
                    )
                    .child(icon.text_color(theme.muted_foreground))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_sm()
                            .child(item.content.summary()),
                    )
                    .when(item.pinned, |d| {
                        d.child(Icon::new(Lucide::Pin).text_color(theme.primary))
                    })
                    .child(
                        div()
                            .flex_shrink_0()
                            .text_xs()
                            .text_color(theme.muted_foreground)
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
                        this.selected = row;
                        if ev.click_count() >= 2 || ev.modifiers().control {
                            cx.defer(move |cx| app::pick_clip(id, false, cx));
                        }
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |this, _, _, cx| {
                            this.selected = row;
                            cx.notify();
                        }),
                    )
                    .context_menu({
                        let content = item.content.clone();
                        let pinned = item.pinned;
                        move |menu, window, cx| {
                            item_menu(menu, window, cx, id, &content, pinned, pt)
                        }
                    })
                    .into_any_element()
            })
            .collect();

        let preview: AnyElement = match &selected {
            Some(item) => {
                let id = item.id;
                let meta = {
                    let src = item.source.clone().unwrap_or_default();
                    let when = ago(item.time, now, pt);
                    if src.is_empty() {
                        when
                    } else {
                        format!("{when} · {src}")
                    }
                };
                let content: AnyElement = match &item.content {
                    Content::Image {
                        blob,
                        width,
                        height,
                        bytes,
                    } => match self.image_for(blob, cx) {
                        Some(image) => v_flex()
                            .gap_2()
                            .child(
                                img(ImageSource::Image(image))
                                    .max_w_full()
                                    .max_h(px(260.))
                                    .object_fit(ObjectFit::Contain),
                            )
                            .child(
                                div()
                                    .text_xs()
                                    .text_color(theme.muted_foreground)
                                    .child(format!("{width} × {height} · {}", size_label(*bytes))),
                            )
                            .into_any_element(),
                        None => div()
                            .text_sm()
                            .text_color(theme.danger)
                            .child(if pt {
                                "A imagem não está mais no cofre."
                            } else {
                                "The image is no longer in the vault."
                            })
                            .into_any_element(),
                    },
                    Content::Text(s) | Content::Rich { text: s, .. } => {
                        let st = keywright_core::text::stats(s);
                        let n = |v: usize, one: &str, many: &str| {
                            format!("{v} {}", if v == 1 { one } else { many })
                        };
                        v_flex()
                            .gap_2()
                            .child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .whitespace_normal()
                                    .text_sm()
                                    .font_family("Cascadia Mono")
                                    .child(s.chars().take(3000).collect::<String>()),
                            )
                            .child(div().text_xs().text_color(theme.muted_foreground).child(
                                if pt {
                                    format!(
                                        "{} · {} · {}",
                                        n(st.chars, "caractere", "caracteres"),
                                        n(st.words, "palavra", "palavras"),
                                        n(st.lines, "linha", "linhas")
                                    )
                                } else {
                                    format!(
                                        "{} · {} · {}",
                                        n(st.chars, "character", "characters"),
                                        n(st.words, "word", "words"),
                                        n(st.lines, "line", "lines")
                                    )
                                },
                            ))
                            .when(matches!(item.content, Content::Rich { .. }), |d| {
                                d.child(div().text_xs().text_color(theme.muted_foreground).child(
                                    if pt {
                                        "Com formatação. Shift+Enter cola só o texto."
                                    } else {
                                        "Formatted. Shift+Enter pastes plain text."
                                    },
                                ))
                            })
                            .into_any_element()
                    }
                    Content::Files(f) => v_flex()
                        .gap_1()
                        .text_sm()
                        .children(f.iter().take(40).map(|p| div().truncate().child(p.clone())))
                        .into_any_element(),
                };
                let is_text = item.content.text().is_some();
                let pinned = item.pinned;
                let transforms: Vec<(String, String)> = TRANSFORMS
                    .iter()
                    .filter(|t| **t != "plain")
                    .map(|t| {
                        let label = actions::find(&format!("text.{t}"))
                            .map_or_else(|| (*t).to_string(), |a| a.label(lang).to_string());
                        ((*t).to_string(), label)
                    })
                    .collect();
                v_flex()
                    .gap_3()
                    .child(
                        h_flex()
                            .gap_1()
                            .flex_wrap()
                            .child(
                                Button::new("p-paste")
                                    .primary()
                                    .xsmall()
                                    .label(if pt { "Colar" } else { "Paste" })
                                    .on_click(move |_, _, cx| app::pick_clip(id, false, cx)),
                            )
                            .when(is_text, |d| {
                                d.child(
                                    Button::new("p-plain")
                                        .outline()
                                        .xsmall()
                                        .label(if pt { "Texto puro" } else { "Plain text" })
                                        .on_click(move |_, _, cx| app::pick_clip(id, true, cx)),
                                )
                                .child(
                                    Button::new("p-tf")
                                        .outline()
                                        .xsmall()
                                        .label(if pt { "Transformar" } else { "Transform" })
                                        .dropdown_caret(true)
                                        .dropdown_menu(move |mut menu, _, _| {
                                            for (t, label) in &transforms {
                                                let t = t.clone();
                                                menu = menu.item(
                                                    PopupMenuItem::new(label.clone()).on_click(
                                                        move |_, _, cx| {
                                                            app::pick_clip_transformed(id, &t, cx)
                                                        },
                                                    ),
                                                );
                                            }
                                            menu
                                        }),
                                )
                            })
                            .child(
                                Button::new("p-pin")
                                    .ghost()
                                    .xsmall()
                                    .icon(if pinned { Lucide::PinOff } else { Lucide::Pin })
                                    .accessibility_label(match (pinned, pt) {
                                        (true, true) => "Desafixar",
                                        (true, false) => "Unpin",
                                        (false, true) => "Fixar",
                                        (false, false) => "Pin",
                                    })
                                    .tooltip(if pinned {
                                        if pt {
                                            "Desafixar (Ctrl+P)"
                                        } else {
                                            "Unpin (Ctrl+P)"
                                        }
                                    } else if pt {
                                        "Fixar (Ctrl+P)"
                                    } else {
                                        "Pin (Ctrl+P)"
                                    })
                                    .on_click(move |_, _, cx| app::toggle_pin(id, cx)),
                            )
                            .child(
                                Button::new("p-del")
                                    .ghost()
                                    .xsmall()
                                    .icon(Lucide::Trash)
                                    .accessibility_label(if pt {
                                        "Apagar (Del)"
                                    } else {
                                        "Delete (Del)"
                                    })
                                    .tooltip(if pt { "Apagar (Del)" } else { "Delete (Del)" })
                                    .on_click(move |_, _, cx| app::remove_clip(id, cx)),
                            ),
                    )
                    .child(content)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(meta),
                    )
                    .into_any_element()
            }
            None => div().into_any_element(),
        };

        let message = |text: String| {
            div()
                .p_4()
                .text_sm()
                .text_color(theme.muted_foreground)
                .whitespace_normal()
                .child(text)
                .into_any_element()
        };
        let body: AnyElement = if !enabled {
            message(
                if pt {
                    "O histórico está desligado. Ligue em Configurações → Área de transferência."
                } else {
                    "The history is off. Turn it on in Settings → Clipboard."
                }
                .into(),
            )
        } else if items.is_empty() {
            message(if total == 0 {
                if pt {
                    "Nada copiado ainda. Copie algo (texto, print, arquivos) e aparece aqui."
                } else {
                    "Nothing copied yet. Copy something (text, a screenshot, files) and it shows up here."
                }
                .into()
            } else if pt {
                "Nada encontrado.".into()
            } else {
                "Nothing found.".into()
            })
        } else {
            h_flex()
                .flex_1()
                .min_h_0()
                .items_start()
                .child(
                    v_flex()
                        .id("clip-list")
                        .w(relative(0.55))
                        .h_full()
                        .p_1()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .children(rows),
                )
                .child(
                    div()
                        .id("clip-preview")
                        .flex_1()
                        .min_w_0()
                        .h_full()
                        .p_3()
                        .border_l_1()
                        .border_color(theme.border)
                        .overflow_y_scroll()
                        .child(preview),
                )
                .into_any_element()
        };
        let hint = if pt {
            "Enter cola · Shift+Enter texto puro · Ctrl+1–9 cola rápido · Ctrl+P fixa · Del apaga · Tab filtra · Esc fecha"
        } else {
            "Enter paste · Shift+Enter plain · Ctrl+1–9 quick paste · Ctrl+P pin · Del delete · Tab filter · Esc close"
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
                v_flex()
                    .p_2()
                    .gap_2()
                    .border_b_1()
                    .border_color(theme.border)
                    .child(
                        Input::new(&self.input)
                            .appearance(false)
                            .prefix(Icon::new(Lucide::Clipboard)),
                    )
                    .child(
                        h_flex()
                            .gap_2()
                            .items_center()
                            .child(chips)
                            .child(div().flex_1())
                            .when(paused, |d| {
                                d.child(div().text_xs().text_color(theme.warning).child(if pt {
                                    "Captura pausada"
                                } else {
                                    "Capture paused"
                                }))
                            }),
                    ),
            )
            .child(body)
            .child(super::hint(hint, cx))
    }
}

pub fn toggle(cx: &mut App) {
    let anchor = Anchor::from_setting(&cx.global::<Keywright>().settings.clipboard.position);
    let options = super::popup_options_at(760., 460., anchor, cx);
    super::toggle(Popup::Clipboard, options, cx, |window, cx| {
        cx.new(|cx| ClipboardView::new(window, cx))
    });
}

/// Right-click menu of a history item.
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
