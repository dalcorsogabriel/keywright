//! Quick system actions: temp cleanup, Recycle Bin, Explorer, screen, lock.
//! Each one runs off the UI thread and reports with a toast.

use std::time::Duration;

use keywright_core::cleanup::{self, human_size};
use windows::Win32::Foundation::{CloseHandle, LPARAM, WPARAM};
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::Shell::{SHEmptyRecycleBinW, SHQUERYRBINFO, SHQueryRecycleBinW};
use windows::Win32::UI::WindowsAndMessaging::{
    GetShellWindow, GetWindowThreadProcessId, HWND_BROADCAST, PostMessageW, SC_MONITORPOWER,
    WM_SYSCOMMAND,
};
use windows::core::PCWSTR;

use super::shell::{self, toast};

/// Deletes items in %TEMP% older than a day, in the background.
pub fn clean_temp(pt: bool) {
    std::thread::spawn(move || {
        let dir = std::env::temp_dir();
        let c = cleanup::clean_old(&dir, Duration::from_secs(24 * 3600));
        let msg = match (pt, c.items) {
            (true, 0) => "Nada para limpar na pasta Temp".to_string(),
            (false, 0) => "Nothing to clean in the Temp folder".to_string(),
            (true, n) => format!(
                "Temp: {n} itens apagados, {} liberados",
                human_size(c.bytes)
            ),
            (false, n) => format!("Temp: {n} items deleted, {} freed", human_size(c.bytes)),
        };
        toast(msg);
    });
}

/// Empties the Recycle Bin; Windows shows its own confirmation.
pub fn empty_recycle_bin(pt: bool) {
    shell::run(move || {
        let mut info = SHQUERYRBINFO {
            cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: valid struct with its size set; null root = all drives.
        let known = unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.is_ok();
        if known && info.i64NumItems == 0 {
            toast(if pt {
                "A Lixeira já está vazia"
            } else {
                "The Recycle Bin is already empty"
            });
            return;
        }
        // SAFETY: no owner window, all drives, default flags (confirmation,
        // progress and sound on).
        if unsafe { SHEmptyRecycleBinW(None, PCWSTR::null(), 0) }.is_ok() {
            toast(if pt {
                format!(
                    "Lixeira esvaziada ({})",
                    human_size(info.i64Size.max(0) as u64)
                )
            } else {
                format!(
                    "Recycle Bin emptied ({})",
                    human_size(info.i64Size.max(0) as u64)
                )
            });
        }
    });
}

/// Ends the shell process and lets Windows start it again (starts it
/// ourselves if Windows does not within a few seconds).
pub fn restart_explorer(pt: bool) {
    std::thread::spawn(move || {
        // SAFETY: plain window queries; the process handle is closed below.
        let killed = unsafe {
            let shell_wnd = GetShellWindow();
            let mut pid = 0u32;
            if !shell_wnd.is_invalid() {
                GetWindowThreadProcessId(shell_wnd, Some(&mut pid));
            }
            match (pid != 0).then(|| OpenProcess(PROCESS_TERMINATE, false, pid)) {
                Some(Ok(h)) => {
                    let ok = TerminateProcess(h, 1).is_ok();
                    let _ = CloseHandle(h);
                    ok
                }
                _ => false,
            }
        };
        if !killed {
            toast(if pt {
                "Não foi possível reiniciar o Explorer"
            } else {
                "Could not restart Explorer"
            });
            return;
        }
        for _ in 0..30 {
            std::thread::sleep(Duration::from_millis(200));
            // SAFETY: no preconditions.
            if !unsafe { GetShellWindow() }.is_invalid() {
                return;
            }
        }
        shell::open_str("explorer.exe");
    });
}

/// Turns the displays off after the shortcut keys are released (otherwise
/// the key-up would wake them right away).
pub fn screen_off() {
    std::thread::spawn(|| {
        std::thread::sleep(Duration::from_millis(600));
        // SAFETY: posted, not sent, so a hung window cannot block us.
        unsafe {
            let _ = PostMessageW(
                Some(HWND_BROADCAST),
                WM_SYSCOMMAND,
                WPARAM(SC_MONITORPOWER as usize),
                LPARAM(2),
            );
        }
    });
}

pub fn lock() -> bool {
    // SAFETY: no preconditions.
    unsafe { LockWorkStation() }.is_ok()
}
