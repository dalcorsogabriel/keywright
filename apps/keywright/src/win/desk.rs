//! Saving and restoring desks: which app windows are open and where. Reads
//! window titles and program paths, never contents. Runs on worker threads.

use std::time::{Duration, Instant};

use keywright_core::desks::{self, Desk, Spot, State};
use keywright_core::zones::Rect;
use keywright_input_win::winutil;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::core::PWSTR;

use super::shell;

/// Hosts the windows of Store apps; the app itself is another process.
const FRAME_HOST: &str = "applicationframehost.exe";
/// How long a started program may take to show its window.
const OPEN_LIMIT: Duration = Duration::from_secs(20);

/// Store id of the app behind a frame-host window.
fn window_app_id(h: HWND) -> Option<String> {
    // SAFETY: COM is initialized on this thread; the string is copied, then
    // freed with CoTaskMemFree.
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(h).ok()?;
        let v = store.GetValue(&PKEY_AppUserModel_ID).ok()?;
        let p = PropVariantToStringAlloc(&v).ok()?;
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as *const _));
        (!s.is_empty()).then_some(s)
    }
}

/// Package id of a process (Notepad and others are packaged programs whose
/// folder changes with every update).
fn process_app_id(pid: u32) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut len = buf.len() as u32;
    // SAFETY: the handle is closed; the buffer length is passed.
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let r = GetApplicationUserModelId(p, &mut len, Some(PWSTR(buf.as_mut_ptr())));
        let _ = CloseHandle(p);
        if r.is_err() {
            return None;
        }
    }
    let n = (len as usize).saturating_sub(1).min(buf.len());
    (n > 0).then(|| String::from_utf16_lossy(&buf[..n]))
}

/// Every open app window as it is now, front-most first.
fn snapshot() -> Vec<(HWND, Spot)> {
    let me = std::process::id();
    winutil::app_windows()
        .into_iter()
        .filter_map(|h| {
            let pid = winutil::pid(h);
            if pid == me {
                return None;
            }
            let exe = winutil::exe_of(h)?;
            let path = winutil::process_path(pid).unwrap_or_default();
            let app_id = if exe == FRAME_HOST {
                window_app_id(h)?
            } else {
                process_app_id(pid).unwrap_or_default()
            };
            let r = winutil::visible_rect(h);
            // Helper windows some programs keep "visible" without a size.
            if !winutil::is_minimized(h) && (r.w < 8 || r.h < 8) {
                return None;
            }
            let state = if winutil::is_minimized(h) {
                State::Minimized
            } else if winutil::is_maximized(h) {
                State::Maximized
            } else {
                State::Normal
            };
            Some((
                h,
                Spot {
                    exe,
                    path,
                    app_id,
                    title: winutil::title(h),
                    x: r.x,
                    y: r.y,
                    w: r.w,
                    h: r.h,
                    state,
                },
            ))
        })
        .collect()
}

/// Remembers the open windows. Runs on the shell worker (it has COM).
pub fn capture(name: &str, saved: u64) -> Desk {
    Desk {
        name: name.to_string(),
        saved,
        windows: snapshot().into_iter().map(|(_, s)| s).collect(),
    }
}

/// Puts one window where it was. Every call is asynchronous for the other
/// app, so the short waits let it catch up.
fn place(h: HWND, s: &Spot, screens: &[Rect]) -> bool {
    if !winutil::can_control(h) || winutil::is_hung(h) {
        return false;
    }
    let pause = || std::thread::sleep(Duration::from_millis(120));
    match s.state {
        State::Minimized => winutil::minimize(h),
        State::Normal => {
            if winutil::is_maximized(h) || winutil::is_minimized(h) {
                winutil::restore(h);
                pause();
            }
            // A window that was minimized before it was maximized comes back
            // maximized first.
            if winutil::is_maximized(h) {
                winutil::restore(h);
                pause();
            }
            let r = desks::fit(s.rect(), screens);
            winutil::place_visible(h, r, winutil::frame_margins(h), true);
        }
        State::Maximized => {
            let there = s.rect();
            let (cx, cy) = (there.x + there.w / 2, there.y + there.h / 2);
            let here = winutil::visible_rect(h);
            let same_screen = winutil::work_area_of(h) == winutil::work_area_at(cx, cy);
            if winutil::is_maximized(h) && !winutil::is_minimized(h) && same_screen {
                return true;
            }
            if winutil::is_minimized(h) || winutil::is_maximized(h) {
                winutil::restore(h);
                pause();
            }
            if !same_screen {
                let work = winutil::work_area_at(cx, cy);
                let r = keywright_core::zones::centered(here, work);
                winutil::place_visible(h, desks::fit(r, &[work]), winutil::frame_margins(h), true);
                pause();
            }
            winutil::maximize(h);
        }
    }
    true
}

pub struct Restored {
    pub placed: usize,
    /// Programs that did not open or cannot be moved.
    pub missing: Vec<String>,
    /// Programs that had to be started.
    pub started: Vec<String>,
}

/// Puts the windows of a desk back and opens the programs that are missing.
/// Blocking: call it from a thread of its own.
pub fn restore(d: &Desk) -> Restored {
    // SAFETY: COM for this short-lived thread.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    let screens = winutil::monitors();
    let open = snapshot();
    let mut placed = 0;
    let mut missing: Vec<String> = Vec::new();
    let mut waiting: Vec<&Spot> = Vec::new();
    let known: Vec<Spot> = open.iter().map(|(_, s)| s.clone()).collect();
    for (spot, hit) in d.windows.iter().zip(desks::assign(&d.windows, &known)) {
        match hit {
            Some(j) if place(open[j].0, spot, &screens) => placed += 1,
            Some(_) => missing.push(spot.exe.clone()),
            None => waiting.push(spot),
        }
    }
    // Only programs with no window at all are started, once each: a browser
    // with one window less than before is not opened again.
    let running: Vec<&str> = known.iter().map(Spot::app).collect();
    waiting.retain(|s| !running.contains(&s.app()));
    let mut started: Vec<&str> = Vec::new();
    let mut names: Vec<String> = Vec::new();
    for s in &waiting {
        if started.contains(&s.app()) {
            continue;
        }
        started.push(s.app());
        names.push(s.exe.clone());
        if let Some(target) = s.launch_target() {
            shell::launch(&s.exe, &target, "", "", s.state == State::Minimized);
        }
    }
    let begun = Instant::now();
    let mut fresh: Vec<(HWND, &Spot)> = Vec::new();
    while !waiting.is_empty() && begun.elapsed() < OPEN_LIMIT {
        std::thread::sleep(Duration::from_millis(400));
        let now: Vec<(HWND, Spot)> = snapshot()
            .into_iter()
            .filter(|(h, _)| {
                !open.iter().any(|(o, _)| o == h) && !fresh.iter().any(|(f, _)| f == h)
            })
            .collect();
        let spots: Vec<Spot> = waiting.iter().map(|s| (*s).clone()).collect();
        let list: Vec<Spot> = now.iter().map(|(_, s)| s.clone()).collect();
        let hits = desks::assign(&spots, &list);
        let mut left = Vec::new();
        for (s, hit) in waiting.into_iter().zip(hits) {
            match hit {
                Some(j) => {
                    place(now[j].0, s, &screens);
                    fresh.push((now[j].0, s));
                }
                None => left.push(s),
            }
        }
        waiting = left;
    }
    // Programs often move their own window right after showing it.
    if !fresh.is_empty() {
        std::thread::sleep(Duration::from_millis(900));
    }
    for (h, s) in fresh {
        if place(h, s, &screens) {
            placed += 1;
        } else {
            missing.push(s.exe.clone());
        }
    }
    for s in waiting {
        if !missing.contains(&s.exe) {
            missing.push(s.exe.clone());
        }
    }
    Restored {
        placed,
        missing,
        started: names,
    }
}
