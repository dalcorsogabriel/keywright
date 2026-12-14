//! Checking for and installing a new version.
//!
//! Off unless the user turns it on or presses "Check now" (D-034). The only
//! request is a plain HTTPS GET of the public release list on GitHub, with a
//! generic User-Agent; nothing about the PC or its user is sent. Downloads go
//! through WinHTTP (the system's TLS and proxy settings, no extra crates) and
//! are checked against the release's SHA256SUMS.txt before they replace the
//! running exe.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use keywright_core::update::{self, Release};
use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_FLAG_SECURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetTimeouts,
};
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::core::{PCWSTR, w};

use super::wide;

/// Environment variable a freshly installed exe reads to wait for the old
/// process to quit before the single-instance check.
pub const WAIT_PID_VAR: &str = "KEYWRIGHT_WAIT_PID";

const MAX_LIST: usize = 4 << 20;
const MAX_EXE: usize = 200 << 20;

/// Closes a WinHTTP handle when dropped.
struct H(*mut core::ffi::c_void);

impl Drop for H {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: a handle we opened and own.
            unsafe {
                let _ = WinHttpCloseHandle(self.0);
            }
        }
    }
}

/// HTTPS GET; follows redirects (GitHub serves assets from another host).
fn get(url: &str, accept: &str, max: usize) -> Result<Vec<u8>, String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or("only https addresses are used")?;
    let (host, path) = match rest.find('/') {
        Some(i) => (&rest[..i], &rest[i..]),
        None => (rest, "/"),
    };
    let (host_w, path_w) = (wide(host), wide(path));
    let fail = |what: &str| format!("{what} failed ({})", std::io::Error::last_os_error());
    // SAFETY: handles are checked for null and closed by `H`; strings are
    // NUL-terminated and outlive the calls; the read buffer is ours.
    unsafe {
        let session = H(WinHttpOpen(
            w!("Keywright-Updater"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ));
        if session.0.is_null() {
            return Err(fail("opening a connection"));
        }
        let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000);
        let connect = H(WinHttpConnect(
            session.0,
            PCWSTR(host_w.as_ptr()),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        if connect.0.is_null() {
            return Err(fail(&format!("connecting to {host}")));
        }
        let request = H(WinHttpOpenRequest(
            connect.0,
            w!("GET"),
            PCWSTR(path_w.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err(fail("preparing the request"));
        }
        let header: Vec<u16> = format!("Accept: {accept}").encode_utf16().collect();
        let _ = WinHttpAddRequestHeaders(request.0, &header, WINHTTP_ADDREQ_FLAG_ADD);
        WinHttpSendRequest(request.0, None, None, 0, 0, 0).map_err(|e| e.message())?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut()).map_err(|e| e.message())?;
        let mut status = 0u32;
        let mut len = 4u32;
        let _ = WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some((&raw mut status).cast()),
            &mut len,
            std::ptr::null_mut(),
        );
        match status {
            200 => {}
            404 => return Err("not found (404)".into()),
            403 | 429 => return Err(format!("GitHub refused for now ({status}); try later")),
            s => return Err(format!("HTTP {s}")),
        }
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            WinHttpReadData(
                request.0,
                buf.as_mut_ptr().cast(),
                buf.len() as u32,
                &mut read,
            )
            .map_err(|e| e.message())?;
            if read == 0 {
                break;
            }
            out.extend_from_slice(&buf[..read as usize]);
            if out.len() > max {
                return Err("the download is larger than expected".into());
            }
        }
        Ok(out)
    }
}

fn sha256_hex(data: &[u8]) -> Result<String, String> {
    let mut out = [0u8; 32];
    // SAFETY: the pseudo-handle needs no opening; buffers are sized.
    let st = unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) };
    if st.is_err() {
        return Err(format!("hashing failed ({:#x})", st.0));
    }
    Ok(out.iter().map(|b| format!("{b:02x}")).collect())
}

/// Asks GitHub for a newer release. Blocking: call from a thread.
pub fn check() -> Result<Option<Release>, String> {
    let body = get(
        update::RELEASES_API,
        "application/vnd.github+json",
        MAX_LIST,
    )?;
    let text = String::from_utf8_lossy(&body);
    // Keywright is a preview: pre-releases are offered too.
    update::newest(&text, keywright_core::VERSION, true)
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
pub fn install(r: &Release) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    if let Some(cmd) = managed_by(&exe) {
        return Err(format!(
            "this copy is managed by a package manager: run `{cmd}`"
        ));
    }
    let sums = get(&r.sums_url, "application/octet-stream", 1 << 20)?;
    let want = update::sum_for(&String::from_utf8_lossy(&sums), &r.exe_name)
        .ok_or("the release does not list a checksum for the exe")?;
    let data = get(&r.exe_url, "application/octet-stream", MAX_EXE)?;
    if !data.starts_with(b"MZ") {
        return Err("the download is not a Windows program".into());
    }
    let got = sha256_hex(&data)?;
    if got != want {
        return Err("the download does not match its checksum; nothing was changed".into());
    }
    let new = sibling(&exe, "new");
    let old = sibling(&exe, "old");
    std::fs::write(&new, &data).map_err(|e| format!("cannot write next to the exe: {e}"))?;
    let _ = std::fs::remove_file(&old);
    // A running exe can be renamed, not overwritten.
    if let Err(e) = std::fs::rename(&exe, &old) {
        let _ = std::fs::remove_file(&new);
        return Err(format!("cannot replace the exe: {e}"));
    }
    if let Err(e) = std::fs::rename(&new, &exe) {
        let _ = std::fs::rename(&old, &exe);
        return Err(format!("cannot replace the exe: {e}"));
    }
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    std::process::Command::new(&exe)
        .env(WAIT_PID_VAR, std::process::id().to_string())
        .creation_flags(DETACHED_PROCESS)
        .spawn()
        .map_err(|e| format!("installed, but could not start it: {e}"))?;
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
