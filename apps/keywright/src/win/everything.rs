//! Module 8: file search through a running Everything (voidtools) over its
//! documented IPC (WM_COPYDATA, QUERY2). Keywright never ships Everything or
//! es.exe (D-016); when Everything is not running the UI says so.

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_COPYDATA,
};
use windows::core::w;

/// `dwData` of the reply Everything sends back to our window.
pub const REPLY_ID: usize = 0x4B57_0002;
const COPYDATA_QUERY2W: usize = 18;
const REQUEST_FULL_PATH: u32 = 0x0000_0004;
const SORT_NAME_ASCENDING: u32 = 1;
const ITEM_FOLDER: u32 = 0x1;

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub path: String,
    pub folder: bool,
}

/// True when Everything's IPC window exists.
pub fn available() -> bool {
    // SAFETY: plain lookup.
    unsafe { FindWindowW(w!("EVERYTHING_TASKBAR_NOTIFICATION"), None) }.is_ok()
}

/// Sends a query; the answer arrives later as WM_COPYDATA to `reply_to`.
pub fn query(reply_to: HWND, text: &str, max: u32) -> bool {
    // SAFETY: plain lookup.
    let Ok(target) = (unsafe { FindWindowW(w!("EVERYTHING_TASKBAR_NOTIFICATION"), None) }) else {
        return false;
    };
    let mut buf: Vec<u8> = Vec::new();
    for v in [
        reply_to.0 as usize as u32,
        REPLY_ID as u32,
        0, // search flags: case-insensitive, not regex
        0, // offset
        max,
        REQUEST_FULL_PATH,
        SORT_NAME_ASCENDING,
    ] {
        buf.extend_from_slice(&v.to_le_bytes());
    }
    for u in text.encode_utf16().chain(std::iter::once(0)) {
        buf.extend_from_slice(&u.to_le_bytes());
    }
    let cds = COPYDATASTRUCT {
        dwData: COPYDATA_QUERY2W,
        cbData: buf.len() as u32,
        lpData: buf.as_mut_ptr().cast(),
    };
    let mut result = 0usize;
    // SAFETY: `cds` and `buf` outlive the synchronous call.
    unsafe {
        SendMessageTimeoutW(
            target,
            WM_COPYDATA,
            WPARAM(reply_to.0 as usize),
            LPARAM(&cds as *const _ as isize),
            SMTO_ABORTIFHUNG,
            500,
            Some(&mut result),
        )
        .0 != 0
            && result != 0
    }
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    b.get(at..at + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// Parses an EVERYTHING_IPC_LIST2 reply.
pub fn parse(b: &[u8]) -> Vec<Hit> {
    let Some(num) = u32_at(b, 4) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for i in 0..num as usize {
        let base = 20 + i * 8;
        let (Some(flags), Some(off)) = (u32_at(b, base), u32_at(b, base + 4)) else {
            break;
        };
        let off = off as usize;
        let Some(len) = u32_at(b, off) else { continue };
        let start = off + 4;
        let end = start + len as usize * 2;
        let Some(raw) = b.get(start..end) else {
            continue;
        };
        let units: Vec<u16> = raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        out.push(Hit {
            path: String::from_utf16_lossy(&units),
            folder: flags & ITEM_FOLDER != 0,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_a_list2_reply() {
        let path: Vec<u16> = "C:\\a.txt".encode_utf16().collect();
        let mut b = Vec::new();
        for v in [1u32, 1, 0, REQUEST_FULL_PATH, 1] {
            b.extend_from_slice(&v.to_le_bytes());
        }
        b.extend_from_slice(&0u32.to_le_bytes()); // flags
        b.extend_from_slice(&28u32.to_le_bytes()); // data offset
        b.extend_from_slice(&(path.len() as u32).to_le_bytes());
        for u in path {
            b.extend_from_slice(&u.to_le_bytes());
        }
        b.extend_from_slice(&[0, 0]);
        assert_eq!(
            parse(&b),
            vec![Hit {
                path: "C:\\a.txt".into(),
                folder: false
            }]
        );
    }
}
