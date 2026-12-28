//! The vault key, wrapped with DPAPI for the current Windows user
//! (CryptProtectData): copying the files to another account or machine does
//! not reveal the history or macros.

use std::path::Path;

use keywright_core::files;
use windows::Win32::Foundation::{HLOCAL, LocalFree};
use windows::Win32::Security::Cryptography::{
    CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData,
};

fn protect(data: &[u8], encrypt: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr() as *mut u8,
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: input points to `data` for the call; output freed with LocalFree.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &input,
                None,
                None,
                None,
                None,
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok.is_err() || out.pbData.is_null() {
            return None;
        }
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        let _ = LocalFree(Some(HLOCAL(out.pbData as *mut _)));
        Some(v)
    }
}

/// Loads the key from `path`, creating it the first time.
pub fn load_or_create(path: &Path) -> Result<[u8; 32], String> {
    // Only a missing file asks for a new key: one that cannot be read just
    // now would lock everything written with it.
    let there = files::read(path).map_err(|e| format!("the vault key could not be read: {e}"))?;
    if let Some(wrapped) = there {
        let raw = protect(&wrapped, false)
            .ok_or("the vault key could not be unwrapped (another user or machine?)")?;
        return raw
            .try_into()
            .map_err(|_| "the vault key is damaged".to_string());
    }
    let key = keywright_core::vault::random_key().map_err(|e| e.to_string())?;
    let wrapped = protect(&key, true).ok_or("DPAPI is not available")?;
    files::write(path, &wrapped).map_err(|e| e.to_string())?;
    Ok(key)
}
