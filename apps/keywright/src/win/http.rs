//! HTTPS GET through WinHTTP: the system's TLS, certificates and proxy
//! settings, no extra crates. Used only for requests the user asked for
//! (update check, public IP, connection test; D-034, D-035, D-038).

use windows::Win32::Networking::WinHttp::{
    INTERNET_DEFAULT_HTTP_PORT, INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
    WINHTTP_ADDREQ_FLAG_ADD, WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE,
    WINHTTP_OPEN_REQUEST_FLAGS, WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_FLAG_NUMBER,
    WINHTTP_QUERY_STATUS_CODE, WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect,
    WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse,
    WinHttpSendRequest, WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::core::{PCWSTR, w};

use super::wide;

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
pub fn get(url: &str, accept: &str, max: usize) -> Result<Vec<u8>, String> {
    if !url.starts_with("https://") {
        return Err("only https addresses are used".into());
    }
    match request(url, accept, max, true)? {
        (200, body) => Ok(body),
        (404, _) => Err("not found (404)".into()),
        (s @ (403 | 429), _) => Err(format!("the server refused for now ({s}); try later")),
        (s, _) => Err(format!("HTTP {s}")),
    }
}

/// One GET over http or https: the status and at most `max` bytes. Plain
/// http is only for the sign-in page test, where being intercepted is the
/// thing to find out.
pub fn request(
    url: &str,
    accept: &str,
    max: usize,
    redirects: bool,
) -> Result<(u32, Vec<u8>), String> {
    let secure = url.starts_with("https://");
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or("not a web address")?;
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
            w!("Keywright"),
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
            if secure {
                INTERNET_DEFAULT_HTTPS_PORT
            } else {
                INTERNET_DEFAULT_HTTP_PORT
            },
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
            if secure {
                WINHTTP_FLAG_SECURE
            } else {
                WINHTTP_OPEN_REQUEST_FLAGS(0)
            },
        ));
        if request.0.is_null() {
            return Err(fail("preparing the request"));
        }
        if !redirects {
            let _ = WinHttpSetOption(
                Some(request.0),
                WINHTTP_OPTION_DISABLE_FEATURE,
                Some(&WINHTTP_DISABLE_REDIRECTS.to_ne_bytes()),
            );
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
        Ok((status, out))
    }
}
