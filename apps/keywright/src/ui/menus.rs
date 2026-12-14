//! Right-click menus shared by several popups.

use gpui_kit::component::IconName;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::*;
use keywright_core::clip::Content;

use crate::ui::assets::Lucide;
use crate::win::app::{self, Keywright};
use crate::win::shell;

/// Copies text and says so on screen.
pub fn copy_text(text: String, cx: &mut App) {
    let st = cx.global::<Keywright>();
    let msg = format!("{} {}", st.tr("Copied:", "Copiado:"), short(&text, 48));
    app::copy_content(Content::Text(text), cx);
    crate::ui::osd::show(&msg, cx);
}

fn short(s: &str, max: usize) -> String {
    let one_line = s.lines().next().unwrap_or_default();
    if one_line.chars().count() > max {
        let cut: String = one_line.chars().take(max - 1).collect();
        format!("{cut}…")
    } else {
        one_line.to_string()
    }
}

fn name_of(p: &str) -> String {
    p.rsplit(['\\', '/']).next().unwrap_or(p).to_string()
}

/// What a file menu offers besides the common entries.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FileMenuFrom {
    Search,
    Shelf,
}

/// Open, open with, show in folder, terminal, copy path/name/file,
/// properties (and add to / remove from the shelf). `paths` are the items
/// the menu acts on (several when more than one is selected).
pub fn files(
    mut menu: PopupMenu,
    paths: Vec<String>,
    from: FileMenuFrom,
    pt: bool,
    after_open: impl Fn(&mut App) + Clone + 'static,
) -> PopupMenu {
    let tr = move |en: &'static str, p: &'static str| if pt { p } else { en };
    let one = paths.len() == 1;
    let first = paths.first().cloned().unwrap_or_default();
    {
        let (paths, after) = (paths.clone(), after_open.clone());
        menu = menu.item(
            PopupMenuItem::new(tr("Open", "Abrir"))
                .icon(IconName::ExternalLink)
                .on_click(move |_, _, cx| {
                    for p in &paths {
                        shell::open_str(p);
                    }
                    after(cx);
                }),
        );
    }
    // Network paths are not asked (a disconnected share blocks for seconds).
    let folder = !first.starts_with("\\\\") && std::path::Path::new(&first).is_dir();
    if one && !folder {
        let p = first.clone();
        menu = menu.item(
            PopupMenuItem::new(tr("Open with…", "Abrir com…"))
                .on_click(move |_, _, _| shell::open_with(&p)),
        );
    }
    {
        let p = first.clone();
        menu = menu.item(
            PopupMenuItem::new(tr("Show in folder", "Mostrar na pasta"))
                .icon(IconName::FolderOpen)
                .on_click(move |_, _, _| shell::reveal(&p)),
        );
    }
    {
        let dir = shell::folder_of(&first);
        menu = menu.item(
            PopupMenuItem::new(tr("Open terminal here", "Abrir terminal aqui"))
                .icon(Lucide::Terminal)
                .on_click(move |_, _, _| shell::terminal_at(&dir)),
        );
    }
    menu = menu.separator();
    {
        let paths = paths.clone();
        menu = menu.item(
            PopupMenuItem::new(if one {
                tr("Copy path", "Copiar caminho")
            } else {
                tr("Copy paths", "Copiar caminhos")
            })
            .icon(IconName::Copy)
            .on_click(move |_, _, cx| copy_text(paths.join("\r\n"), cx)),
        );
    }
    {
        let names: Vec<String> = paths.iter().map(|p| name_of(p)).collect();
        menu = menu.item(
            PopupMenuItem::new(if one {
                tr("Copy name", "Copiar nome")
            } else {
                tr("Copy names", "Copiar nomes")
            })
            .on_click(move |_, _, cx| copy_text(names.join("\r\n"), cx)),
        );
    }
    {
        let paths = paths.clone();
        menu = menu.item(
            PopupMenuItem::new(if one {
                tr(
                    "Copy file (paste it in Explorer)",
                    "Copiar arquivo (cole no Explorer)",
                )
            } else {
                tr(
                    "Copy files (paste them in Explorer)",
                    "Copiar arquivos (cole no Explorer)",
                )
            })
            .on_click(move |_, _, cx| {
                app::copy_content(Content::Files(paths.clone()), cx);
                let st = cx.global::<Keywright>();
                let msg = st.tr("Copied: paste it in a folder", "Copiado: cole numa pasta");
                crate::ui::osd::show(msg, cx);
            }),
        );
    }
    menu = menu.separator();
    match from {
        FileMenuFrom::Search => {
            let paths = paths.clone();
            menu = menu.item(
                PopupMenuItem::new(tr("Add to the shelf", "Pôr na prateleira"))
                    .icon(IconName::Inbox)
                    .on_click(move |_, _, cx| app::shelf_add(paths.clone(), cx)),
            );
        }
        FileMenuFrom::Shelf => {
            let paths = paths.clone();
            menu = menu.item(
                PopupMenuItem::new(tr("Remove from the shelf", "Tirar da prateleira"))
                    .icon(IconName::Close)
                    .on_click(move |_, _, cx| {
                        for p in &paths {
                            app::shelf_remove(p, cx);
                        }
                    }),
            );
        }
    }
    if one {
        let p = first;
        menu = menu.item(
            PopupMenuItem::new(tr("Properties", "Propriedades"))
                .icon(Lucide::Info)
                .on_click(move |_, _, _| shell::properties(&p)),
        );
    }
    menu
}
