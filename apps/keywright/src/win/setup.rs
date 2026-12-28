//! Installing Keywright as a regular Windows program (D-044): the exe copies
//! itself to `%LOCALAPPDATA%\Programs\Keywright`, adds a Start menu entry and
//! registers in "Installed apps" with an uninstaller. Everything is per user,
//! so no administrator rights are involved, and settings stay where they are.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use keywright_core::files;
use keywright_core::i18n::Lang;
use keywright_core::ipc::method;
use keywright_core::paths::Dirs;
use serde_json::Value;
use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
    CoTaskMemFree, IPersistFile,
};
use windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_DWORD, REG_SZ, RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW,
    RegSetKeyValueW,
};
use windows::Win32::System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows::Win32::UI::Shell::{
    FOLDERID_Programs, IShellLinkW, KF_FLAG_DEFAULT, SHGetKnownFolderPath, ShellLink,
};
use windows::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONERROR, MB_ICONQUESTION, MB_OK, MB_SETFOREGROUND, MB_YESNO,
    MESSAGEBOX_STYLE, MessageBoxW,
};
use windows::core::{HSTRING, Interface, PCWSTR, w};

use super::{app, autostart, net, pipe, update};

const UNINSTALL: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Uninstall\\Keywright");
const EXE: &str = "keywright.exe";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DETACHED_PROCESS: u32 = 0x0000_0008;

/// Where the installed program lives. Never the data folder
/// (`%LOCALAPPDATA%\Keywright`): uninstalling removes this one.
fn dir() -> Result<PathBuf, String> {
    std::env::var_os("LOCALAPPDATA")
        .map(|d| PathBuf::from(d).join("Programs").join("Keywright"))
        .ok_or_else(|| "%LOCALAPPDATA% is not set".into())
}

fn same(a: &Path, b: &Path) -> bool {
    a.to_string_lossy()
        .eq_ignore_ascii_case(&b.to_string_lossy())
}

/// The installed exe, when there is one.
pub fn installed_exe() -> Option<PathBuf> {
    let exe = dir().ok()?.join(EXE);
    exe.is_file().then_some(exe)
}

/// This process is the installed program.
pub fn is_installed_copy() -> bool {
    match (std::env::current_exe(), installed_exe()) {
        (Ok(me), Some(exe)) => same(&me, &exe),
        _ => false,
    }
}

/// Installing makes sense for a loose exe: not for a portable folder nor a
/// copy that Scoop or winget looks after.
pub fn can_install(dirs: &Dirs) -> bool {
    !dirs.portable
        && !is_installed_copy()
        && std::env::current_exe().is_ok_and(|e| update::managed_by(&e).is_none())
}

fn set_text(name: PCWSTR, text: &str) -> Result<(), String> {
    let data = HSTRING::from(text);
    // SAFETY: the data is a live NUL-terminated string of the given size.
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            UNINSTALL,
            name,
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            ((data.len() + 1) * 2) as u32,
        )
    };
    if r == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("registry error {}", r.0))
    }
}

fn set_number(name: PCWSTR, n: u32) -> Result<(), String> {
    // SAFETY: four bytes from a live u32.
    let r = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            UNINSTALL,
            name,
            REG_DWORD.0,
            Some((&raw const n).cast()),
            4,
        )
    };
    if r == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(format!("registry error {}", r.0))
    }
}

/// The entry in Settings → Apps → Installed apps.
fn register(exe: &Path) -> Result<(), String> {
    let path = exe.display().to_string();
    let folder = exe.parent().unwrap_or(exe).display().to_string();
    let kb = std::fs::metadata(exe).map_or(0, |m| m.len() / 1024) as u32;
    set_text(w!("DisplayName"), "Keywright")?;
    set_text(w!("DisplayVersion"), keywright_core::VERSION)?;
    set_text(w!("Publisher"), "dalcorsogabriel")?;
    set_text(w!("DisplayIcon"), &format!("{path},0"))?;
    set_text(w!("InstallLocation"), &folder)?;
    set_text(w!("UninstallString"), &format!("\"{path}\" uninstall"))?;
    set_text(
        w!("QuietUninstallString"),
        &format!("\"{path}\" uninstall --quiet"),
    )?;
    set_text(
        w!("URLInfoAbout"),
        "https://github.com/dalcorsogabriel/keywright",
    )?;
    set_number(w!("EstimatedSize"), kb)?;
    set_number(w!("NoModify"), 1)?;
    set_number(w!("NoRepair"), 1)
}

/// At start: after an update the entry must show the new version.
pub fn refresh() -> Option<String> {
    if !is_installed_copy() {
        return None;
    }
    let mut buf = [0u16; 64];
    let mut size = std::mem::size_of_val(&buf) as u32;
    // SAFETY: buffer and its byte size match.
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            UNINSTALL,
            w!("DisplayVersion"),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    let n = (size as usize / 2).min(buf.len());
    let known = String::from_utf16_lossy(&buf[..n]);
    if r == ERROR_SUCCESS && known.trim_end_matches('\0') == keywright_core::VERSION {
        return None;
    }
    let exe = installed_exe()?;
    // Entries that came with a later version; one the user deleted stays
    // deleted until the next update.
    if shortcut_path(MAIN).is_ok_and(|p| p.exists()) {
        // SAFETY: COM for this thread, before anything else runs on it.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        let _ = add_shortcuts(&exe);
    }
    Some(match register(&exe) {
        Ok(()) => format!("installed apps entry now says {}", keywright_core::VERSION),
        Err(e) => format!("installed apps entry: {e}"),
    })
}

const MAIN: &str = "Keywright";
/// The network tools by the names people search for them.
const NETWORK: [&str; 2] = ["Keywright Network", "Keywright Rede"];

/// A Start menu entry; Windows search finds the program through it.
fn shortcut_path(name: &str) -> Result<PathBuf, String> {
    // SAFETY: the returned string is copied, then freed.
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Programs, KF_FLAG_DEFAULT, None)
            .map_err(|e| format!("no Start menu folder: {e}"))?;
        let s = p.to_string().map_err(|e| e.to_string());
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(PathBuf::from(s?).join(format!("{name}.lnk")))
    }
}

/// Needs COM on this thread.
fn add_shortcuts(exe: &Path) -> Result<(), String> {
    add_shortcut(
        MAIN,
        exe,
        "",
        "Keyboard-first power tools and network tools for Windows",
    )?;
    let name = NETWORK[usize::from(is_pt())];
    let other = NETWORK[usize::from(!is_pt())];
    if let Ok(p) = shortcut_path(other) {
        let _ = std::fs::remove_file(p); // the language changed
    }
    add_shortcut(
        name,
        exe,
        "--open network.open",
        "Ping, traceroute, MTR, DNS, ports and subnets",
    )
}

fn add_shortcut(name: &str, exe: &Path, args: &str, about: &str) -> Result<(), String> {
    let link = shortcut_path(name)?;
    let (args, about) = (HSTRING::from(args), HSTRING::from(about));
    let target = HSTRING::from(exe.as_os_str());
    let folder = HSTRING::from(exe.parent().unwrap_or(exe).as_os_str());
    let file = HSTRING::from(link.as_os_str());
    let save = || -> windows::core::Result<()> {
        // SAFETY: COM is initialized; every string outlives its call.
        unsafe {
            let s: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
            s.SetPath(&target)?;
            s.SetWorkingDirectory(&folder)?;
            s.SetIconLocation(&target, 0)?;
            s.SetArguments(&args)?;
            s.SetDescription(&about)?;
            s.cast::<IPersistFile>()?.Save(&file, true)
        }
    };
    save().map_err(|e| format!("Start menu shortcut: {e}"))
}

/// Writes this exe next to the installed one, ready to be swapped in.
/// The bytes are read from the running exe, so what is installed is exactly
/// what the user started.
fn stage() -> Result<(PathBuf, PathBuf), String> {
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    let dir = dir()?;
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let new = dir.join("keywright.exe.new");
    let data = std::fs::read(&me).map_err(|e| format!("{}: {e}", me.display()))?;
    files::write(&new, &data).map_err(|e| format!("{}: {e}", new.display()))?;
    Ok((new, dir.join(EXE)))
}

/// Puts the staged exe in place and registers it.
fn finish(new: &Path, exe: &Path) -> Result<(), String> {
    let old = exe.with_file_name("keywright.exe.old");
    let _ = std::fs::remove_file(&old);
    let had = exe.exists();
    if had {
        std::fs::rename(exe, &old).map_err(|e| format!("cannot replace the program: {e}"))?;
    }
    if let Err(e) = std::fs::rename(new, exe) {
        if had {
            let _ = std::fs::rename(&old, exe);
        }
        return Err(format!("cannot write the program: {e}"));
    }
    let _ = std::fs::remove_file(&old);
    // SAFETY: COM for this thread; harmless when it already has it.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    // Listed in "Installed apps" whatever becomes of the shortcuts: that is
    // where it can be removed.
    let shortcuts = add_shortcuts(exe);
    register(exe)?;
    shortcuts
}

/// From the running app: installs, then starts the installed copy, which
/// waits for this process. The caller quits right after. Blocking.
pub fn install_from_app() -> Result<(), String> {
    let (new, exe) = stage()?;
    finish(&new, &exe)?;
    std::process::Command::new(&exe)
        .env(update::WAIT_PID_VAR, std::process::id().to_string())
        .creation_flags(DETACHED_PROCESS)
        .spawn()
        .map_err(|e| format!("installed, but could not start it: {e}"))?;
    Ok(())
}

/// Whether Keywright runs for this user (it holds the single-instance mutex).
fn running(sid: &str) -> bool {
    let name = HSTRING::from(app::mutex_name(sid));
    // SAFETY: the handle is closed at once.
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, &name) {
            Ok(h) => {
                let _ = CloseHandle(h);
                true
            }
            Err(_) => false,
        }
    }
}

/// Asks the running Keywright to quit and waits for it.
fn stop_running(sid: &str) -> Result<bool, String> {
    if !running(sid) {
        return Ok(false);
    }
    let begun = Instant::now();
    while begun.elapsed() < Duration::from_secs(15) {
        // Asked again: it may still have been starting.
        let _ = pipe::call(sid, method::QUIT, Value::Null);
        for _ in 0..12 {
            std::thread::sleep(Duration::from_millis(250));
            if !running(sid) {
                return Ok(true);
            }
        }
    }
    Err("Keywright is still running; quit it from the tray icon and try again".into())
}

fn is_pt() -> bool {
    Dirs::from_env().is_some_and(|d| app::language(&d) == Lang::Pt)
}

fn message(text: &str, style: MESSAGEBOX_STYLE) -> bool {
    let text = HSTRING::from(text);
    // SAFETY: strings outlive the call.
    unsafe { MessageBoxW(None, &text, w!("Keywright"), style | MB_SETFOREGROUND) == IDYES }
}

fn failed(head: &str, e: &str, quiet: bool) -> ExitCode {
    eprintln!("{head} {e}");
    if !quiet {
        message(&format!("{head}\n\n{e}"), MB_OK | MB_ICONERROR);
    }
    ExitCode::FAILURE
}

/// The setup file, or `keywright install`. Quiet: no messages, and it only
/// starts the program again if it was running.
pub fn install(quiet: bool) -> ExitCode {
    let pt = is_pt();
    let done = || -> Result<(), String> {
        let sid = pipe::user_sid()?;
        if is_installed_copy() {
            return Err(if pt {
                "O Keywright já está instalado.".into()
            } else {
                "Keywright is already installed.".to_string()
            });
        }
        let (new, exe) = stage()?;
        let was_running = match stop_running(&sid) {
            Ok(r) => r,
            Err(e) => {
                let _ = std::fs::remove_file(&new);
                return Err(e);
            }
        };
        finish(&new, &exe)?;
        if quiet && !was_running {
            return Ok(());
        }
        let mut c = std::process::Command::new(&exe);
        if quiet {
            c.arg("--background");
        }
        c.creation_flags(DETACHED_PROCESS)
            .spawn()
            .map_err(|e| format!("installed, but could not start it: {e}"))?;
        Ok(())
    };
    match done() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) if pt => failed("Não foi possível instalar o Keywright.", &e, quiet),
        Err(e) => failed("Keywright could not be installed.", &e, quiet),
    }
}

/// From "Installed apps", or `keywright uninstall`. Asks before removing
/// anything; quiet keeps the user's settings and data.
pub fn uninstall(quiet: bool) -> ExitCode {
    let pt = is_pt();
    let tr = |en: &'static str, p: &'static str| if pt { p } else { en };
    let head = tr(
        "Keywright could not be uninstalled.",
        "Não foi possível desinstalar o Keywright.",
    );
    let Some(exe) = installed_exe() else {
        return failed(
            head,
            tr("It is not installed.", "Ele não está instalado."),
            quiet,
        );
    };
    let ask = MB_YESNO | MB_ICONQUESTION;
    if !quiet && !message(tr("Uninstall Keywright?", "Desinstalar o Keywright?"), ask) {
        return ExitCode::SUCCESS;
    }
    let wipe = !quiet
        && message(
            tr(
                "Also delete your settings, shortcuts, snippets, macros and clipboard history?\n\nThis cannot be undone. Choose No to keep them for a later install.",
                "Apagar também suas configurações, atalhos, snippets, macros e o histórico da área de transferência?\n\nIsso não pode ser desfeito. Escolha Não para guardá-los para uma instalação futura.",
            ),
            ask | MB_DEFBUTTON2,
        );
    match remove(&exe, wipe) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => failed(head, &e, quiet),
    }
}

fn remove(exe: &Path, wipe: bool) -> Result<(), String> {
    stop_running(&pipe::user_sid()?)?;
    autostart::forget(exe);
    // The program goes first: if this fails, the entry in "Installed apps"
    // stays and the user can try again.
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    if same(&me, exe) {
        // A running exe cannot be deleted, but it can be moved away.
        let gone = std::env::temp_dir().join(format!("keywright-{}.old.exe", std::process::id()));
        std::fs::rename(exe, &gone).map_err(|e| format!("cannot remove {}: {e}", exe.display()))?;
        delete_later(&gone);
    } else {
        std::fs::remove_file(exe).map_err(|e| format!("cannot remove {}: {e}", exe.display()))?;
    }
    for ext in ["new", "old"] {
        let _ = std::fs::remove_file(exe.with_file_name(format!("{EXE}.{ext}")));
    }
    // Only if nothing else is in it.
    let _ = std::env::set_current_dir(std::env::temp_dir());
    if let Some(dir) = exe.parent() {
        let _ = std::fs::remove_dir(dir);
    }
    for name in [MAIN, NETWORK[0], NETWORK[1]] {
        if let Ok(link) = shortcut_path(name) {
            let _ = std::fs::remove_file(link);
        }
    }
    // SAFETY: a constant key path below HKCU.
    unsafe {
        let _ = RegDeleteTreeW(HKEY_CURRENT_USER, UNINSTALL);
    }
    if wipe
        && let Some(d) = Dirs::from_env()
        && !d.portable
    {
        for p in [&d.config, &d.data] {
            if p.exists() {
                std::fs::remove_dir_all(p).map_err(|e| format!("{}: {e}", p.display()))?;
            }
        }
    }
    Ok(())
}

/// Deletes the moved exe a few seconds after this process has ended.
fn delete_later(file: &Path) {
    let system = net::system_dir();
    let line = format!(
        "/d /c \"{system}\\ping.exe -n 4 127.0.0.1 >nul & del /f /q \"{}\"\"",
        file.display()
    );
    let _ = std::process::Command::new(format!("{system}\\cmd.exe"))
        .raw_arg(line)
        .creation_flags(CREATE_NO_WINDOW)
        .spawn();
}
