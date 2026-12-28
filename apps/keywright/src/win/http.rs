//! HTTPS GET through WinHTTP: the system's TLS, certificates and proxy
//! settings, no extra crates. Used only for requests the user asked for
//! (update check, public IP, connection test, watched pages; D-034, D-035,
//! D-038, D-048).

use keywright_core::net::{Fault, FetchError};
use keywright_core::tools;
use windows::Win32::Foundation::E_INVALIDARG;
use windows::Win32::Networking::WinHttp::{
    ERROR_WINHTTP_CANNOT_CONNECT, ERROR_WINHTTP_NAME_NOT_RESOLVED, ERROR_WINHTTP_SECURE_FAILURE,
    ERROR_WINHTTP_TIMEOUT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_ADDREQ_FLAG_ADD,
    WINHTTP_DISABLE_REDIRECTS, WINHTTP_FLAG_SECURE, WINHTTP_OPEN_REQUEST_FLAGS,
    WINHTTP_OPTION_DISABLE_FEATURE, WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE,
    WinHttpAddRequestHeaders, WinHttpCloseHandle, WinHttpConnect, WinHttpOpen, WinHttpOpenRequest,
    WinHttpQueryHeaders, WinHttpReadData, WinHttpReceiveResponse, WinHttpSendRequest,
    WinHttpSetOption, WinHttpSetTimeouts,
};
use windows::core::{Error, PCWSTR, w};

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
pub fn get(url: &str, accept: &str, max: usize) -> Result<Vec<u8>, FetchError> {
    if !url.starts_with("https://") {
        let e = Fault::Other("only https addresses are used".into());
        return Err(FetchError::Way(e));
    }
    match request(url, accept, max, true)? {
        (200, body) => Ok(body),
        (s, _) => Err(FetchError::Status(s)),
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
) -> Result<(u32, Vec<u8>), FetchError> {
    let r = Request::send(url, accept, redirects, [10_000, 10_000, 15_000, 30_000])
        .map_err(|e| FetchError::Way(fault(&e)))?;
    let status = r.status();
    Ok((status, r.body(max)?))
}

/// The status a page answers with, for the pages the user watches. The body
/// is not read.
pub fn status(url: &str) -> Result<u32, Fault> {
    Request::send(url, "*/*", true, [5_000, 5_000, 5_000, 10_000])
        .map(|r| r.status())
        .map_err(|e| fault(&e))
}

fn fault(e: &Error) -> Fault {
    match (e.code().0 as u32) & 0xFFFF {
        c if c == ERROR_WINHTTP_NAME_NOT_RESOLVED => Fault::NoName,
        c if c == ERROR_WINHTTP_TIMEOUT => Fault::TimedOut,
        c if c == ERROR_WINHTTP_CANNOT_CONNECT => Fault::Refused,
        c if c == ERROR_WINHTTP_SECURE_FAILURE => Fault::Certificate,
        // Windows has no words for most of WinHTTP's errors.
        c => Fault::Other(match e.message() {
            m if m.trim().is_empty() => format!("WinHTTP {c}"),
            m => m,
        }),
    }
}

/// An answered request. The handles close in the opposite order they were
/// opened: fields drop from the top down.
struct Request {
    request: H,
    _connection: H,
    _session: H,
}

impl Request {
    /// `limits`: milliseconds for the name, the connection, sending and
    /// receiving.
    fn send(url: &str, accept: &str, redirects: bool, limits: [i32; 4]) -> Result<Self, Error> {
        let to = tools::web(url).ok_or_else(|| Error::from(E_INVALIDARG))?;
        let (host, path) = (wide(&to.host), wide(&to.path));
        let open = |h: *mut core::ffi::c_void| {
            if h.is_null() {
                Err(Error::from_thread())
            } else {
                Ok(H(h))
            }
        };
        // SAFETY: handles are checked for null and closed by `H`; strings are
        // NUL-terminated and outlive the calls.
        unsafe {
            let session = open(WinHttpOpen(
                w!("Keywright"),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                PCWSTR::null(),
                PCWSTR::null(),
                0,
            ))?;
            let [name, connect, send, receive] = limits;
            let _ = WinHttpSetTimeouts(session.0, name, connect, send, receive);
            let connection = open(WinHttpConnect(session.0, PCWSTR(host.as_ptr()), to.port, 0))?;
            let request = open(WinHttpOpenRequest(
                connection.0,
                w!("GET"),
                PCWSTR(path.as_ptr()),
                PCWSTR::null(),
                PCWSTR::null(),
                std::ptr::null(),
                if to.secure {
                    WINHTTP_FLAG_SECURE
                } else {
                    WINHTTP_OPEN_REQUEST_FLAGS(0)
                },
            ))?;
            if !redirects {
                let _ = WinHttpSetOption(
                    Some(request.0),
                    WINHTTP_OPTION_DISABLE_FEATURE,
                    Some(&WINHTTP_DISABLE_REDIRECTS.to_ne_bytes()),
                );
            }
            let header: Vec<u16> = format!("Accept: {accept}").encode_utf16().collect();
            let _ = WinHttpAddRequestHeaders(request.0, &header, WINHTTP_ADDREQ_FLAG_ADD);
            WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
            WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;
            Ok(Request {
                request,
                _connection: connection,
                _session: session,
            })
        }
    }

    fn status(&self) -> u32 {
        let mut status = 0u32;
        let mut len = 4u32;
        // SAFETY: the number is written to `status`, whose size is passed.
        unsafe {
            let _ = WinHttpQueryHeaders(
                self.request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                PCWSTR::null(),
                Some((&raw mut status).cast()),
                &mut len,
                std::ptr::null_mut(),
            );
        }
        status
    }

    fn body(&self, max: usize) -> Result<Vec<u8>, FetchError> {
        let mut out = Vec::new();
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            let mut read = 0u32;
            // SAFETY: the buffer is ours and its size is passed.
            unsafe {
                WinHttpReadData(
                    self.request.0,
                    buf.as_mut_ptr().cast(),
                    buf.len() as u32,
                    &mut read,
                )
                .map_err(|e| FetchError::Way(fault(&e)))?;
            }
            if read == 0 {
                return Ok(out);
            }
            out.extend_from_slice(&buf[..read as usize]);
            if out.len() > max {
                return Err(FetchError::TooBig);
            }
        }
    }
}
