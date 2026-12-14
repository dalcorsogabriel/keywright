//! Dragging clipboard items out to other apps (OLE drag and drop).
//!
//! The data object is the shell's own (`SHCreateDataObject`, empty) filled
//! with `SetData`, and the drop source is the shell's default
//! (`SHDoDragDrop` with no source), so no COM object is implemented here.
//!
//! `SHDoDragDrop` runs a modal loop that keeps dispatching window messages.
//! It must therefore be called from a foreground task, never from inside a
//! GPUI event handler or `update` (the app state would be borrowed while our
//! own windows receive messages, D-023).

use std::path::PathBuf;

use windows::Win32::Foundation::HGLOBAL;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    DVASPECT_CONTENT, FORMATETC, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::DataExchange::RegisterClipboardFormatW;
use windows::Win32::System::Ole::{CF_DIB, CF_HDROP, CF_UNICODETEXT, DROPEFFECT_COPY};
use windows::Win32::UI::Shell::{SHCreateDataObject, SHDoDragDrop};
use windows::core::w;

use super::clip;

/// What is dragged.
pub enum Payload {
    Text(String),
    Files(Vec<String>),
    /// A PNG; it is also offered as a file in [`temp_dir`] so Explorer,
    /// chat apps and browsers take it.
    Image {
        id: u64,
        png: Vec<u8>,
    },
}

/// Where dragged images are written. Emptied at start and before each drag:
/// a dragged image leaves the encrypted vault only for as long as needed.
pub fn temp_dir() -> PathBuf {
    std::env::temp_dir().join("Keywright").join("drag")
}

/// Removes images left by earlier drags.
pub fn clean_temp() {
    let _ = std::fs::remove_dir_all(temp_dir());
}

fn set(obj: &IDataObject, format: u32, bytes: &[u8]) -> bool {
    let Some(h) = clip::global(bytes) else {
        return false;
    };
    let fmt = FORMATETC {
        cfFormat: format as u16,
        ptd: std::ptr::null_mut(),
        dwAspect: DVASPECT_CONTENT.0,
        lindex: -1,
        tymed: TYMED_HGLOBAL.0 as u32,
    };
    let medium = STGMEDIUM {
        tymed: TYMED_HGLOBAL.0 as u32,
        u: STGMEDIUM_0 {
            hGlobal: HGLOBAL(h.0),
        },
        pUnkForRelease: std::mem::ManuallyDrop::new(None),
    };
    // SAFETY: valid FORMATETC/STGMEDIUM; with fRelease the object owns the
    // memory from here on.
    unsafe { obj.SetData(&fmt, &medium, true) }.is_ok()
}

/// Runs the drag until the mouse button is released. Returns true when an
/// app accepted the drop.
pub fn run(window: Option<isize>, payload: Payload) -> bool {
    // SAFETY: shell calls with valid arguments; the data object lives until
    // the drag ends.
    unsafe {
        let Ok(obj) = SHCreateDataObject::<Option<&IDataObject>, IDataObject>(None, None, None)
        else {
            return false;
        };
        match payload {
            Payload::Text(t) => {
                set(&obj, u32::from(CF_UNICODETEXT.0), &clip::utf16z(&t));
            }
            Payload::Files(f) => {
                set(&obj, u32::from(CF_HDROP.0), &clip::hdrop_bytes(&f));
            }
            Payload::Image { id, png } => {
                clean_temp();
                let dir = temp_dir();
                let path = dir.join(format!("keywright-{id}.png"));
                if std::fs::create_dir_all(&dir).is_ok() && std::fs::write(&path, &png).is_ok() {
                    set(
                        &obj,
                        u32::from(CF_HDROP.0),
                        &clip::hdrop_bytes(&[path.to_string_lossy().into_owned()]),
                    );
                }
                let png_format = RegisterClipboardFormatW(w!("PNG"));
                if png_format != 0 {
                    set(&obj, png_format, &png);
                }
                if let Some(dib) = clip::png_to_dib(&png) {
                    set(&obj, u32::from(CF_DIB.0), &dib);
                }
            }
        }
        let hwnd = window.map(|h| HWND(h as *mut _));
        SHDoDragDrop(hwnd, &obj, None, DROPEFFECT_COPY).is_ok_and(|e| e.0 != 0)
    }
}
