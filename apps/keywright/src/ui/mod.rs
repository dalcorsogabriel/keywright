//! Keywright's windows, built with GPUI + gpui-component (D-008).
//! Popups open on demand and are closed (not hidden) when dismissed, so the
//! idle app holds no UI memory.

pub mod assets;
pub mod backdrop;
pub mod chart;
pub mod clipboard;
pub mod hints;
pub mod menus;
pub mod mixer;
pub mod network;
pub mod osd;
pub mod palette;
pub mod pictures;
pub mod pill;
pub mod ring;
pub mod search;
pub mod settings;
pub mod sheet;
pub mod shelf;
pub mod text;
pub mod theme;
pub mod widgets;

use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;

use crate::win::app::Keywright;
use keywright_core::files;
use keywright_core::place::{self, Place, Places};
use keywright_input_win::winutil;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Popup {
    Settings,
    Palette,
    Clipboard,
    Mixer,
    Search,
    Shelf,
    Pill,
    Osd,
    Sheet,
    Network,
    /// The mouse ring as a popup.
    Ring,
    /// The mouse ring while its button is held; never takes the focus.
    RingHeld,
}

impl Popup {
    /// Launcher-style popups that close on blur and exclude each other.
    pub fn is_transient(self) -> bool {
        matches!(
            self,
            Popup::Palette | Popup::Clipboard | Popup::Mixer | Popup::Search | Popup::Ring
        )
    }
}

/// Popups whose window is being created (GPUI opens windows
/// asynchronously). `true` means it was closed meanwhile: the window is
/// removed as soon as it exists. Without this, two quick requests opened two
/// windows and one was never closed.
#[derive(Default)]
struct Opening(std::collections::HashMap<Popup, bool>);

impl Global for Opening {}

/// The window is still open. Not `h.update(..).is_ok()`: that also fails
/// while the window is busy handling an event (a click inside it), and a
/// window that clicks a button to open or toggle itself then looked closed
/// (a second settings window opened; a toggle opened a twin).
fn alive(h: AnyWindowHandle, cx: &App) -> bool {
    cx.windows().iter().any(|w| w.window_id() == h.window_id())
}

/// Runs `f` on a window once no event handler holds it. GPUI refuses to
/// update a window from inside its own event handlers; deferring makes
/// these calls work from anywhere.
fn later(h: AnyWindowHandle, cx: &mut App, f: impl FnOnce(&mut Window) + 'static) {
    cx.defer(move |cx| {
        let _ = h.update(cx, |_, window, _| f(window));
    });
}

/// Brings an open window forward. Returns false when it is not open.
pub fn focus(p: Popup, cx: &mut App) -> bool {
    let Some(h) = cx.global::<Keywright>().windows.get(&p).copied() else {
        return false;
    };
    if !alive(h, cx) {
        return false;
    }
    later(h, cx, |window| window.activate_window());
    true
}

pub fn is_open(p: Popup, cx: &mut App) -> bool {
    if cx
        .try_global::<Opening>()
        .is_some_and(|o| o.0.get(&p) == Some(&false))
    {
        return true; // on its way
    }
    match cx.global::<Keywright>().windows.get(&p).copied() {
        Some(h) => alive(h, cx),
        None => false,
    }
}

pub fn close(p: Popup, cx: &mut App) {
    if let Some(cancelled) = cx.default_global::<Opening>().0.get_mut(&p) {
        *cancelled = true;
    }
    if let Some(h) = cx.global_mut::<Keywright>().windows.remove(&p) {
        // Deferred: a direct removal from a click inside this window (Paste,
        // Plain text) was refused, and the window stayed on screen with
        // nothing tracking it, so neither Esc nor a click outside closed it.
        later(h, cx, |window| window.remove_window());
    }
    if p.is_transient() || p == Popup::Shelf {
        sync_esc(cx);
    }
}

const TRANSIENT: [Popup; 5] = [
    Popup::Palette,
    Popup::Clipboard,
    Popup::Mixer,
    Popup::Search,
    Popup::Ring,
];

/// Closes every launcher-style popup.
pub fn close_transient(cx: &mut App) {
    for p in TRANSIENT {
        close(p, cx);
    }
    sheet::hide(cx);
}

/// Tells the input thread which of our windows Esc should close when they
/// don't have the keyboard focus.
pub fn sync_esc(cx: &mut App) {
    // Deferred so windows busy with the current event can be asked too.
    cx.defer(sync_esc_now);
}

fn sync_esc_now(cx: &mut App) {
    let raw = |p: Popup, cx: &mut App| -> Option<isize> {
        let h = cx.global::<Keywright>().windows.get(&p).copied()?;
        h.update(cx, |_, window, _| hwnd_of(window)).ok().flatten()
    };
    let popups: Vec<isize> = TRANSIENT.iter().filter_map(|p| raw(*p, cx)).collect();
    let shelf = raw(Popup::Shelf, cx);
    cx.global::<Keywright>()
        .send(keywright_input_win::Request::EscTargets { popups, shelf });
}

/// The Win32 handle of a GPUI window.
pub fn hwnd_of(window: &Window) -> Option<isize> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    match HasWindowHandle::window_handle(window).ok()?.as_raw() {
        RawWindowHandle::Win32(h) => Some(h.hwnd.get()),
        _ => None,
    }
}

/// Nobody can see this window: it is minimized, or on another desktop.
pub fn out_of_sight(hwnd: isize) -> bool {
    let h = winutil::from_raw(hwnd);
    winutil::is_minimized(h) || winutil::is_cloaked(h)
}

/// The frame Windows draws, and Mica, follow the mode chosen here.
pub fn paint_frames(cx: &mut App) {
    // Later: the window that caused the change is busy right now.
    cx.defer(|cx| {
        let dark = gpui_kit::component::ActiveTheme::theme(cx).is_dark();
        for p in [Popup::Settings, Popup::Network, Popup::Shelf] {
            let window = cx.global::<Keywright>().windows.get(&p).copied();
            if let Some(w) = window {
                let _ = w.update(cx, |_, window, _| {
                    if let Some(h) = hwnd_of(window) {
                        winutil::set_dark_frame(
                            windows::Win32::Foundation::HWND(h as *mut _),
                            dark,
                        );
                    }
                });
            }
        }
    });
}

/// Brings one of our windows to the front with the keyboard focus, from the
/// shell worker (Windows only lets a process take the focus in some cases,
/// and the calls involved must not run on the UI thread).
pub fn force_focus(window: &Window) {
    if let Some(h) = hwnd_of(window) {
        crate::win::shell::run(move || {
            keywright_input_win::winutil::force_foreground(keywright_input_win::winutil::from_raw(
                h,
            ));
        });
    }
}

/// Opens a window, or closes it when it is already open (toggle).
pub fn toggle<V: Render>(
    p: Popup,
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) {
    if is_open(p, cx) {
        close(p, cx);
        return;
    }
    show(p, options, cx, build);
}

/// Opens a window, or focuses it when it is already open.
pub fn show<V: Render>(
    p: Popup,
    options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) {
    if focus(p, cx) {
        if let Some(h) = cx.global::<Keywright>().windows.get(&p).copied() {
            later(h, cx, |window| force_focus(window));
        }
        return;
    }
    if let Some(cancelled) = cx.default_global::<Opening>().0.get_mut(&p) {
        *cancelled = false; // already coming: just keep it
        return;
    }
    let wants_focus = options.focus;
    // Transient popups are exclusive: opening one dismisses the others.
    if p.is_transient() {
        for other in TRANSIENT {
            if other != p {
                close(other, cx);
            }
        }
    }
    cx.default_global::<Opening>().0.insert(p, false);
    let task = open_root(p, options, cx, build);
    cx.spawn(async move |cx| {
        let result = task.await;
        let cancelled = cx.update(|cx| cx.default_global::<Opening>().0.remove(&p) == Some(true));
        if let Ok(handle) = result {
            let handle: AnyWindowHandle = handle.into();
            cx.update(|cx| {
                if cancelled {
                    let _ = handle.update(cx, |_, window, _| window.remove_window());
                    return;
                }
                cx.global_mut::<Keywright>().windows.insert(p, handle);
                if backdrop::Kind::of(p) == backdrop::Kind::Window {
                    paint_frames(cx);
                }
                if wants_focus {
                    let _ = handle.update(cx, |_, window, _| force_focus(window));
                }
                let kind = backdrop::Kind::of(p);
                if kind != backdrop::Kind::Window {
                    let round = kind == backdrop::Kind::Popup;
                    let _ = handle.update(cx, |_, window, _| {
                        if let Some(h) = hwnd_of(window) {
                            crate::win::shell::run(move || {
                                winutil::borderless(winutil::from_raw(h), round);
                            });
                        }
                    });
                }
                if p.is_transient() || p == Popup::Shelf {
                    sync_esc(cx);
                }
            });
        }
    })
    .detach();
}

/// The places of our windows, read from the file at the first use.
#[derive(Default)]
struct Seats {
    places: Places,
    path: std::path::PathBuf,
    /// Counts the changes, so only the last of many is written.
    turn: u64,
}

impl Global for Seats {}

/// The windows that come back where they were.
fn seat(p: Popup) -> Option<&'static str> {
    match p {
        Popup::Settings => Some("settings"),
        Popup::Network => Some("network"),
        _ => None,
    }
}

fn seats(cx: &mut App) -> &mut Seats {
    if !cx.has_global::<Seats>() {
        let path = cx.global::<Keywright>().dirs.data.join(place::FILE);
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        cx.set_global(Seats {
            places: Places::from_toml(&text),
            path,
            turn: 0,
        });
    }
    cx.global_mut::<Seats>()
}

/// Puts a new window where it was the last time, when that screen is still
/// there.
fn take_seat(p: Popup, options: &mut WindowOptions, cx: &mut App) {
    let Some(old) = seat(p).and_then(|id| seats(cx).places.windows.get(id).cloned()) else {
        return;
    };
    let screen = cx
        .displays()
        .into_iter()
        .find(|d| d.uuid().is_ok_and(|u| u.to_string() == old.screen));
    let Some(screen) = screen else { return };
    let room = screen.visible_bounds();
    let least = options.window_min_size.unwrap_or_default();
    let f = |v: Pixels| f32::from(v);
    let Some(new) = old.fitted(
        (
            f(room.origin.x),
            f(room.origin.y),
            f(room.size.width),
            f(room.size.height),
        ),
        (f(least.width), f(least.height)),
    ) else {
        return;
    };
    let bounds = Bounds::new(point(px(new.x), px(new.y)), size(px(new.w), px(new.h)));
    options.display_id = Some(screen.id());
    options.window_bounds = Some(if new.maximized {
        WindowBounds::Maximized(bounds)
    } else {
        WindowBounds::Windowed(bounds)
    });
}

/// A window was moved, resized or maximized: remembers it, and writes it
/// down once it stands still.
fn keep_seat(id: &'static str, window: &Window, cx: &mut App) {
    let (b, maximized) = match window.window_bounds() {
        WindowBounds::Windowed(b) => (b, false),
        WindowBounds::Maximized(b) => (b, true),
        WindowBounds::Fullscreen(_) => return,
    };
    let screen = window.display(cx).and_then(|d| d.uuid().ok());
    let Some(screen) = screen else { return };
    let new = Place {
        x: b.origin.x.into(),
        y: b.origin.y.into(),
        w: b.size.width.into(),
        h: b.size.height.into(),
        maximized,
        screen: screen.to_string(),
    };
    let s = seats(cx);
    if s.places.windows.get(id) == Some(&new) {
        return;
    }
    s.places.windows.insert(id.into(), new);
    s.turn += 1;
    let turn = s.turn;
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(std::time::Duration::from_secs(1))
            .await;
        cx.update(|cx| {
            let s = seats(cx);
            if s.turn == turn {
                let _ = files::write(&s.path, s.places.to_toml().as_bytes());
            }
        });
    })
    .detach();
}

/// Opens a window on its [`backdrop`], which paints the background the root
/// normally paints (also behind rounded shapes, as white corners).
fn open_root<V: Render>(
    p: Popup,
    mut options: WindowOptions,
    cx: &mut App,
    build: impl FnOnce(&mut Window, &mut App) -> Entity<V> + 'static,
) -> Task<Result<WindowHandle<base::Root>>> {
    take_seat(p, &mut options, cx);
    cx.open_window(options, move |window, cx| {
        let view = build(window, cx).into();
        let kind = backdrop::Kind::of(p);
        let view = cx.new(|cx| {
            if let Some(id) = seat(p) {
                cx.observe_window_bounds(window, move |_, window, cx| keep_seat(id, window, cx))
                    .detach();
            }
            backdrop::Backdrop::new(kind, view, cx)
        });
        cx.new(|cx| base::Root::new(view, window, cx).bg(transparent_black()))
    })
}

/// The material changed: what Windows shows behind every open window follows.
pub fn change_material(cx: &mut App) {
    cx.defer(|cx| {
        let new = theme::behind(cx);
        let windows: Vec<(Popup, AnyWindowHandle)> = cx
            .global::<Keywright>()
            .windows
            .iter()
            .filter(|(p, _)| backdrop::Kind::of(**p) != backdrop::Kind::Bare)
            .map(|(p, w)| (*p, *w))
            .collect();
        for (_, w) in windows {
            let _ = w.update(cx, |_, window, _| {
                if let Some(h) = hwnd_of(window) {
                    winutil::no_backdrop(winutil::from_raw(h));
                }
                // Glass and Mica are set in two different ways, and one does
                // not undo the other.
                window.set_background_appearance(WindowBackgroundAppearance::Opaque);
                window.set_background_appearance(new);
            });
        }
    });
}

/// Options of a window that draws its own [`title_bar`].
pub fn own_title_bar(title: impl Into<SharedString>) -> TitlebarOptions {
    TitlebarOptions {
        title: Some(title.into()),
        ..gpui_kit::component::TitleBar::title_bar_options()
    }
}

/// The logo and a name on the glass, with the buttons of the window.
pub fn title_bar(name: impl Into<SharedString>, _: &App) -> gpui_kit::component::TitleBar {
    gpui_kit::component::TitleBar::new()
        .bg(transparent_black())
        .border_color(transparent_black())
        .child(
            h_flex()
                .gap_2()
                .items_center()
                .child(widgets::logo(18.))
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(name.into()),
                ),
        )
}

/// Where a popup should open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Anchor {
    /// Upper third of the primary screen, like the system launchers.
    Center,
    /// Next to the mouse pointer.
    Mouse,
    /// Next to the text cursor of the active app (falls back to the mouse).
    Caret,
}

impl Anchor {
    pub fn from_setting(s: &str) -> Anchor {
        match s {
            "mouse" => Anchor::Mouse,
            "caret" => Anchor::Caret,
            _ => Anchor::Center,
        }
    }
}

/// A screen point (physical pixels) and its monitor's work area and scale.
fn anchor_point(anchor: Anchor) -> Option<(f32, f32, f32, keywright_core::zones::Rect)> {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        ClientToScreen, MONITOR_DEFAULTTONEAREST, MonitorFromPoint,
    };
    use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
    use windows::Win32::UI::WindowsAndMessaging::{GUITHREADINFO, GetCursorPos, GetGUIThreadInfo};
    let mut pt = POINT::default();
    // SAFETY: plain Win32 queries with local out-parameters.
    unsafe {
        let mut got = false;
        if anchor == Anchor::Caret {
            let mut gti = GUITHREADINFO {
                cbSize: std::mem::size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(0, &mut gti).is_ok() && !gti.hwndCaret.0.is_null() {
                pt = POINT {
                    x: gti.rcCaret.left,
                    y: gti.rcCaret.bottom,
                };
                got = ClientToScreen(gti.hwndCaret, &mut pt).as_bool();
            }
        }
        if !got && GetCursorPos(&mut pt).is_err() {
            return None;
        }
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let (mut dx, mut dy) = (96u32, 96u32);
        let _ = GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let work = keywright_input_win::winutil::work_area_at(pt.x, pt.y);
        Some((pt.x as f32, pt.y as f32, dx as f32 / 96.0, work))
    }
}

/// Like [`popup_options`], placed at the mouse or the text cursor.
pub fn popup_options_at(w: f32, h: f32, anchor: Anchor, cx: &App) -> WindowOptions {
    let mut o = popup_options(w, h, cx);
    if anchor == Anchor::Center {
        return o;
    }
    let (w, h) = match &o.window_bounds {
        Some(b) => (
            b.get_bounds().size.width.into(),
            b.get_bounds().size.height.into(),
        ),
        None => (w, h),
    };
    if let Some((x, y, scale, work)) = anchor_point(anchor) {
        let s = scale.max(0.5);
        // Logical pixels; keep the whole popup on the monitor.
        let (wx, wy) = (work.x as f32 / s, work.y as f32 / s);
        let (ww, wh) = (work.w as f32 / s, work.h as f32 / s);
        let mut left = x / s + 4.0;
        let mut top = y / s + 8.0;
        if left + w > wx + ww {
            left = (wx + ww - w).max(wx);
        }
        if top + h > wy + wh {
            top = (y / s - h - 12.0).max(wy);
        }
        o.window_bounds = Some(WindowBounds::Windowed(Bounds {
            origin: point(px(left), px(top)),
            size: size(px(w), px(h)),
        }));
    }
    o
}

/// Options for a transient popup: borderless, acrylic, above other windows,
/// in the upper third of the screen like the system's own launchers.
pub fn popup_options(w: f32, h: f32, cx: &App) -> WindowOptions {
    // A small screen with a large scale has less room than the popup wants.
    let room = cx.primary_display().map(|d| d.bounds().size);
    let (w, h) = room.map_or((px(w), px(h)), |r| {
        (px(w).min(r.width - px(16.)), px(h).min(r.height - px(64.)))
    });
    let size = size(w, h);
    let mut bounds = Bounds::centered(None, size, cx);
    if let Some(d) = cx.primary_display() {
        let db = d.bounds();
        let top = db.origin.y + (db.size.height - size.height) * 0.28;
        bounds.origin.y = top.max(db.origin.y);
    }
    WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: None,
        focus: true,
        show: true,
        kind: WindowKind::PopUp,
        is_movable: false,
        is_resizable: false,
        is_minimizable: false,
        window_background: match theme::behind(cx) {
            WindowBackgroundAppearance::Opaque => WindowBackgroundAppearance::Opaque,
            _ => WindowBackgroundAppearance::Blurred,
        },
        ..WindowOptions::default()
    }
}

/// Closes a popup when it loses focus (clicking elsewhere dismisses it).
pub fn close_on_blur<T: 'static>(p: Popup, window: &mut Window, cx: &mut Context<T>) {
    cx.observe_window_activation(window, move |_, window, cx| {
        if !window.is_window_active() {
            cx.defer(move |cx| close(p, cx));
        }
    })
    .detach();
}

/// Navigation keys a popup handles before its text field sees them.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Nav {
    Up,
    Down,
    Enter {
        ctrl: bool,
        shift: bool,
    },
    Tab {
        shift: bool,
    },
    Escape,
    Delete,
    /// Ctrl + a letter.
    Ctrl(char),
    /// A digit without modifiers (typed text for popups with a field).
    Digit(usize),
}

pub trait Navigable: Sized + 'static {
    /// Returns true when the key was used.
    fn nav(&mut self, nav: Nav, window: &mut Window, cx: &mut Context<Self>) -> bool;
}

/// Routes navigation keys pressed in this view's window to [`Navigable::nav`].
/// Keep the returned subscription in the view.
pub fn intercept<T: Navigable>(window: &mut Window, cx: &mut Context<T>) -> Subscription {
    let me = window.window_handle();
    let view = cx.weak_entity();
    cx.intercept_keystrokes(move |ev, window, cx| {
        if window.window_handle() != me {
            return;
        }
        let k = &ev.keystroke;
        let ctrl = k.modifiers.control;
        let shift = k.modifiers.shift;
        let nav = match k.key.as_str() {
            "up" => Some(Nav::Up),
            "down" => Some(Nav::Down),
            "enter" => Some(Nav::Enter { ctrl, shift }),
            "tab" => Some(Nav::Tab { shift }),
            "escape" => Some(Nav::Escape),
            "delete" => Some(Nav::Delete),
            s if ctrl && !k.modifiers.alt && s.chars().count() == 1 => {
                s.chars().next().map(Nav::Ctrl)
            }
            s if !ctrl && !k.modifiers.alt && s.len() == 1 => s.parse().ok().map(Nav::Digit),
            _ => None,
        };
        let Some(nav) = nav else { return };
        if view
            .update(cx, |v, cx| v.nav(nav, window, cx))
            .unwrap_or(false)
        {
            cx.stop_propagation();
        }
    })
}

/// Moves a selection index inside `0..len`.
pub fn step(sel: usize, len: usize, down: bool) -> usize {
    if len == 0 {
        0
    } else if down {
        (sel + 1).min(len - 1)
    } else {
        sel.saturating_sub(1)
    }
}

/// Common popup frame: a thin light edge around header, body and footer. The
/// surface itself is painted by the [`backdrop`].
pub fn frame(cx: &App) -> Div {
    use gpui_kit::component::ActiveTheme as _;
    let l = theme::look(cx);
    let round = px(8.); // as Windows rounds the window
    v_flex()
        .relative()
        .size_full()
        .text_color(cx.theme().foreground)
        .border_1()
        .border_color(l.edge())
        .rounded(round)
        .overflow_hidden()
        .child(backdrop::shine(round, cx))
}

/// The top of a popup you type in: its icon and the field.
pub fn search_bar(
    icon: assets::Lucide,
    hue: theme::Hue,
    input: &Entity<gpui_kit::component::input::InputState>,
    cx: &App,
) -> Div {
    use gpui_kit::component::ActiveTheme as _;
    h_flex()
        .px_3()
        .py_2p5()
        .gap_2()
        .items_center()
        .border_b_1()
        .border_color(cx.theme().border)
        .child(widgets::chip(icon, hue, 28.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(gpui_kit::component::input::Input::new(input).appearance(false)),
        )
}

pub fn hint(text: &str, cx: &App) -> Div {
    use gpui_kit::component::ActiveTheme as _;
    let t = cx.theme();
    h_flex()
        .w_full()
        .px_3()
        .py_1p5()
        .border_t_1()
        .border_color(t.border)
        .text_xs()
        .text_color(t.muted_foreground)
        .child(text.to_string())
}
