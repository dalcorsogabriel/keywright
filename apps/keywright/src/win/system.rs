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

/// A snapshot of this PC for the System page. Reads the registry and a few
/// kernel counters; no WMI, so it takes a few milliseconds.
pub fn info() -> keywright_core::sys::SysInfo {
    use keywright_core::sys::{Disk, SysInfo, windows_name};
    use windows::Win32::Storage::FileSystem::{
        GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives,
    };
    use windows::Win32::System::SystemInformation::{
        GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX,
    };

    const CURRENT: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    const CPU: &str = r"HARDWARE\DESCRIPTION\System\CentralProcessor\0";
    // DRIVE_REMOVABLE and DRIVE_FIXED; network, CD and RAM drives are left
    // out because asking them can stall.
    const LOCAL: [u32; 2] = [2, 3];

    let build: u32 = reg_string(CURRENT, "CurrentBuild")
        .trim()
        .parse()
        .unwrap_or(0);
    let windows = windows_name(
        &reg_string(CURRENT, "ProductName"),
        &reg_string(CURRENT, "DisplayVersion"),
        build,
    );

    let mut mem = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    // SAFETY: struct with its length set.
    let _ = unsafe { GlobalMemoryStatusEx(&mut mem) };

    let mut disks = Vec::new();
    // SAFETY: plain query.
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = format!("{}:", (b'A' + i as u8) as char);
        let root: Vec<u16> = format!("{letter}\\").encode_utf16().chain([0]).collect();
        // SAFETY: NUL-terminated root path.
        let kind = unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) };
        if !LOCAL.contains(&kind) {
            continue;
        }
        let (mut free, mut total) = (0u64, 0u64);
        // SAFETY: NUL-terminated path and valid out pointers.
        let ok = unsafe {
            GetDiskFreeSpaceExW(
                PCWSTR(root.as_ptr()),
                Some(&mut free),
                Some(&mut total),
                None,
            )
        }
        .is_ok();
        if ok && total > 0 {
            disks.push(Disk {
                letter,
                free,
                total,
            });
        }
    }

    SysInfo {
        computer: std::env::var("COMPUTERNAME").unwrap_or_default(),
        user: std::env::var("USERNAME").unwrap_or_default(),
        windows,
        cpu: reg_string(CPU, "ProcessorNameString").trim().to_string(),
        cores: std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1),
        // SAFETY: plain query.
        uptime_secs: unsafe { GetTickCount64() } / 1000,
        ram_total: mem.ullTotalPhys,
        ram_free: mem.ullAvailPhys,
        disks,
    }
}

/// The accent colour chosen in Windows, as 0xRRGGBB.
pub fn accent_colour() -> Option<u32> {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let mut abgr = 0u32;
    let mut size = 4u32;
    // SAFETY: constant names; the buffer is the four bytes announced.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::w!("Software\\Microsoft\\Windows\\DWM"),
            windows::core::w!("AccentColor"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut abgr).cast()),
            Some(&mut size),
        )
    };
    let [_, b, g, r8] = abgr.to_be_bytes();
    r.is_ok().then(|| u32::from_be_bytes([0, r8, g, b]))
}

/// A REG_SZ value under HKEY_LOCAL_MACHINE, or "" when missing.
fn reg_string(key: &str, value: &str) -> String {
    use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let key: Vec<u16> = key.encode_utf16().chain([0]).collect();
    let value: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let mut buf = [0u16; 256];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: NUL-terminated names; buffer and its byte size match.
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if r.is_err() {
        return String::new();
    }
    let n = (size as usize / 2).min(buf.len());
    String::from_utf16_lossy(&buf[..n])
        .trim_end_matches('\0')
        .to_string()
}

/// Gives memory that was freed but kept for later back to Windows. The other
/// programs can use it, and nothing in use is moved out to the disk.
pub fn give_back_memory() {
    use windows::Win32::System::Memory::{HeapOptimizeResources, HeapSetInformation};
    // HEAP_OPTIMIZE_RESOURCES_INFORMATION: version 1, no flags.
    let info = [1u32, 0];
    // SAFETY: the information is the eight bytes announced; without a heap
    // it applies to all of this process.
    let r = unsafe {
        HeapSetInformation(
            None,
            HeapOptimizeResources,
            Some(info.as_ptr().cast()),
            size_of_val(&info),
        )
    };
    debug_assert!(r.is_ok());
}

/// "Transparency effects" is on in Windows' own settings.
pub fn transparency() -> bool {
    use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    let mut on = 1u32;
    let mut size = 4u32;
    // SAFETY: constant names; the buffer is the four bytes announced.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            windows::core::w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            windows::core::w!("EnableTransparency"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut on).cast()),
            Some(&mut size),
        )
    };
    r.is_err() || on != 0
}

/// "Animation effects" is on in Windows' own settings.
pub fn animations() -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut on = windows::core::BOOL(1);
    // SAFETY: the parameter is the BOOL this query fills.
    let r = unsafe {
        SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some((&raw mut on).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    r.is_err() || on.as_bool()
}

/// A contrast theme is on (Windows' accessibility settings).
pub fn contrast_theme() -> bool {
    use windows::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
    use windows::Win32::UI::WindowsAndMessaging::{
        SPI_GETHIGHCONTRAST, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, SystemParametersInfoW,
    };
    let mut hc = HIGHCONTRASTW {
        cbSize: std::mem::size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    // SAFETY: the structure this query fills, with its size set.
    let r = unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some((&raw mut hc).cast()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
    };
    r.is_ok() && hc.dwFlags.contains(HCF_HIGHCONTRASTON)
}
