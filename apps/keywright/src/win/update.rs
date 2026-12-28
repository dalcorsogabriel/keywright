//! Checking for and installing a new version.
//!
//! Once a day unless turned off, or with "Check now" (D-034, D-036). The
//! requests are plain HTTPS GETs of public files on GitHub, with a generic
//! User-Agent; nothing about the PC or its user is sent. Downloads go
//! through WinHTTP (the system's TLS and proxy settings, no extra crates) and
//! are checked against the release's SHA256SUMS.txt before they replace the
//! running exe.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use keywright_core::files;
use keywright_core::update::{self, Release, UpdateError};
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

use super::http::get;

/// Environment variable a freshly installed exe reads to wait for the old
/// process to quit before the single-instance check.
pub const WAIT_PID_VAR: &str = "KEYWRIGHT_WAIT_PID";

const MAX_FILE: usize = 64 << 10;
const MAX_LIST: usize = 4 << 20;
const MAX_EXE: usize = 200 << 20;

fn sha256_hex(data: &[u8]) -> Result<String, UpdateError> {
    let mut out = [0u8; 32];
    // SAFETY: the pseudo-handle needs no opening; buffers are sized.
    let st = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) };
    if st.is_err() {
        return Err(UpdateError::Replace(format!("BCryptHash {:#x}", st.0)));
    }
    Ok(out.iter().map(|b| format!("{b:02x}")).collect())
}

/// The version to compare with. CI sets the variable to have something to
/// update to; all it can do is offer the latest release again.
fn current() -> String {
    std::env::var("KEYWRIGHT_TEST_VERSION").unwrap_or_else(|_| keywright_core::VERSION.into())
}

/// Asks GitHub for a newer release. Blocking: call from a thread.
pub fn check() -> Result<Option<Release>, UpdateError> {
    let current = current();
    let list = || {
        let body = get(
            update::RELEASES_API,
            "application/vnd.github+json",
            MAX_LIST,
        )?;
        // Keywright is a preview: pre-releases are offered too.
        update::newest(&String::from_utf8_lossy(&body), &current, true)
    };
    let named = get(update::VERSION_FILE, "application/json", MAX_FILE)
        .map_err(UpdateError::from)
        .and_then(|b| update::published(&String::from_utf8_lossy(&b), &current));
    match named {
        Ok(None) => Ok(None),
        // The list only adds the notes: without it the update works too.
        Ok(Some(new)) => Ok(list()
            .ok()
            .flatten()
            .filter(|r| r.version >= new.version)
            .or(Some(new))),
        Err(_) => list(),
    }
}

/// Who else manages this copy, if anyone (then it updates through them).
pub fn managed_by(exe: &Path) -> Option<&'static str> {
    let p = exe.to_string_lossy().to_ascii_lowercase();
    if p.contains("\\scoop\\apps\\") {
        Some("scoop update keywright")
    } else if p.contains("\\microsoft\\winget\\packages\\") {
        Some("winget upgrade keywright")
    } else {
        None
    }
}

/// Downloads, checks and puts the new exe in place of the running one, then
/// starts it. The caller quits right after. Blocking: call from a thread.
pub fn install(r: &Release) -> Result<(), UpdateError> {
    let replace = |e: std::io::Error| UpdateError::Replace(e.to_string());
    let exe = std::env::current_exe().map_err(replace)?;
    if let Some(cmd) = managed_by(&exe) {
        return Err(UpdateError::Managed(cmd));
    }
    let sums = get(&r.sums_url, "application/octet-stream", 1 << 20)?;
    let want = update::sum_for(&String::from_utf8_lossy(&sums), &r.exe_name)
        .ok_or(UpdateError::NoChecksum)?;
    let data = get(&r.exe_url, "application/octet-stream", MAX_EXE)?;
    if !data.starts_with(b"MZ") {
        return Err(UpdateError::NotAProgram);
    }
    let got = sha256_hex(&data)?;
    if got != want {
        return Err(UpdateError::WrongChecksum);
    }
    let new = sibling(&exe, "new");
    let old = sibling(&exe, "old");
    files::write(&new, &data).map_err(replace)?;
    let _ = std::fs::remove_file(&old);
    // A running exe can be renamed, not overwritten.
    if let Err(e) = std::fs::rename(&exe, &old) {
        let _ = std::fs::remove_file(&new);
        return Err(replace(e));
    }
    if let Err(e) = std::fs::rename(&new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(replace(e));
    }
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    std::process::Command::new(&exe)
        // The user is in the middle of something: come back in the tray.
        .arg("--background")
        .env(WAIT_PID_VAR, std::process::id().to_string())
        .creation_flags(DETACHED_PROCESS)
        .spawn()
        .map_err(|e| UpdateError::Start(e.to_string()))?;
    Ok(())
}

fn sibling(exe: &Path, ext: &str) -> PathBuf {
    let mut p = exe.as_os_str().to_owned();
    p.push(".");
    p.push(ext);
    PathBuf::from(p)
}

/// At start: waits for the process being replaced, and removes the copy it
/// left behind.
pub fn after_restart() {
    if let Some(pid) = std::env::var(WAIT_PID_VAR)
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
    {
        // SAFETY: the variable is ours; removing it keeps it out of
        // programs this process starts.
        unsafe { std::env::remove_var(WAIT_PID_VAR) };
        wait_for(pid, Duration::from_secs(15));
    }
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::fs::remove_file(sibling(&exe, "old"));
        let _ = std::fs::remove_file(sibling(&exe, "new"));
    }
}

fn wait_for(pid: u32, max: Duration) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: handle closed below.
    unsafe {
        if let Ok(h) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            let _ = WaitForSingleObject(h, max.as_millis() as u32);
            let _ = CloseHandle(h);
        }
    }
}
