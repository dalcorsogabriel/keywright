//! "Start with Windows": a value under HKCU\...\Run, the per-user, no-admin
//! way (validated in spike S2).

use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows::core::{HSTRING, PCWSTR, w};

const KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const VALUE: PCWSTR = w!("Keywright");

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
            let data = HSTRING::from(format!("\"{}\"", exe.display()));
            let bytes = ((data.len() + 1) * 2) as u32;
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                KEY,
                VALUE,
                REG_SZ.0,
                Some(data.as_ptr().cast()),
                bytes,
            )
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
