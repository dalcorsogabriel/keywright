//! Small Win32 helpers shared by the input thread and the app: windows
//! under the cursor, process names, monitor work areas, placing windows by
//! their *visible* frame (Windows 10/11 add invisible resize borders).

use keywright_core::zones::Rect;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, MAX_PATH, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DWMWINDOWATTRIBUTE, DwmGetWindowAttribute,
    DwmSetWindowAttribute,
};
use windows::Win32::Graphics::Gdi::{
    ClientToScreen, EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST,
    MONITORINFO, MonitorFromPoint, MonitorFromWindow,
};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentThreadId, OpenProcess, PROCESS_NAME_WIN32,
    PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumWindows, GA_ROOT, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor,
    GetClassNameW, GetClientRect, GetForegroundWindow, GetLayeredWindowAttributes, GetWindow,
    GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, GetWindowTextW, GetWindowThreadProcessId,
    HWND_BOTTOM, HWND_NOTOPMOST, HWND_TOPMOST, IsHungAppWindow, IsIconic, IsWindowVisible,
    IsZoomed, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, PostMessageW, SC_CLOSE,
    SET_WINDOW_POS_FLAGS, SHOW_WINDOW_CMD, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE,
    SWP_ASYNCWINDOWPOS, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    SetForegroundWindow, SetLayeredWindowAttributes, SetWindowLongPtrW, SetWindowPos,
    ShowWindowAsync, WINDOWPLACEMENT, WM_SYSCOMMAND, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WindowFromPoint,
};
use windows::core::BOOL;

/// Window handles cross threads as plain numbers.
pub fn to_raw(h: HWND) -> isize {
    h.0 as isize
}
pub fn from_raw(v: isize) -> HWND {
    HWND(v as *mut _)
}

pub fn rect(r: RECT) -> Rect {
    Rect::new(r.left, r.top, r.right - r.left, r.bottom - r.top)
}

/// The top-level window under a screen point.
pub fn root_at(x: i32, y: i32) -> Option<HWND> {
    // SAFETY: plain Win32 queries.
    unsafe {
        let h = WindowFromPoint(POINT { x, y });
        if h.0.is_null() {
            return None;
        }
        let root = GetAncestor(h, GA_ROOT);
        (!root.0.is_null()).then_some(root)
    }
}

/// The top-level window that owns `h` (itself when it is top-level).
pub fn root(h: HWND) -> HWND {
    // SAFETY: plain query.
    let r = unsafe { GetAncestor(h, GA_ROOT) };
    if r.0.is_null() { h } else { r }
}

/// Mouse position in screen pixels.
pub fn cursor_pos() -> Option<(i32, i32)> {
    let mut p = POINT::default();
    // SAFETY: local out-parameter.
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetCursorPos(&mut p) }
        .ok()
        .map(|()| (p.x, p.y))
}

pub fn foreground() -> Option<HWND> {
    // SAFETY: no arguments.
    let h = unsafe { GetForegroundWindow() };
    (!h.0.is_null()).then_some(h)
}

pub fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: buffer sized above.
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Title-bar text. Windows keeps a copy, so a hung app cannot block this.
pub fn title(h: HWND) -> String {
    let mut buf = [0u16; 512];
    // SAFETY: the buffer is ours; the call writes at most its length.
    let n = unsafe { GetWindowTextW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// The windows a person would call "open": top-level, titled, on this
/// desktop, not tool windows and not the shell. Front-most first; minimized
/// ones included.
pub fn app_windows() -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the Vec below, alive for the call.
        let out = unsafe { &mut *(data.0 as *mut Vec<HWND>) };
        // SAFETY: plain queries.
        let candidate = unsafe {
            IsWindowVisible(h).as_bool()
                && GetWindow(h, GW_OWNER).is_err()
                && GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
        };
        if candidate && !title(h).is_empty() && !is_cloaked(h) && !is_shell(h) {
            out.push(h);
        }
        BOOL(1)
    }
    let mut out: Vec<HWND> = Vec::new();
    // SAFETY: the callback only touches `out` during the call.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut out as *mut Vec<HWND> as isize));
    }
    out
}

pub fn is_minimized(h: HWND) -> bool {
    // SAFETY: plain query.
    unsafe { IsIconic(h).as_bool() }
}

/// Desktop, taskbar and similar shell windows that gestures must ignore.
pub fn is_shell(h: HWND) -> bool {
    matches!(
        class_name(h).as_str(),
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "NotifyIconOverflowWindow"
            | "Windows.UI.Core.CoreWindow"
            | "XamlExplorerHostIslandWindow"
            | "TopLevelWindowForOverflowXamlIsland"
    )
}

pub fn pid(h: HWND) -> u32 {
    let mut pid = 0u32;
    // SAFETY: out-pointer to a local.
    unsafe {
        GetWindowThreadProcessId(h, Some(&mut pid));
    }
    pid
}

/// Lower-case executable name (e.g. "notepad.exe") of a process.
pub fn exe_of_pid(pid: u32) -> Option<String> {
    // SAFETY: handle closed below; buffer sized by `len`.
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; MAX_PATH as usize * 2];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            p,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(p);
        ok.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        Some(path.rsplit('\\').next().unwrap_or(&path).to_lowercase())
    }
}

pub fn exe_of(h: HWND) -> Option<String> {
    exe_of_pid(pid(h))
}

/// Work area (screen minus taskbar) of the monitor nearest a point.
pub fn work_area_at(x: i32, y: i32) -> Rect {
    // SAFETY: MONITORINFO sized; monitor handle from the system.
    unsafe {
        let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        work_area(m)
    }
}

pub fn work_area_of(h: HWND) -> Rect {
    // SAFETY: as above.
    unsafe { work_area(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)) }
}

unsafe fn work_area(m: windows::Win32::Graphics::Gdi::HMONITOR) -> Rect {
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: valid monitor handle and sized struct.
    if unsafe { GetMonitorInfoW(m, &mut mi) }.as_bool() {
        rect(mi.rcWork)
    } else {
        Rect::new(0, 0, 1366, 728)
    }
}

/// Window rectangle including invisible borders.
pub fn window_rect(h: HWND) -> Rect {
    let mut r = RECT::default();
    // SAFETY: out-pointer to a local.
    unsafe {
        let _ = GetWindowRect(h, &mut r);
    }
    rect(r)
}

/// The rectangle the user sees (without the invisible resize borders).
pub fn visible_rect(h: HWND) -> Rect {
    let mut r = RECT::default();
    // SAFETY: out-pointer sized for RECT.
    let ok = unsafe {
        DwmGetWindowAttribute(
            h,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            &mut r as *mut RECT as *mut _,
            std::mem::size_of::<RECT>() as u32,
        )
    };
    if ok.is_ok() { rect(r) } else { window_rect(h) }
}

/// Invisible border sizes: (left, top, right, bottom).
pub fn frame_margins(h: HWND) -> (i32, i32, i32, i32) {
    let w = window_rect(h);
    let v = visible_rect(h);
    (
        v.x - w.x,
        v.y - w.y,
        w.right() - v.right(),
        w.bottom() - v.bottom(),
    )
}

/// Places a window so its visible frame is `target`.
pub fn place_visible(
    h: HWND,
    target: Rect,
    margins: (i32, i32, i32, i32),
    asynchronous: bool,
) -> bool {
    let (l, t, r, b) = margins;
    let mut flags: SET_WINDOW_POS_FLAGS = SWP_NOZORDER | SWP_NOACTIVATE;
    // Our own windows are always moved asynchronously: the caller may be the
    // hook thread, which must never wait on our UI thread.
    if asynchronous || pid(h) == std::process::id() {
        flags |= SWP_ASYNCWINDOWPOS;
    }
    // SAFETY: plain SetWindowPos.
    unsafe {
        SetWindowPos(
            h,
            None,
            target.x - l,
            target.y - t,
            target.w + l + r,
            target.h + t + b,
            flags,
        )
        .is_ok()
    }
}

/// Moves (and with `size` resizes) by window coordinates and returns once the
/// app has taken it. Never call it from the hook or UI thread.
pub fn place_and_wait(h: HWND, r: Rect, size: bool) {
    if is_hung(h) {
        return;
    }
    let mut flags: SET_WINDOW_POS_FLAGS = SWP_NOZORDER | SWP_NOACTIVATE;
    if !size {
        flags |= SWP_NOSIZE;
    }
    // Our own UI thread must get it between two messages of its own (D-032).
    if pid(h) == std::process::id() && !cfg!(test) {
        flags |= SWP_ASYNCWINDOWPOS;
    }
    // SAFETY: plain SetWindowPos.
    unsafe {
        let _ = SetWindowPos(h, None, r.x, r.y, r.w, r.h, flags);
    }
}

/// False when Windows refuses to touch the window: it belongs to a process
/// with a higher integrity level (an elevated app, D-005), or it is hung.
/// Never sends a message to the window, so a frozen app cannot block us.
pub fn can_control(h: HWND) -> bool {
    !is_hung(h) && !integrity::is_higher(pid(h))
}

/// The window's thread has not read its messages for about 5 seconds.
pub fn is_hung(h: HWND) -> bool {
    // SAFETY: plain query.
    unsafe { IsHungAppWindow(h).as_bool() }
}

mod integrity {
    use std::collections::HashMap;
    use std::sync::Mutex;
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{
        GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL,
        TOKEN_QUERY, TokenIntegrityLevel,
    };
    use windows::Win32::System::Threading::{
        GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_QUERY_LIMITED_INFORMATION,
    };

    /// Level of a process, and when it was read: ids are used again.
    static CACHE: Mutex<Option<HashMap<u32, (u32, Instant)>>> = Mutex::new(None);
    const KEEP: Duration = Duration::from_secs(60);

    fn level_of(process: HANDLE) -> Option<u32> {
        // SAFETY: token closed below; the buffer outlives the SID pointer.
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
            let mut buf = [0u8; 128];
            let mut len = 0u32;
            let ok = GetTokenInformation(
                token,
                TokenIntegrityLevel,
                Some(buf.as_mut_ptr().cast()),
                buf.len() as u32,
                &mut len,
            );
            let _ = CloseHandle(token);
            ok.ok()?;
            let label = &*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL);
            let sid = label.Label.Sid;
            let count = *GetSidSubAuthorityCount(sid);
            if count == 0 {
                return None;
            }
            Some(*GetSidSubAuthority(sid, u32::from(count - 1)))
        }
    }

    fn own() -> u32 {
        static OWN: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
        // SAFETY: pseudo handle of the current process.
        *OWN.get_or_init(|| level_of(unsafe { GetCurrentProcess() }).unwrap_or(0x2000))
    }

    /// True when the process runs at a higher integrity level than we do
    /// (or cannot be inspected at all, like protected system processes).
    pub fn is_higher(pid: u32) -> bool {
        if pid == 0 {
            return true;
        }
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        let map = cache.get_or_insert_with(HashMap::new);
        if let Some((level, read)) = map.get(&pid)
            && read.elapsed() < KEEP
        {
            return *level > own();
        }
        map.retain(|_, (_, read)| read.elapsed() < KEEP);
        // SAFETY: handle closed below.
        let level = unsafe {
            match OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                Ok(p) => {
                    let l = level_of(p).unwrap_or(u32::MAX);
                    let _ = CloseHandle(p);
                    l
                }
                Err(_) => u32::MAX,
            }
        };
        map.insert(pid, (level, Instant::now()));
        level > own()
    }

    /// Forget a process (its id may be reused).
    pub fn forget_all() {
        if let Ok(mut c) = CACHE.lock() {
            *c = None;
        }
    }
}

/// Clears the per-process integrity cache.
pub fn forget_processes() {
    integrity::forget_all();
}

pub fn is_maximized(h: HWND) -> bool {
    // SAFETY: plain query.
    unsafe { IsZoomed(h).as_bool() }
}

pub fn is_usable(h: HWND) -> bool {
    // SAFETY: plain queries.
    unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() }
}

pub fn maximize(h: HWND) {
    show_async(h, SW_MAXIMIZE);
}

pub fn restore(h: HWND) {
    show_async(h, SW_RESTORE);
}

pub fn minimize(h: HWND) {
    show_async(h, SW_MINIMIZE);
}

/// ShowWindowAsync never waits for the target thread (a hung app cannot
/// block the hook).
fn show_async(h: HWND, cmd: SHOW_WINDOW_CMD) {
    // SAFETY: plain call.
    unsafe {
        let _ = ShowWindowAsync(h, cmd);
    }
}

/// Asks the window to close, as its title-bar X would (posted, not sent).
pub fn close(h: HWND) {
    // SAFETY: posting a message never blocks.
    unsafe {
        let _ = PostMessageW(Some(h), WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
    }
}

/// Sends the window to the bottom of the stack.
pub fn lower(h: HWND) {
    // SAFETY: asynchronous SetWindowPos.
    unsafe {
        let _ = SetWindowPos(
            h,
            Some(HWND_BOTTOM),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// Size of the window when not maximized.
pub fn normal_size(h: HWND) -> (i32, i32) {
    let mut p = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    // SAFETY: sized struct.
    unsafe {
        let _ = GetWindowPlacement(h, &mut p);
    }
    let r = p.rcNormalPosition;
    ((r.right - r.left).max(200), (r.bottom - r.top).max(150))
}

pub fn is_topmost(h: HWND) -> bool {
    // SAFETY: plain query.
    unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

/// Toggles always-on-top; returns the new state.
pub fn toggle_topmost(h: HWND) -> bool {
    let on = !is_topmost(h);
    set_topmost(h, on);
    on
}

pub fn set_topmost(h: HWND, on: bool) {
    // SAFETY: asynchronous SetWindowPos.
    unsafe {
        let _ = SetWindowPos(
            h,
            Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// Colours the window border (Windows 11; ignored elsewhere). `None`
/// restores the system colour. `rgb` is 0xRRGGBB.
pub fn set_border_color(h: HWND, rgb: Option<u32>) {
    // DWMWA_BORDER_COLOR = 34; COLORREF is 0x00BBGGRR; DWMWA_COLOR_DEFAULT.
    let value: u32 = match rgb {
        Some(c) => ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF),
        None => 0xFFFF_FFFF,
    };
    // SAFETY: a 4-byte attribute value from a local.
    unsafe {
        let _ = DwmSetWindowAttribute(
            h,
            DWMWINDOWATTRIBUTE(34),
            &value as *const u32 as *const _,
            4,
        );
    }
}

/// Takes the frame off a popup that draws its own border: a window made
/// without a style gets a caption from Windows, and with it a line on three
/// sides that nobody paints. The window becomes exactly its content, which
/// stays where it is. `round`: with the corners and shadow of Windows;
/// without them for shapes of their own on a transparent window. Sends
/// messages to the window, so not from its own busy thread.
pub fn borderless(h: HWND, round: bool) {
    let round = if round { 2u32 } else { 1 }; // DWMWCP_ROUND, DWMWCP_DONOTROUND
    let mut size = RECT::default();
    let mut at = POINT::default();
    // SAFETY: only styles, attributes and the place of a window; everything
    // passed is a local that outlives its call.
    unsafe {
        let style = GetWindowLongPtrW(h, GWL_STYLE) as u32;
        if style & WS_CAPTION.0 == 0
            || GetClientRect(h, &mut size).is_err()
            || !ClientToScreen(h, &mut at).as_bool()
        {
            return; // done already, or closed meanwhile
        }
        let bare = style & !WS_CAPTION.0 | WS_POPUP.0;
        SetWindowLongPtrW(h, GWL_STYLE, bare as isize);
        let _ = DwmSetWindowAttribute(
            h,
            DWMWINDOWATTRIBUTE(33),
            &round as *const u32 as *const _,
            4,
        );
        let _ = SetWindowPos(
            h,
            None,
            at.x,
            at.y,
            size.right,
            size.bottom,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_ASYNCWINDOWPOS,
        );
    }
}

/// A dark or light title bar, whatever Windows itself uses.
pub fn set_dark_frame(h: HWND, dark: bool) {
    let value = u32::from(dark);
    // SAFETY: DWMWA_USE_IMMERSIVE_DARK_MODE (20) takes a 4-byte BOOL.
    unsafe {
        let _ = DwmSetWindowAttribute(
            h,
            DWMWINDOWATTRIBUTE(20),
            &value as *const u32 as *const _,
            4,
        );
    }
}

/// Takes Mica or any other system backdrop away from a window.
pub fn no_backdrop(h: HWND) {
    let none = 1u32; // DWMSBT_NONE
    // SAFETY: DWMWA_SYSTEMBACKDROP_TYPE (38) takes a 4-byte value.
    unsafe {
        let _ = DwmSetWindowAttribute(
            h,
            DWMWINDOWATTRIBUTE(38),
            &none as *const u32 as *const _,
            4,
        );
    }
}

/// Hidden by DWM (a suspended UWP app, another virtual desktop).
pub fn is_cloaked(h: HWND) -> bool {
    let mut v = 0u32;
    // SAFETY: 4-byte out value.
    let ok = unsafe { DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut v as *mut u32 as *mut _, 4) };
    ok.is_ok() && v != 0
}

/// Covers its whole monitor without a frame (a game, a video, a slideshow).
pub fn is_fullscreen(h: HWND) -> bool {
    if is_shell(h) {
        return false;
    }
    let (mon, _) = monitor_of(h);
    let r = window_rect(h);
    r.x <= mon.x && r.y <= mon.y && r.right() >= mon.right() && r.bottom() >= mon.bottom() && {
        // SAFETY: plain query.
        let style = unsafe { GetWindowLongPtrW(h, GWL_STYLE) } as u32;
        style & WS_CAPTION.0 != WS_CAPTION.0 || !is_maximized(h)
    }
}

/// (monitor, work area) of the monitor that holds most of a window.
pub fn monitor_of(h: HWND) -> (Rect, Rect) {
    // SAFETY: monitor handle from the system.
    unsafe { monitor_rects(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)) }
}

unsafe fn monitor_rects(m: HMONITOR) -> (Rect, Rect) {
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    // SAFETY: valid monitor handle and sized struct.
    if unsafe { GetMonitorInfoW(m, &mut mi) }.as_bool() {
        (rect(mi.rcMonitor), rect(mi.rcWork))
    } else {
        (Rect::new(0, 0, 1366, 768), Rect::new(0, 0, 1366, 728))
    }
}

/// The whole monitor at a point.
pub fn monitor_at(x: i32, y: i32) -> Rect {
    // SAFETY: monitor handle from the system.
    unsafe { monitor_rects(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST)) }.0
}

/// Dots per inch of the monitor at a point; 96 is 100 %.
pub fn dpi_at(x: i32, y: i32) -> i32 {
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    let (mut dx, mut dy) = (96u32, 96u32);
    // SAFETY: monitor handle from the system, valid out pointers.
    unsafe {
        let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    }
    dx.max(48) as i32
}

/// Lets the mouse through a window of ours that only shows something.
pub fn click_through(h: HWND) {
    use windows::Win32::UI::WindowsAndMessaging::WS_EX_TRANSPARENT;
    // SAFETY: style bits of our own window.
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        let new = ex | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0;
        SetWindowLongPtrW(h, GWL_EXSTYLE, new as isize);
    }
}

/// Work areas of all monitors, left to right.
pub fn monitors() -> Vec<Rect> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the Vec passed below, alive for the call.
        let out = unsafe { &mut *(data.0 as *mut Vec<Rect>) };
        // SAFETY: monitor handle from the enumeration.
        out.push(unsafe { monitor_rects(m) }.1);
        BOOL(1)
    }
    let mut out: Vec<Rect> = Vec::new();
    // SAFETY: the callback only touches `out` during the call.
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut out as *mut _ as isize));
    }
    out.sort_by_key(|r| (r.x, r.y));
    out
}

/// Visible frames of the other top-level windows a dragged window can stick
/// to (visible, not minimized, not cloaked, not tool windows or the shell),
/// in z-order, at most `limit`.
pub fn snap_targets(except: HWND, limit: usize) -> Vec<Rect> {
    struct Ctx {
        except: isize,
        limit: usize,
        out: Vec<Rect>,
    }
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the Ctx passed below, alive for the call.
        let ctx = unsafe { &mut *(data.0 as *mut Ctx) };
        if ctx.out.len() >= ctx.limit {
            return BOOL(0);
        }
        if to_raw(h) == ctx.except || !is_usable(h) || is_cloaked(h) || is_shell(h) {
            return BOOL(1);
        }
        // SAFETY: plain query.
        let ex = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 || ex & WS_EX_NOACTIVATE.0 != 0 {
            return BOOL(1);
        }
        let r = visible_rect(h);
        if r.w > 40 && r.h > 40 && !is_maximized(h) {
            ctx.out.push(r);
        }
        BOOL(1)
    }
    let mut ctx = Ctx {
        except: to_raw(except),
        limit,
        out: Vec::new(),
    };
    // SAFETY: the callback only touches `ctx` during the call.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut ctx as *mut Ctx as isize));
    }
    ctx.out
}

/// Brings a window of ours to the foreground even when Windows' focus rules
/// would only flash its taskbar button (our popups open from a hotkey while
/// another app is active). Uses documented calls only.
pub fn force_foreground(h: HWND) {
    // SAFETY: plain Win32 calls; input is attached and detached in pairs.
    unsafe {
        if GetForegroundWindow() == h {
            return;
        }
        // A key event of ours makes this process "the last to receive
        // input", which is one of the documented conditions that allow
        // SetForegroundWindow. VK 0xE8 is unassigned.
        crate::send::tap_vk(0xE8, 1);
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        // Tied to a thread that does not answer we would wait with it.
        let attached = fg_thread != 0
            && fg_thread != me
            && !is_hung(fg)
            && AttachThreadInput(me, fg_thread, true).as_bool();
        let _ = SetForegroundWindow(h);
        let _ = BringWindowToTop(h);
        let _ = SetFocus(Some(h));
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
    }
}

/// Changes opacity by `delta` percent (clamped to 20..100). Returns it.
pub fn adjust_opacity(h: HWND, delta: i32) -> i32 {
    // SAFETY: style and layered attribute calls on a window we checked.
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let layered = ex as u32 & WS_EX_LAYERED.0 != 0;
        let mut alpha = 255u8;
        if layered {
            let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
            let _ = GetLayeredWindowAttributes(h, None, Some(&mut alpha), Some(&mut flags));
            if flags.0 & LWA_ALPHA.0 == 0 {
                alpha = 255;
            }
        }
        let pct = ((i32::from(alpha) * 100 + 127) / 255 + delta).clamp(20, 100);
        if !layered {
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex | WS_EX_LAYERED.0 as isize);
        }
        let _ = SetLayeredWindowAttributes(
            h,
            windows::Win32::Foundation::COLORREF(0),
            (pct * 255 / 100) as u8,
            LWA_ALPHA,
        );
        pct
    }
}

/// Executable names of the programs that have a visible window, sorted and
/// without duplicates (for "pick an app" menus).
pub fn running_apps() -> Vec<String> {
    unsafe extern "system" fn each(h: HWND, data: LPARAM) -> BOOL {
        // SAFETY: `data` is the Vec passed below, alive for the call.
        let out = unsafe { &mut *(data.0 as *mut Vec<HWND>) };
        // SAFETY: plain queries.
        if unsafe { IsWindowVisible(h) }.as_bool() && !is_cloaked(h) {
            let ex = unsafe { GetWindowLongPtrW(h, GWL_EXSTYLE) } as u32;
            if ex & WS_EX_TOOLWINDOW.0 == 0 {
                out.push(h);
            }
        }
        BOOL(1)
    }
    let mut hwnds: Vec<HWND> = Vec::new();
    // SAFETY: the callback only touches `hwnds` during the call.
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut hwnds as *mut Vec<HWND> as isize));
    }
    let me = std::process::id();
    let mut seen = std::collections::HashSet::new();
    let mut names: Vec<String> = hwnds
        .into_iter()
        .map(pid)
        .filter(|p| *p != me && seen.insert(*p))
        .filter_map(exe_of_pid)
        .filter(|n| {
            !matches!(
                n.as_str(),
                "applicationframehost.exe"
                    | "textinputhost.exe"
                    | "shellexperiencehost.exe"
                    | "startmenuexperiencehost.exe"
                    | "searchhost.exe"
            )
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

/// (pid, executable name) of every process, from a Toolhelp snapshot (no
/// rights needed, unlike opening the processes).
pub fn process_table() -> Vec<(u32, String)> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    // SAFETY: snapshot handle closed below; the entry is sized as required.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(e.szExeFile.len());
            out.push((
                e.th32ProcessID,
                String::from_utf16_lossy(&e.szExeFile[..len]),
            ));
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out
}

/// Full path of a process's executable, when Windows lets us ask.
pub fn process_path(pid: u32) -> Option<String> {
    // SAFETY: handle closed below; buffer sized by `len`.
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; MAX_PATH as usize * 2];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(
            p,
            PROCESS_NAME_WIN32,
            windows::core::PWSTR(buf.as_mut_ptr()),
            &mut len,
        );
        let _ = CloseHandle(p);
        ok.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Lower-case executable names of every process of the session (for
/// spotting tools that do the same job; nothing is opened or read).
pub fn running_processes() -> Vec<String> {
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
        TH32CS_SNAPPROCESS,
    };
    let mut out = Vec::new();
    // SAFETY: snapshot handle closed below; the entry is sized as required.
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return out;
        };
        let mut e = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap, &mut e).is_ok();
        while ok {
            let len = e
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(e.szExeFile.len());
            out.push(String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase());
            ok = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    out.sort();
    out.dedup();
    out
}

/// What a window looked like before it became a ghost, to undo it exactly.
#[derive(Clone, Copy, Debug)]
pub struct Ghost {
    ex_style: isize,
    /// Alpha it had when it was already layered with LWA_ALPHA.
    alpha: Option<u8>,
    topmost: bool,
}

/// Makes a window see-through (`opacity` percent), always on top and
/// transparent to the mouse: clicks reach whatever is behind it.
pub fn ghost(h: HWND, opacity: u8) -> Ghost {
    use windows::Win32::UI::WindowsAndMessaging::WS_EX_TRANSPARENT;
    // SAFETY: style and layered-attribute calls on a window the caller
    // checked (same user, not elevated).
    unsafe {
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let mut alpha = None;
        if ex as u32 & WS_EX_LAYERED.0 != 0 {
            let mut a = 255u8;
            let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
            if GetLayeredWindowAttributes(h, None, Some(&mut a), Some(&mut flags)).is_ok()
                && flags.0 & LWA_ALPHA.0 != 0
            {
                alpha = Some(a);
            }
        }
        let before = Ghost {
            ex_style: ex,
            alpha,
            topmost: ex as u32 & WS_EX_TOPMOST.0 != 0,
        };
        SetWindowLongPtrW(
            h,
            GWL_EXSTYLE,
            ex | (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize,
        );
        let pct = u32::from(opacity.clamp(20, 90));
        let _ = SetLayeredWindowAttributes(
            h,
            windows::Win32::Foundation::COLORREF(0),
            (pct * 255 / 100) as u8,
            LWA_ALPHA,
        );
        set_topmost(h, true);
        before
    }
}

/// Undoes [`ghost`]. Does nothing harmful if the window is gone.
pub fn unghost(h: HWND, g: Ghost) {
    use windows::Win32::UI::WindowsAndMessaging::IsWindow;
    // SAFETY: as in `ghost`; IsWindow guards a window closed meanwhile.
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return;
        }
        // Keep the current topmost bit; SetWindowPos below owns it.
        let now = GetWindowLongPtrW(h, GWL_EXSTYLE);
        let topmost_bit = now & WS_EX_TOPMOST.0 as isize;
        let restored = (g.ex_style & !(WS_EX_TOPMOST.0 as isize)) | topmost_bit;
        SetWindowLongPtrW(h, GWL_EXSTYLE, restored);
        if let Some(a) = g.alpha {
            let _ = SetLayeredWindowAttributes(
                h,
                windows::Win32::Foundation::COLORREF(0),
                a,
                LWA_ALPHA,
            );
        }
        set_topmost(h, g.topmost);
    }
}

/// True while the window exists.
pub fn exists(h: HWND) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::IsWindow;
    // SAFETY: plain query.
    unsafe { IsWindow(Some(h)).as_bool() }
}
