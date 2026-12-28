//! Local API over a named pipe (D-011).
//!
//! * Name `\\.\pipe\keywright-<user SID>`; DACL grants access to that user
//!   only; remote clients are rejected.
//! * The server always keeps one listening instance alive, and the first is
//!   created with `FILE_FLAG_FIRST_PIPE_INSTANCE`, so another process cannot
//!   take over the name while Keywright runs.
//! * Clients connect at identification level, so the server cannot
//!   impersonate them.

use std::fs::File;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::windows::io::{FromRawHandle, OwnedHandle};
use std::process::ExitCode;
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender, bounded};
use keywright_core::ipc::{MAX_LINE, Request, Response, Status, code, method};
use serde_json::{Value, json};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_FILE_NOT_FOUND, ERROR_PIPE_BUSY, ERROR_PIPE_CONNECTED, GENERIC_READ,
    GENERIC_WRITE, HANDLE, HLOCAL, LocalFree,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER,
    TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_NONE,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
    WaitNamedPipeW,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{HSTRING, PWSTR};

/// One call from a client, with where to send the answer.
pub struct Call {
    pub request: Request,
    pub reply: Sender<Response>,
    /// Tells when the client has read the answer to `quit`, so that the
    /// process does not end with the answer still in the pipe.
    pub read: Receiver<()>,
}

/// String SID of the current user, e.g. `S-1-5-21-…`.
pub fn user_sid() -> Result<String, String> {
    // SAFETY: standard token query; buffers sized by the first call; the
    // string from ConvertSidToStringSidW is freed with LocalFree.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)
            .map_err(|e| e.to_string())?;
        let mut len = 0u32;
        let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
        let mut buf = vec![0u8; len as usize];
        let got = GetTokenInformation(
            token,
            TokenUser,
            Some(buf.as_mut_ptr().cast()),
            len,
            &mut len,
        );
        let _ = CloseHandle(token);
        got.map_err(|e| e.to_string())?;
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut s).map_err(|e| e.to_string())?;
        let out = s.to_string().map_err(|e| e.to_string());
        let _ = LocalFree(Some(HLOCAL(s.0.cast())));
        out
    }
}

pub fn pipe_name(sid: &str) -> String {
    format!(r"\\.\pipe\keywright-{sid}")
}

/// Starts the server thread. Calls arrive on `calls`.
pub fn serve(sid: &str, calls: Sender<Call>) -> Result<(), String> {
    let name = HSTRING::from(pipe_name(sid));
    let sddl = HSTRING::from(format!("D:P(A;;GA;;;{sid})"));
    let mut sd = PSECURITY_DESCRIPTOR::default();
    // SAFETY: valid SDDL string; the descriptor lives for the whole process.
    unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(&sddl, SDDL_REVISION_1, &mut sd, None)
            .map_err(|e| format!("pipe security: {e}"))?;
    }
    let sd_addr = sd.0 as usize;
    let first = create_instance(&name, sd_addr, true)
        .map_err(|e| format!("pipe already taken or not creatable: {e}"))?;
    // Raw handles are not Send; move the address and rebuild it.
    let first_addr = first.0 as usize;
    std::thread::Builder::new()
        .name("keywright-pipe".into())
        .spawn(move || {
            let mut next = HANDLE(first_addr as *mut _);
            loop {
                let current = next;
                // SAFETY: `current` is a valid pipe handle we own.
                let connected = unsafe { ConnectNamedPipe(current, None) };
                let ok = connected.is_ok()
                    || connected
                        .as_ref()
                        .is_err_and(|e| e.code() == ERROR_PIPE_CONNECTED.to_hresult());
                // Keep one instance listening before serving this client.
                next = loop {
                    match create_instance(&name, sd_addr, false) {
                        Ok(h) => break h,
                        Err(_) => std::thread::sleep(Duration::from_millis(500)),
                    }
                };
                // On a thread of its own: a script that connects and hangs
                // must not keep the next one waiting.
                let calls = calls.clone();
                let addr = current.0 as usize;
                let client = move || {
                    let current = HANDLE(addr as *mut _);
                    if ok {
                        serve_client(current, &calls);
                    }
                    // SAFETY: this closure owns the handle.
                    unsafe {
                        let _ = DisconnectNamedPipe(current);
                        let _ = CloseHandle(current);
                    }
                };
                let _ = std::thread::Builder::new()
                    .name("keywright-client".into())
                    .spawn(client);
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(())
}

fn create_instance(name: &HSTRING, sd_addr: usize, first: bool) -> windows::core::Result<HANDLE> {
    let sa = SECURITY_ATTRIBUTES {
        nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd_addr as *mut _,
        bInheritHandle: false.into(),
    };
    let mut open_mode = PIPE_ACCESS_DUPLEX;
    if first {
        open_mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    // SAFETY: name and attributes outlive the call.
    let h = unsafe {
        CreateNamedPipeW(
            name,
            open_mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            4096,
            4096,
            0,
            Some(&sa),
        )
    };
    if h.is_invalid() {
        Err(windows::core::Error::from_thread())
    } else {
        Ok(h)
    }
}

/// Reads newline-delimited requests until the client disconnects.
fn serve_client(h: HANDLE, calls: &Sender<Call>) {
    // Duplicate-free view of the handle as a File; ownership stays with the
    // caller, so the File is forgotten at the end instead of closing it.
    // SAFETY: `h` is valid for the duration of this function.
    let file = unsafe { File::from(OwnedHandle::from_raw_handle(h.0)) };
    let mut writer = &file;
    let mut reader = BufReader::new(&file);
    loop {
        let mut line = String::new();
        let mut last = None;
        match (&mut reader).take(MAX_LINE as u64 + 1).read_line(&mut line) {
            Ok(0) | Err(_) => break,
            Ok(_) => {}
        }
        let response = match Request::parse(&line) {
            Err(resp) => resp,
            Ok(request) => {
                let id = request.id.clone();
                let (tx, rx) = bounded(1);
                let (done, read) = bounded(1);
                last = (request.method == method::QUIT).then_some(done);
                let call = Call {
                    request,
                    reply: tx,
                    read,
                };
                if calls.send(call).is_err() {
                    break;
                }
                rx.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| {
                    Response::error(id, code::FAILED, "Keywright did not answer in time")
                })
            }
        };
        if writer.write_all(response.to_line().as_bytes()).is_err() {
            break;
        }
        if let Some(done) = last {
            // Returns once the client has read everything.
            let _ = file.sync_data();
            let _ = done.send(());
        }
    }
    std::mem::forget(file);
}

/// Client side: one request, one reply.
pub fn call(sid: &str, method: &str, params: Value) -> Result<Response, CallError> {
    let name = HSTRING::from(pipe_name(sid));
    let mut tries = 0;
    let handle = loop {
        // SAFETY: plain CreateFileW on a pipe name.
        let r = unsafe {
            CreateFileW(
                &name,
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(SECURITY_SQOS_PRESENT.0 | SECURITY_IDENTIFICATION.0),
                None,
            )
        };
        match r {
            Ok(h) => break h,
            Err(e) if e.code() == ERROR_FILE_NOT_FOUND.to_hresult() => {
                return Err(CallError::NotRunning);
            }
            Err(e) if e.code() == ERROR_PIPE_BUSY.to_hresult() && tries < 3 => {
                tries += 1;
                // SAFETY: waits on the pipe name only.
                let _ = unsafe { WaitNamedPipeW(&name, 2000) };
            }
            Err(e) => return Err(CallError::Io(e.to_string())),
        }
    };
    // SAFETY: we own the freshly opened handle.
    let mut file = unsafe { File::from(OwnedHandle::from_raw_handle(handle.0)) };
    let request = Request::new(1, method, params);
    file.write_all(request.to_line().as_bytes())
        .map_err(|e| CallError::Io(e.to_string()))?;
    let mut line = String::new();
    BufReader::new(&file)
        .take(MAX_LINE as u64 + 1)
        .read_line(&mut line)
        .map_err(|e| CallError::Io(e.to_string()))?;
    Response::parse(&line).map_err(CallError::Io)
}

#[derive(Debug)]
pub enum CallError {
    NotRunning,
    Io(String),
}

/// `keywright <verb>`: prints the answer for a person and sets the exit code
/// (0 ok, 1 error, 3 not running).
pub fn cli_call(method: &'static str, name: Option<String>) -> ExitCode {
    let sid = match user_sid() {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cannot identify the current user: {e}");
            return ExitCode::FAILURE;
        }
    };
    let params = name.map_or(Value::Null, |n| json!({ "name": n }));
    match call(&sid, method, params) {
        Err(CallError::NotRunning) => {
            eprintln!("Keywright is not running.");
            ExitCode::from(3)
        }
        Err(CallError::Io(e)) => {
            eprintln!("could not talk to Keywright: {e}");
            ExitCode::FAILURE
        }
        Ok(resp) => match (resp.result, resp.error) {
            (_, Some(err)) => {
                eprintln!("{}", err.message);
                ExitCode::FAILURE
            }
            (Some(result), None) => {
                print_result(method, &result);
                ExitCode::SUCCESS
            }
            (None, None) => ExitCode::SUCCESS,
        },
    }
}

fn print_result(m: &str, result: &Value) {
    if m == method::STATUS
        && let Ok(s) = serde_json::from_value::<Status>(result.clone())
    {
        println!(
            "Keywright {} — {}",
            s.version,
            if s.paused { "paused" } else { "running" }
        );
        println!("keys:     {}", s.keys);
        if s.portable {
            println!("mode:     portable");
        }
        if let Some(e) = s.config_error {
            println!("config error (previous config still active):\n  {e}");
        }
        return;
    }
    match result {
        Value::String(s) => println!("{s}"),
        Value::Null => {}
        other => println!("{other}"),
    }
}
