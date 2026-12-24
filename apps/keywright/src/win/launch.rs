//! Launchers ("open this program with a shortcut") and the list of
//! installed apps (Start menu, including Store apps) for the palette.

use futures::channel::mpsc::UnboundedSender;
use keywright_core::settings::Launcher;
use keywright_input_win::winutil;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
    SHGetKnownFolderItem, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::Win32::UI::WindowsAndMessaging::{IsIconic, SW_MINIMIZE, SW_RESTORE, ShowWindowAsync};

use super::app::Event;
use super::shell;

/// One entry of the Start menu.
#[derive(Clone, Debug)]
pub struct AppEntry {
    pub name: String,
    /// `shell:AppsFolder\<id>`: starts desktop and Store apps alike.
    pub target: String,
}

/// Reads the Start menu's app list on the shell worker; the result arrives
/// as [`Event::Apps`].
pub fn load_apps(events: UnboundedSender<Event>) {
    shell::run(move || {
        let apps = apps_folder().unwrap_or_default();
        let _ = events.unbounded_send(Event::Apps(apps));
    });
}

fn apps_folder() -> windows::core::Result<Vec<AppEntry>> {
    // SAFETY: COM calls on the worker's apartment; strings freed with
    // CoTaskMemFree after copying.
    unsafe {
        let folder: IShellItem = SHGetKnownFolderItem(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None)?;
        let items: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut out = Vec::new();
        loop {
            let mut got = [None];
            let mut n = 0u32;
            if items.Next(&mut got, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(item) = got[0].take() else { break };
            let name = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok().map(|p| {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            });
            let id = item
                .GetDisplayName(SIGDN_PARENTRELATIVEPARSING)
                .ok()
                .map(|p| {
                    let s = p.to_string().unwrap_or_default();
                    CoTaskMemFree(Some(p.0 as *const _));
                    s
                });
            if let (Some(name), Some(id)) = (name, id)
                && !name.is_empty()
                && !id.is_empty()
                && out.len() < 3000
            {
                out.push(AppEntry {
                    name,
                    target: format!("shell:AppsFolder\\{id}"),
                });
            }
        }
        out.sort_by_key(|a| a.name.to_lowercase());
        out.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name));
        Ok(out)
    }
}

/// Exe name a launcher starts, when it is a program path.
fn exe_name(target: &str) -> Option<String> {
    let t = shell::expand_env(target);
    let t = t.trim().trim_matches('"');
    t.to_lowercase()
        .ends_with(".exe")
        .then(|| keywright_core::clip::file_name(t).to_lowercase())
}

/// Top-level app windows of a program, front-most first.
fn windows_of(exe: &str) -> Vec<HWND> {
    let mut v = winutil::app_windows();
    v.retain(|h| winutil::exe_of(*h).as_deref() == Some(exe));
    v
}

/// Runs a launcher: start the program, or switch to it when it already runs
/// ("focus"), or minimize it when it is already in front ("toggle").
pub fn run(l: &Launcher) {
    let l = l.clone();
    shell::run(move || {
        if l.mode != "launch"
            && let Some(exe) = exe_name(&l.target)
        {
            let wins = windows_of(&exe);
            if let Some(&h) = wins.first() {
                let fg = winutil::foreground();
                if l.mode == "toggle" && fg == Some(h) {
                    // SAFETY: asynchronous; never waits for the app.
                    unsafe {
                        let _ = ShowWindowAsync(h, SW_MINIMIZE);
                    }
                    return;
                }
                // Several windows: cycle to the next one.
                let pick = match fg.and_then(|f| wins.iter().position(|w| *w == f)) {
                    Some(i) => wins[(i + 1) % wins.len()],
                    None => h,
                };
                // SAFETY: plain query + asynchronous restore.
                unsafe {
                    if IsIconic(pick).as_bool() {
                        let _ = ShowWindowAsync(pick, SW_RESTORE);
                    }
                }
                winutil::force_foreground(pick);
                return;
            }
        }
        shell::launch(&l.name, &l.target, &l.args, &l.start_in, false);
    });
}
