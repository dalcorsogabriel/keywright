//! Opening files, folders, links and programs, on a worker thread.
//!
//! ShellExecute can show dialogs ("How do you want to open this file?") and
//! run nested message loops. On the UI thread that re-entered GPUI while it
//! was busy and crashed the app (and, with the input hooks still installed
//! while Windows wrote the crash report, froze the keyboard and mouse). So
//! every shell call runs here, on its own COM apartment, and never on the UI
//! thread. The same worker runs other calls that may wait on other apps
//! (bringing a window forward, pasting).

use std::path::Path;
use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};

use futures::channel::mpsc::UnboundedSender;
use windows::Win32::Foundation::{ERROR_NO_ASSOCIATION, GetLastError};
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx,
};
use windows::Win32::UI::Shell::{
    ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_EXECUTABLE, AssocQueryStringW, SEE_MASK_FLAG_NO_UI,
    SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{SW_SHOWMINNOACTIVE, SW_SHOWNORMAL};
use windows::core::{PCWSTR, PWSTR, w};

use super::app::Event;
use super::wide;

type Job = Box<dyn FnOnce() + Send>;

static JOBS: OnceLock<std::sync::Mutex<Sender<Job>>> = OnceLock::new();
static EVENTS: OnceLock<UnboundedSender<Event>> = OnceLock::new();

/// Starts the worker. `events` receives failures to report to the user.
pub fn init(events: UnboundedSender<Event>) {
    let _ = EVENTS.set(events);
    let (tx, rx) = channel::<Job>();
    let started = std::thread::Builder::new()
        .name("keywright-shell".into())
        .spawn(move || {
            // SAFETY: COM for this thread only; never uninitialized (the
            // thread lives as long as the process).
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
            }
            for job in rx {
                // A failing job must not take the worker down with it.
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(job));
            }
        });
    if started.is_ok() {
        let _ = JOBS.set(std::sync::Mutex::new(tx));
    }
}

/// Runs `f` on the worker thread.
pub fn run(f: impl FnOnce() + Send + 'static) {
    let mut job: Job = Box::new(f);
    if let Some(tx) = JOBS.get()
        && let Ok(tx) = tx.lock()
    {
        match tx.send(job) {
            Ok(()) => return,
            Err(e) => job = e.0,
        }
    }
    // No worker (should not happen): a throwaway thread is still safer than
    // the UI thread.
    let _ = std::thread::Builder::new()
        .name("keywright-shell-once".into())
        .spawn(job);
}

/// Shows a short message on screen from any thread.
pub fn toast(msg: impl Into<String>) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.unbounded_send(Event::Toast(msg.into()));
    }
}

fn report(msg: String) {
    if let Some(tx) = EVENTS.get() {
        let _ = tx.unbounded_send(Event::ShellFailed(msg));
    }
}

/// ShellExecuteEx without any UI of its own. Err carries the Win32 error.
fn exec(
    verb: &str,
    file: &str,
    params: Option<&str>,
    dir: Option<&str>,
    show: i32,
) -> Result<(), u32> {
    let verb_w = wide(verb);
    let file_w = wide(file);
    let params_w = params.filter(|p| !p.is_empty()).map(wide);
    let dir_w = dir.filter(|d| !d.is_empty()).map(wide);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpVerb: PCWSTR(verb_w.as_ptr()),
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: params_w
            .as_ref()
            .map_or(PCWSTR::null(), |p| PCWSTR(p.as_ptr())),
        lpDirectory: dir_w
            .as_ref()
            .map_or(PCWSTR::null(), |d| PCWSTR(d.as_ptr())),
        nShow: show,
        ..Default::default()
    };
    // SAFETY: every string outlives the call; the struct is sized.
    unsafe {
        if ShellExecuteExW(&mut info).is_ok() {
            Ok(())
        } else {
            Err(GetLastError().0)
        }
    }
}

/// Runs a program as administrator, hidden, and waits for it. Windows asks
/// the user first; `Ok(None)` means they said no. Blocking: call it from a
/// thread of its own.
pub fn run_as_admin(file: &str, params: &str) -> Result<Option<u32>, String> {
    use windows::Win32::Foundation::{CloseHandle, ERROR_CANCELLED, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{GetExitCodeProcess, WaitForSingleObject};
    use windows::Win32::UI::Shell::SEE_MASK_NOCLOSEPROCESS;
    use windows::Win32::UI::WindowsAndMessaging::SW_HIDE;
    let (file_w, params_w) = (wide(file), wide(params));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC | SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: PCWSTR(file_w.as_ptr()),
        lpParameters: PCWSTR(params_w.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    // SAFETY: COM for this thread; every string outlives the call; the
    // process handle is ours to close.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
        if ShellExecuteExW(&mut info).is_err() {
            let e = GetLastError();
            return if e == ERROR_CANCELLED {
                Ok(None)
            } else {
                Err(format!("Windows error {}", e.0))
            };
        }
        if info.hProcess.is_invalid() {
            return Err("the command did not start".into());
        }
        let done = WaitForSingleObject(info.hProcess, 60_000) == WAIT_OBJECT_0;
        let mut code = 0u32;
        let read = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
        if !done {
            return Err("the command took too long".into());
        }
        read.map_err(|e| e.message())?;
        Ok(Some(code))
    }
}

/// Whether files with this path's extension have a program to open them.
/// Windows 11 shows its "Select an app" dialog instead of failing when they
/// don't, so this has to be asked first.
fn has_handler(path: &str) -> bool {
    let Some(dot) = path.rfind('.') else {
        return false;
    };
    let ext = wide(&path[dot..]);
    let mut buf = [0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: the extension is NUL-terminated and the buffer size is passed.
    let ok = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_IGNOREUNKNOWN,
            ASSOCSTR_EXECUTABLE,
            PCWSTR(ext.as_ptr()),
            w!("open"),
            Some(PWSTR(buf.as_mut_ptr())),
            &mut len,
        )
    }
    .is_ok();
    let exe = String::from_utf16_lossy(&buf[..(len as usize).saturating_sub(1).min(buf.len())])
        .to_lowercase();
    ok && !exe.is_empty() && !exe.ends_with("openwith.exe")
}

/// Windows' own programs by their full path: a file with the same name next
/// to a downloaded exe must not run in their place.
fn system(name: &str) -> String {
    format!("{}\\{name}", super::net::system_dir())
}

pub fn explorer() -> String {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    format!("{root}\\explorer.exe")
}

fn is_text(path: &str) -> bool {
    let p = path.to_lowercase();
    [
        ".toml", ".txt", ".log", ".yml", ".yaml", ".json", ".md", ".ini", ".csv",
    ]
    .iter()
    .any(|e| p.ends_with(e))
}

/// Opens a file or folder with its default program. Text files without an
/// associated program open in Notepad instead of the "Open with" dialog.
pub fn open(path: &Path) {
    open_str(&path.display().to_string());
}

pub fn open_str(target: &str) {
    let target = target.to_string();
    run(move || {
        if is_text(&target) && !has_handler(&target) {
            let quoted = format!("\"{target}\"");
            if exec(
                "open",
                &system("notepad.exe"),
                Some(&quoted),
                None,
                SW_SHOWNORMAL.0,
            )
            .is_err()
            {
                report(format!("could not open {target}"));
            }
            return;
        }
        match exec("open", &target, None, None, SW_SHOWNORMAL.0) {
            Ok(()) => {}
            Err(e) if e == ERROR_NO_ASSOCIATION.0 && is_text(&target) => {
                let quoted = format!("\"{target}\"");
                if exec(
                    "open",
                    &system("notepad.exe"),
                    Some(&quoted),
                    None,
                    SW_SHOWNORMAL.0,
                )
                .is_err()
                {
                    report(format!("could not open {target}"));
                }
            }
            Err(e) => report(format!("could not open {target} (error {e})")),
        }
    });
}

/// Opens Explorer with the item selected.
pub fn reveal(path: &str) {
    let params = format!("/select,\"{path}\"");
    run(move || {
        let _ = exec("open", &explorer(), Some(&params), None, SW_SHOWNORMAL.0);
    });
}

/// Windows' "Open with" dialog for a file. The dialog is modal, so it gets
/// its own thread instead of holding up the shell worker.
pub fn open_with(path: &str) {
    use windows::Win32::UI::Shell::{
        OAIF_ALLOW_REGISTRATION, OAIF_EXEC, OPENASINFO, SHOpenWithDialog,
    };
    let file = wide(path);
    let _ = std::thread::Builder::new()
        .name("keywright-open-with".into())
        .spawn(move || {
            // SAFETY: COM for this short-lived thread; the string outlives the call.
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE);
                let info = OPENASINFO {
                    pcszFile: PCWSTR(file.as_ptr()),
                    oaifInFlags: OAIF_EXEC | OAIF_ALLOW_REGISTRATION,
                    ..Default::default()
                };
                let _ = SHOpenWithDialog(None, &info);
            }
        });
}

/// The file's Properties window (the shell shows it on its own thread).
pub fn properties(path: &str) {
    use windows::Win32::UI::Shell::{SHOP_FILEPATH, SHObjectProperties};
    let file = wide(path);
    run(move || {
        // SAFETY: the string outlives the call.
        unsafe {
            let _ = SHObjectProperties(None, SHOP_FILEPATH, PCWSTR(file.as_ptr()), PCWSTR::null());
        }
    });
}

/// Whether `path` is a folder, for the look of a list. Places on the network
/// are not asked: a share that is gone answers only after many seconds, and
/// the window would stand still. They count as files.
pub fn is_folder(path: &str) -> bool {
    !on_network(path) && Path::new(path).is_dir()
}

/// A `\\\\server\\share` path, or a drive letter that stands for one.
fn on_network(path: &str) -> bool {
    if path.starts_with("\\\\") || path.starts_with("//") {
        return true;
    }
    let b = path.as_bytes();
    if b.len() < 2 || b[1] != b':' || !b[0].is_ascii_alphabetic() {
        return false;
    }
    // From winbase.h; the crate keeps it in a module of old functions.
    const DRIVE_REMOTE: u32 = 4;
    let root = wide(&format!("{}:\\", b[0] as char));
    // SAFETY: the string outlives the call.
    unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == DRIVE_REMOTE }
}

/// Opens a terminal in a folder, or in the folder that holds a file: Windows
/// Terminal when installed, else the classic console.
pub fn terminal_at(path: &str) {
    let path = path.to_string();
    run(move || {
        let dir = folder_of(&path);
        let args = format!("-d \"{dir}\"");
        if exec("open", "wt.exe", Some(&args), Some(&dir), SW_SHOWNORMAL.0).is_err()
            && exec(
                "open",
                &system("cmd.exe"),
                None,
                Some(&dir),
                SW_SHOWNORMAL.0,
            )
            .is_err()
        {
            report(format!("could not open a terminal in {dir}"));
        }
    });
}

/// The folder itself, or the folder that holds a file.
fn folder_of(path: &str) -> String {
    let p = Path::new(path);
    if p.is_dir() {
        path.to_string()
    } else {
        p.parent()
            .map_or_else(|| path.to_string(), |d| d.display().to_string())
    }
}

/// Starts a program, document, folder, link or Store app
/// (`shell:AppsFolder\<AppUserModelID>`).
pub fn launch(name: &str, target: &str, args: &str, start_in: &str, minimized: bool) {
    let (name, target, args, dir) = (
        name.to_string(),
        expand_env(target),
        args.to_string(),
        expand_env(start_in),
    );
    run(move || {
        let show = if minimized {
            SW_SHOWMINNOACTIVE.0
        } else {
            SW_SHOWNORMAL.0
        };
        if let Err(e) = exec("open", &target, Some(&args), Some(&dir), show) {
            report(format!("{name}: could not start {target} (error {e})"));
        }
    });
}

/// `%USERPROFILE%\x` → the real path (only variables that exist).
pub fn expand_env(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('%') {
            Some(end) => {
                let name = &after[..end];
                match std::env::var(name) {
                    Ok(v) if !name.is_empty() => out.push_str(&v),
                    _ => {
                        out.push('%');
                        out.push_str(name);
                        out.push('%');
                    }
                }
                rest = &after[end + 1..];
            }
            None => {
                out.push('%');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}
