//! "Start with Windows": a value under HKCU\...\Run, the per-user, no-admin
//! way (validated in spike S2).
//!
//! The value holds the exe's full path, so it breaks when the exe is moved,
//! renamed (release files carry the version) or deleted. [`repair`] runs at
//! every start and points it at the running exe; [`problem`] explains to
//! the settings page why Windows would not start Keywright.

use std::path::PathBuf;

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE: PCWSTR = w!("Keywright");
const BACKGROUND: &str = "--background";
/// Where Task Manager's "Startup apps" keeps its enabled/disabled flag.
const APPROVED: PCWSTR =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");

pub fn is_on() -> bool {
    // SAFETY: size-only query, no output buffer.
    unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            KEY,
            VALUE,
            RRF_RT_REG_SZ,
            None,
            None,
            None,
        ) == ERROR_SUCCESS
    }
}

pub fn set(on: bool) -> Result<(), String> {
    // SAFETY: pointers to live, NUL-terminated wide strings we own.
    let err = unsafe {
        if on {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            // --background: start in the tray, never open a window.
            let data = HSTRING::from(format!("\"{}\" {BACKGROUND}", exe.display()));
            let bytes = ((data.len() + 1) * 2) as u32;
            let r = RegSetKeyValueW(
                HKEY_CURRENT_USER,
                KEY,
                VALUE,
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                bytes,
            );
            // Turning it on here also clears a "Disabled" set earlier in
            // Task Manager: the user just asked for it to start.
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, VALUE);
            r
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, VALUE)
        }
    };
    if err == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("registry error {}", err.0))
    }
}

/// The command stored in the Run value.
fn command() -> Option<String> {
    let mut buf = [0u16; 1024];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: buffer and its byte size match.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            KEY,
            VALUE,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if r != ERROR_SUCCESS {
        return None;
    }
    let n = (size as usize / 2).min(buf.len());
    Some(
        String::from_utf16_lossy(&buf[..n])
            .trim_end_matches('\0')
            .to_string(),
    )
}

/// The exe path inside the stored command (quoted or not).
fn registered_exe() -> Option<PathBuf> {
    let c = command()?;
    let c = c.trim();
    let path = match c.strip_prefix('"') {
        Some(rest) => rest.split('"').next().unwrap_or_default(),
        None => c,
    };
    Some(PathBuf::from(path))
}

/// True when Task Manager → Startup apps has Keywright set to Disabled.
fn disabled_in_task_manager() -> bool {
    let mut buf = [0u8; 16];
    let mut size = buf.len() as u32;
    // SAFETY: buffer and its byte size match.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            APPROVED,
            VALUE,
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    // First byte: 2 or 6 = enabled, 3 or 7 = disabled (odd = disabled).
    r == ERROR_SUCCESS && size > 0 && buf[0] & 1 == 1
}

fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

/// At start: if "Start with Windows" is on but points to another exe (an
/// older version, a copy in Downloads that was moved), point it here.
/// Returns what was done, for the log.
pub fn repair() -> Option<String> {
    let old = registered_exe()?;
    let exe = std::env::current_exe().ok()?;
    if same_file(&old, &exe) {
        // Entries written before 0.3 lack --background and opened a window.
        if command().is_some_and(|c| !c.contains(BACKGROUND)) {
            return Some(match set(true) {
                Ok(()) => "autostart now starts in the tray only".into(),
                Err(e) => format!("autostart update failed: {e}"),
            });
        }
        return None;
    }
    // A copy that still exists elsewhere may be the one the user wants
    // (portable on a USB stick): only take over when that file is gone or
    // is an older download with the same name pattern.
    let old_name = old
        .file_name()
        .map(|n| n.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if old.exists() && !old_name.starts_with("keywright") {
        return None;
    }
    // The installed program is the one to start, whatever copy runs now.
    if super::setup::installed_exe().is_some_and(|i| same_file(&i, &old)) {
        return None;
    }
    match set(true) {
        Ok(()) => Some(format!(
            "autostart pointed to {}, now {}",
            old.display(),
            exe.display()
        )),
        Err(e) => Some(format!("autostart repair failed: {e}")),
    }
}

/// Uninstalling: removes the entry if it starts this exe.
pub fn forget(exe: &std::path::Path) {
    if registered_exe().is_some_and(|r| same_file(&r, exe)) {
        let _ = set(false);
        // SAFETY: constant strings.
        unsafe {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, VALUE);
        }
    }
}

/// Why Windows would not start Keywright although the switch is on.
pub fn problem(pt: bool) -> Option<String> {
    let exe = registered_exe()?;
    if disabled_in_task_manager() {
        return Some(
            if pt {
                "Desativado no Gerenciador de Tarefas (Aplicativos de inicialização). Desligue e ligue esta opção para reativar."
            } else {
                "Disabled in Task Manager (Startup apps). Turn this off and on again to re-enable it."
            }
            .into(),
        );
    }
    if !exe.exists() {
        return Some(if pt {
            format!(
                "O arquivo registrado não existe mais: {}. Desligue e ligue esta opção.",
                exe.display()
            )
        } else {
            format!(
                "The registered file no longer exists: {}. Turn this off and on again.",
                exe.display()
            )
        });
    }
    let here = std::env::current_exe().ok()?;
    if !same_file(&exe, &here) {
        return Some(if pt {
            format!(
                "Vai abrir outra cópia: {}. Desligue e ligue esta opção para usar esta.",
                exe.display()
            )
        } else {
            format!(
                "Windows will start another copy: {}. Turn this off and on again to use this one.",
                exe.display()
            )
        });
    }
    None
}
