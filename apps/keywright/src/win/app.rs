//! The running app. GPUI owns the UI thread and its message loop; the
//! hidden window, the input thread, the workers, the local API and the file
//! watcher feed one channel that a GPUI task drains with `&mut App`. All
//! state lives in the [`Keywright`] global. Nothing here runs inside the
//! input hooks, and nothing here may block or pump messages (D-023): shell
//! calls, clipboard access and bringing windows forward run on workers.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use futures::StreamExt;
use futures::channel::mpsc::{UnboundedSender, unbounded};
use gpui_kit::*;
use keywright_core::actions;
use keywright_core::clip::{Content, History, Why};
use keywright_core::files;
use keywright_core::i18n::{self, Lang, Strings, strings};
use keywright_core::ipc::{Response, Status, code, method};
use keywright_core::keyboard::{self, Chord};
use keywright_core::log::Log;
use keywright_core::look::{self, LookCfg};
use keywright_core::macros::{Library, Macro};
use keywright_core::net::FetchError;
use keywright_core::paths::Dirs;
use keywright_core::queue::PasteQueue;
use keywright_core::settings::{self, Launcher, Settings, Shortcut};
use keywright_core::snippets::{self, Snippet, SnippetFile};
use keywright_core::update::UpdateError;
use keywright_core::usage::{Usage, Via};
use keywright_core::zones::{self, Dir};
use keywright_input::Keymap;
use keywright_input::config::DEFAULT_KEYS_TOML;
use keywright_input::engine::PAUSE_COMMAND;
use keywright_input_win::{
    ExpansionOptions, InputThread, Notice, Request, RingOptions, WindowOptions, winutil,
};
use serde_json::{Value, json};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HANDLE, HWND};
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::Win32::System::Power::{
    ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED, SetThreadExecutionState,
};
use windows::Win32::System::Threading::CreateMutexW;
use windows::core::HSTRING;

use super::everything::Hit;
use super::hotkeys::Hotkeys;
use super::launch::{self, AppEntry};
use super::pipe::{self, Call};
use super::store::{self, Store};
use super::tray::{Balloon, MenuItem, Tray};
use super::{
    audio, autostart, clip, crash, everything, hidden, net, power, setup, shell, system, tasks,
    watching,
};
use crate::ui::{self, Popup, text::Text};

const RELOAD_DEBOUNCE: Duration = Duration::from_millis(150);
const SAVE_DEBOUNCE: Duration = Duration::from_millis(800);
/// Reopened within this time, a window finds its memory still there.
const GIVE_BACK_AFTER: Duration = Duration::from_secs(5);
const LATENCY_REPORT: Duration = Duration::from_secs(5 * 60);
const HOUSEKEEPING: Duration = Duration::from_secs(60 * 60);
const APPS_MAX_AGE: Duration = Duration::from_secs(10 * 60);

/// Everything that reaches the app task.
pub enum Event {
    Notice(Notice),
    Call(Call),
    FileChanged(Cfg),
    Action(String),
    ClipboardChanged,
    Clipboard(clip::Read),
    ClipboardWritten(bool),
    SearchResults(Vec<Hit>),
    Hotkey(i32),
    Apps(Vec<AppEntry>),
    ShellFailed(String),
    /// A short message for the on-screen display.
    Toast(String),
    /// A text command found no selected text.
    NothingSelected,
    /// The copy is on the clipboard, but its window is not in front.
    NotPasted,
    Resumed,
    TaskbarCreated,
    /// Windows changed between light and dark, or its accent colour.
    LookChanged,
    /// Result of an update check; `manual` when the user asked for it.
    UpdateChecked {
        result: Result<Option<keywright_core::update::Release>, UpdateError>,
        manual: bool,
    },
    /// The new exe is in place and started (Ok), or why not.
    UpdateInstalled(keywright_core::update::Release, Result<(), UpdateError>),
    /// Answer of the public IP lookup.
    PublicIp(Result<String, FetchError>),
    /// The exe installed itself and started the installed copy.
    Installed(Result<(), String>),
    /// Something started from [`tasks`] finished.
    Task(tasks::Done),
}

/// The public address, fetched only when the user asks (D-035).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum PublicIp {
    #[default]
    Unknown,
    Loading,
    Known(String),
    Failed(String),
}

/// Where the update check stands.
#[derive(Clone, Debug, Default)]
pub enum UpdateState {
    #[default]
    Idle,
    Checking,
    UpToDate,
    Available(keywright_core::update::Release),
    Installing,
    /// The check did not work, and why.
    Failed(String),
    /// The new version is there but could not be put in place.
    NotInstalled(keywright_core::update::Release, String),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Cfg {
    Keys,
    Settings,
    Snippets,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Saved {
    History,
    Macros,
    Shelf,
    Desks,
    Usage,
    /// The copies of settings.toml and snippets.toml that make sense.
    Good,
}

/// Kind of a copy, and the app it came from.
type Kept = (&'static str, Option<String>);
type CaptureCallback = Box<dyn FnOnce(Option<String>, &mut App)>;

pub struct Keywright {
    pub dirs: Dirs,
    pub log: Log,
    pub lang: Lang,
    pub t: &'static Text,
    tray_text: &'static Strings,
    pub settings: Settings,
    settings_written: Option<String>,
    snippets_written: Option<String>,
    keys_path: PathBuf,
    keys_explicit: bool,
    /// Files with a mistake in them (what runs is not what they say).
    config_problems: Vec<(Cfg, String)>,
    pub snippets: Vec<Snippet>,
    input: Option<InputThread>,
    pub paused: bool,
    pub recording: bool,
    pub playing: bool,
    pub(super) tray: Tray,
    pub hwnd: HWND,
    pub store: Store,
    pub history: History,
    pub macros: Library,
    pub last_macro: Option<String>,
    pub shelf: Vec<String>,
    pub search_results: Vec<Hit>,
    pub everything_running: bool,
    /// Window that had focus before a popup opened.
    pub prev_foreground: Option<isize>,
    pub windows: HashMap<Popup, AnyWindowHandle>,
    generation: HashMap<String, u64>,
    denied_shown: HashSet<String>,
    _watcher: Option<notify::RecommendedWatcher>,
    pub events: UnboundedSender<Event>,
    pub(super) clip: clip::Worker,
    hotkeys: Hotkeys,
    /// Shortcuts that could not be set up, for the Keyboard page.
    pub keyboard_problems: Vec<String>,
    pub apps: Vec<AppEntry>,
    apps_loaded: Option<Instant>,
    /// (unix time, what happened) of the last clipboard change.
    /// When the clipboard changed last, and what was kept (kind, app).
    pub last_capture: Option<(u64, Result<Kept, Why>)>,
    pub capture_paused: bool,
    capture_cb: Option<CaptureCallback>,
    pub focused_app: Option<String>,
    pub awake: bool,
    pub crashed_before: bool,
    /// `shut_down` already ran.
    stopped: bool,
    /// Settings page to show when the window opens.
    pub settings_page: Option<String>,
    /// What to look for on its Shortcuts page.
    pub settings_filter: Option<String>,
    /// Words the settings window should search for.
    pub settings_find: Option<String>,
    /// The look and the mode to go back to after a change of style.
    pub before_import: Option<Before>,
    pub look_before: Option<(LookCfg, String)>,
    pub update: UpdateState,
    pub public_ip: PublicIp,
    /// Windows made see-through and click-through, with how to undo it.
    pub ghosts: Vec<(isize, winutil::Ghost)>,
    /// Programs on a call (using the mic) and the sounds lowered for it.
    in_call: Option<InCall>,
    /// Copy the public IP to the clipboard when the lookup answers.
    copy_public_ip: bool,
    /// Paste in sequence, with the pictures of queued images by blob id.
    pub queue: PasteQueue,
    pub(super) queue_images: HashMap<String, Vec<u8>>,
    pub desks: keywright_core::desks::Desks,
    pub restoring: bool,
    pub usage: Usage,
    pub check: tasks::Check,
    /// What the network window should show next.
    pub network_goto: Option<ui::network::Goto>,
    /// The user's servers being watched.
    pub watch: watching::Watching,
    pub dns_busy: bool,
    /// Grows when the network settings changed under an open page.
    pub net_generation: u64,
    /// Slice under the pointer while the ring button is held.
    pub ring_hover: Option<usize>,
    /// Languages Windows can read from the screen, once asked.
    pub ocr_languages: Option<Vec<(String, String)>>,
    pub image_reader: tasks::ImageReader,
}

impl Global for Keywright {}

impl Keywright {
    /// What is wrong with a file the user edits, if anything is.
    pub fn config_error(&self) -> Option<&str> {
        self.config_problems.first().map(|(_, e)| e.as_str())
    }

    fn solved(&mut self, which: Cfg) {
        self.config_problems.retain(|(c, _)| *c != which);
    }

    pub fn send(&self, r: Request) {
        if let Some(i) = &self.input {
            i.send(r);
        }
    }

    pub fn input_running(&self) -> bool {
        self.input.is_some()
    }

    pub fn settings_path(&self) -> PathBuf {
        self.dirs.config.join(settings::FILE)
    }

    pub fn snippets_path(&self) -> PathBuf {
        self.dirs.config.join(snippets::FILE)
    }

    pub fn keys_path(&self) -> &Path {
        &self.keys_path
    }

    fn keys_label(&self) -> String {
        if self.settings.keyboard.advanced_file && (self.keys_explicit || self.keys_path.exists()) {
            self.keys_path.display().to_string()
        } else {
            "settings (in-app)".into()
        }
    }

    fn bump(&mut self, key: &str) -> u64 {
        let g = self.generation.entry(key.to_string()).or_insert(0);
        *g += 1;
        *g
    }

    fn current(&self, key: &str) -> u64 {
        self.generation.get(key).copied().unwrap_or(0)
    }

    pub fn balloon_info(&self, title: &str, body: &str) {
        self.tray.balloon(Balloon::Info, title, body);
    }

    pub fn pt(&self) -> bool {
        self.lang == Lang::Pt
    }

    /// Picks the English or Portuguese text.
    pub fn tr(&self, en: &'static str, pt: &'static str) -> &'static str {
        if self.lang == Lang::Pt { pt } else { en }
    }

    /// Readable name of an action id (including `launch:` and macros).
    pub fn action_label(&self, id: &str) -> String {
        actions::label(id, self.lang, |l| {
            self.settings
                .launchers
                .iter()
                .find(|x| x.id == l)
                .map(|x| x.name.clone())
        })
    }

    /// The keys of the first shortcut bound to an action, for display.
    pub fn keys_label_for(&self, action: &str) -> Option<String> {
        let sc = self
            .settings
            .shortcuts
            .iter()
            .find(|s| s.action == action)?;
        let label = Chord::parse(&sc.keys).ok()?.label();
        Some(if sc.app.is_empty() {
            label
        } else {
            format!("{label} · {}", sc.app)
        })
    }
}

fn ring_options(s: &Settings) -> RingOptions {
    use keywright_core::macros::Button;
    // SAFETY: plain query.
    let dpi = unsafe { windows::Win32::UI::HiDpi::GetDpiForSystem() } as i32;
    RingOptions {
        button: match s.ring.button.as_str() {
            "middle" => Some(Button::Middle),
            "x1" => Some(Button::X1),
            "x2" => Some(Button::X2),
            _ => None,
        },
        hold_ms: s.ring.hold_ms,
        items: s.ring.items.len(),
        dead_zone: 28 * dpi / 96,
    }
}

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Name of the mutex the running app holds.
pub fn mutex_name(sid: &str) -> String {
    format!("Local\\Keywright-{sid}")
}

/// The language chosen in the settings, for messages outside the app.
pub fn language(dirs: &Dirs) -> Lang {
    pick_lang(
        &load_settings(&dirs.config.join(settings::FILE))
            .0
            .general
            .language,
    )
}

pub fn run(keys: Option<PathBuf>, background: bool, open: Option<String>) -> ExitCode {
    let Some(dirs) = Dirs::from_env() else {
        return ExitCode::FAILURE;
    };
    // After an update: let the old process quit first (it holds the
    // single-instance mutex), and remove the copy it left.
    super::update::after_restart();
    let sid = pipe::user_sid().unwrap_or_else(|_| "unknown".into());

    // Single instance (D-011): a second launch asks the first to show itself.
    let mutex_name = HSTRING::from(mutex_name(&sid));
    // SAFETY: named mutex; the handle is kept for the life of the process.
    let mutex: HANDLE = unsafe { CreateMutexW(None, false, &mutex_name) }.unwrap_or_default();
    // SAFETY: reads the thread's last error, set by CreateMutexW.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        if let Some(action) = open {
            let _ = pipe::call(&sid, method::RUN_ACTION, json!({ "name": action }));
        } else if !background {
            let _ = pipe::call(&sid, method::SHOW, Value::Null);
        }
        return ExitCode::SUCCESS;
    }
    let _keep = mutex;
    let last_run = crash::install(&dirs.data);
    let notes = [autostart::repair(), setup::refresh()];
    super::dragout::clean_temp();
    migrate_from_tramela(&dirs);

    application()
        .with_assets(ui::assets::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            init(cx);
            start(cx, dirs, sid, keys, last_run, background || open.is_some());
            if let Some(action) = &open {
                run_reported(action, Via::Menu, cx);
            }
            for note in notes.iter().flatten() {
                cx.global_mut::<Keywright>().log.line(note);
            }
        });
    ExitCode::SUCCESS
}

/// The app was called Tramela before 0.2. Copies its configuration and
/// encrypted data (same Windows user, so the DPAPI key still opens) the
/// first time Keywright starts. Nothing is deleted.
fn migrate_from_tramela(dirs: &Dirs) {
    if dirs.portable {
        return;
    }
    let pairs = [
        (
            dirs.config.parent().map(|p| p.join("Tramela")),
            &dirs.config,
        ),
        (dirs.data.parent().map(|p| p.join("Tramela")), &dirs.data),
    ];
    for (old, new) in pairs {
        let Some(old) = old else { continue };
        if !old.is_dir() || new.join(settings::FILE).exists() || new.join(store::KEY).exists() {
            continue;
        }
        let _ = std::fs::create_dir_all(new);
        let Ok(rd) = std::fs::read_dir(&old) else {
            continue;
        };
        for e in rd.flatten() {
            let p = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if p.is_file() && !name.ends_with(".log") && !new.join(&name).exists() {
                let _ = std::fs::copy(&p, new.join(&name));
            }
        }
    }
}

fn system_lang() -> Lang {
    // SAFETY: no arguments.
    if unsafe { GetUserDefaultUILanguage() } & 0x3ff == 0x16 {
        Lang::Pt
    } else {
        Lang::En
    }
}

fn pick_lang(setting: &str) -> Lang {
    match setting {
        "pt" => Lang::Pt,
        "en" => Lang::En,
        _ => system_lang(),
    }
}

/// The settings, or what stands in for them, and what is wrong with the file.
fn load_settings(path: &Path) -> (Settings, Option<String>) {
    let c = files::read_checked(path, Settings::from_toml);
    (c.value.unwrap_or_default(), c.problem)
}

fn load_snippets(path: &Path) -> (Vec<Snippet>, Option<String>) {
    let c = files::read_checked(path, SnippetFile::from_toml);
    let list = match (c.value, &c.problem) {
        (Some(f), _) => f.snippets,
        (None, None) => SnippetFile::from_toml(snippets::DEFAULT_SNIPPETS_TOML)
            .map(|f| f.snippets)
            .unwrap_or_default(),
        (None, Some(_)) => Vec::new(),
    };
    (list, c.problem)
}

pub fn window_options(s: &Settings) -> WindowOptions {
    let w = &s.windows;
    WindowOptions {
        enabled: w.enabled,
        use_alt: w.modifier.contains("alt"),
        use_win: w.modifier.contains("win"),
        click_through: w.click_through,
        edge_snap: w.edge_snap,
        snap_distance: w.snap_distance as i32,
        magnet: w.magnet,
        magnet_windows: w.magnet_windows,
        magnet_distance: w.magnet_distance as i32,
        zones: w.zones.clone(),
        zone_gap: w.zone_gap as i32,
        transparency_step: w.transparency_step,
        middle_action: w.middle_action.clone(),
        wheel_action: w.wheel_action.clone(),
        double_click_maximize: w.double_click_maximize,
        skip_fullscreen: w.skip_fullscreen,
        topmost_border: w.topmost_border,
        exclude: w.exclude.clone(),
        accent: ui::theme::accent_rgb(),
    }
}

fn expansion_options(s: &Settings, snippets: &[Snippet]) -> ExpansionOptions {
    let e = &s.expansion;
    ExpansionOptions {
        enabled: e.enabled,
        snippets: snippets.to_vec(),
        ignore_apps: e.ignore_apps.clone(),
        undo_with_backspace: e.undo_with_backspace,
        date_format: e.date_format.clone(),
    }
}

fn clip_limits(s: &Settings) -> clip::Limits {
    let c = &s.clipboard;
    clip::Limits {
        images: c.images,
        files: c.files,
        rich_text: c.rich_text,
        skip_sensitive: c.skip_sensitive,
        max_image_bytes: c.max_image_mb as usize * 1024 * 1024,
        ignore_apps: c.ignore_apps.clone(),
    }
}

/// The keymap and the Windows-registered shortcuts for the settings, plus
/// the problems found on the way.
fn keyboard_profile(st: &Keywright) -> (Option<Keymap>, Vec<(Chord, String)>, Vec<String>) {
    let kb = &st.settings.keyboard;
    if kb.advanced_file {
        if !st.keys_explicit && !st.keys_path.exists() {
            return (Some(Keymap::default_keymap()), Vec::new(), Vec::new());
        }
        // A broken file keeps the keymap that is running (D-009).
        return match crate::load_keys(&st.keys_path) {
            Ok(km) => (Some(km), Vec::new(), Vec::new()),
            Err(e) => (None, Vec::new(), vec![e]),
        };
    }
    let c = keyboard::compile(kb, &st.settings.shortcuts);
    (Some(c.keymap), c.global, c.problems)
}

fn start(
    cx: &mut App,
    dirs: Dirs,
    sid: String,
    keys: Option<PathBuf>,
    last_run: crash::LastRun,
    background: bool,
) {
    audio::init_com();
    let mut log = Log::open(&dirs.log_file());
    log.line(&format!(
        "start: Keywright {}{}",
        keywright_core::VERSION,
        if dirs.portable { " (portable)" } else { "" }
    ));
    let crashed_before = last_run == crash::LastRun::Crashed;
    match last_run {
        crash::LastRun::Clean => {}
        crash::LastRun::Cut => log.line("the previous run was cut short (power loss or killed)"),
        crash::LastRun::Crashed => log.line("the previous run crashed; see crash-report.txt"),
    }
    for name in [settings::FILE, snippets::FILE] {
        if files::mend(&dirs.config.join(name)) {
            log.line(&format!("{name} was empty: the last good one is back"));
        }
    }
    let (mut settings, settings_error) = load_settings(&dirs.config.join(settings::FILE));
    // An explicit `--keys` file means the advanced keymap.
    let keys_explicit = keys.is_some();
    if keys_explicit {
        settings.keyboard.advanced_file = true;
    }
    let lang = pick_lang(&settings.general.language);
    let tray_text = strings(lang);
    let t = ui::text::text(lang);

    let (tx, rx) = unbounded::<Event>();
    shell::init(tx.clone());
    let hwnd = match hidden::create(tx.clone()) {
        Ok(h) => h,
        Err(e) => {
            log.line(&format!("error: could not create the tray window: {e}"));
            cx.quit();
            return;
        }
    };
    let mut tray = Tray::new(hwnd, hidden::WM_TRAY);
    tray.show(false, tray_text);

    let keys_path = keys.unwrap_or_else(|| dirs.keys_file());
    let snippets_path = dirs.config.join(snippets::FILE);
    let (snips, snip_error) = load_snippets(&snippets_path);
    // Until the user changes something, a file with a mistake stays as it is.
    let settings_whole = settings_error.is_none();
    let config_problems: Vec<(Cfg, String)> =
        [(Cfg::Settings, settings_error), (Cfg::Snippets, snip_error)]
            .into_iter()
            .filter_map(|(c, e)| Some((c, e?)))
            .collect();
    for (_, e) in &config_problems {
        log.line(&format!("config error: {e}"));
        tray.balloon(Balloon::Error, tray_text.config_error_title, e);
    }

    // Input thread (D-004).
    let (notice_tx, notice_rx) = crossbeam_channel::unbounded::<Notice>();
    forward(notice_rx, tx.clone(), Event::Notice);
    let input = match InputThread::spawn(Keymap::default_keymap(), notice_tx) {
        Ok(i) => Some(i),
        Err(e) => {
            log.line(&format!("error: keyboard engine did not start: {e}"));
            tray.balloon(Balloon::Error, "Keywright", tray_text.hook_failed);
            None
        }
    };

    // Local API.
    let (call_tx, call_rx) = crossbeam_channel::unbounded::<Call>();
    match pipe::serve(&sid, call_tx) {
        Ok(()) => forward(call_rx, tx.clone(), Event::Call),
        Err(e) => log.line(&format!("error: local API not available: {e}")),
    }

    // Hot reload (D-009) of settings.toml, snippets.toml and keys.toml.
    let mut watched = vec![
        (
            dirs.config.clone(),
            settings::FILE.to_string(),
            Cfg::Settings,
        ),
        (
            dirs.config.clone(),
            snippets::FILE.to_string(),
            Cfg::Snippets,
        ),
    ];
    if let (Some(dir), Some(name)) = (keys_path.parent(), keys_path.file_name()) {
        watched.push((
            dir.to_path_buf(),
            name.to_string_lossy().to_string(),
            Cfg::Keys,
        ));
    }
    let watcher = watch(watched, tx.clone(), &mut log);

    let mut store = Store::open(&dirs.data);
    if let Some(e) = &store.error {
        log.line(&format!("vault: {e}"));
    }
    let mut history: History = store.load(store::HISTORY);
    let macros: Library = store.load(store::MACROS);
    let shelf: Vec<String> = store.load(store::SHELF);
    let desks = store.load(store::DESKS);
    let usage: Usage = store.load(store::USAGE);
    if let Some(e) = store.error.take() {
        log.line(&format!("vault: {e}"));
    }
    for b in history.expire(now_secs(), settings.clipboard.max_days) {
        store.delete_blob(&b);
    }
    store.sweep_blobs(&history.blobs());
    if settings.clipboard.enabled {
        hidden::listen_clipboard(hwnd, true);
    }
    let last_macro = macros.macros.last().map(|m| m.name.clone());
    let clip_worker = clip::Worker::start(hwnd, tx.clone());

    ui::theme::load_fonts(cx);
    ui::theme::apply(&settings, cx);
    cx.set_global(Keywright {
        dirs,
        log,
        lang,
        t,
        tray_text,
        settings,
        settings_written: None,
        snippets_written: None,
        keys_path,
        keys_explicit,
        config_problems,
        snippets: snips,
        input,
        paused: false,
        recording: false,
        playing: false,
        tray,
        hwnd,
        store,
        history,
        macros,
        last_macro,
        shelf,
        search_results: Vec::new(),
        everything_running: false,
        prev_foreground: None,
        windows: HashMap::new(),
        generation: HashMap::new(),
        denied_shown: HashSet::new(),
        _watcher: watcher,
        events: tx.clone(),
        clip: clip_worker,
        hotkeys: Hotkeys::default(),
        keyboard_problems: Vec::new(),
        apps: Vec::new(),
        apps_loaded: None,
        last_capture: None,
        capture_paused: false,
        capture_cb: None,
        focused_app: None,
        awake: false,
        crashed_before,
        stopped: false,
        settings_page: None,
        settings_filter: None,
        settings_find: None,
        before_import: None,
        look_before: None,
        update: UpdateState::Idle,
        public_ip: PublicIp::Unknown,
        ghosts: Vec::new(),
        in_call: None,
        copy_public_ip: false,
        queue: PasteQueue::default(),
        queue_images: HashMap::new(),
        desks,
        restoring: false,
        usage,
        check: tasks::Check::Never,
        network_goto: None,
        watch: watching::Watching::default(),
        dns_busy: false,
        net_generation: 0,
        ring_hover: None,
        ocr_languages: None,
        image_reader: tasks::ImageReader::default(),
    });
    apply_keyboard(cx);
    {
        let st = cx.global::<Keywright>();
        st.send(Request::SetWindows(window_options(&st.settings)));
        st.send(Request::SetExpansion(expansion_options(
            &st.settings,
            &st.snippets,
        )));
        st.send(Request::SetRing(ring_options(&st.settings)));
    }
    refresh_menu(cx);
    cx.on_app_quit(|cx| {
        shut_down(cx);
        async {}
    })
    .detach();
    if crashed_before {
        let st = cx.global::<Keywright>();
        let body = st.tr(
            "Keywright closed unexpectedly last time. A short report is in Settings → About.",
            "O Keywright fechou inesperadamente da última vez. Há um relatório em Configurações → Sobre.",
        );
        st.balloon_info("Keywright", body);
    }
    // The welcome page opens once, on a start by hand; a start at sign-in
    // (--background) stays in the tray. Opened from the Start menu, the
    // installed program always shows its window, like any other.
    let welcome = !cx.global::<Keywright>().settings.general.welcome_done;
    if !background && (welcome || setup::is_installed_copy()) {
        ui::settings::open(cx);
        if welcome && settings_whole {
            update_settings(cx, |s| s.general.welcome_done = true);
        }
    }
    // Update check is on by default since 0.3, also for older settings
    // files that saved it off; say so once, with where to turn it off.
    if settings_whole
        && !cx
            .global::<Keywright>()
            .settings
            .general
            .update_notice_shown
    {
        update_settings(cx, |s| {
            s.general.check_updates = true;
            s.general.update_notice_shown = true;
        });
        let st = cx.global::<Keywright>();
        st.balloon_info(
            "Keywright",
            st.tr(
                "Keywright now looks for new versions once a day (it only reads which one is the latest). Turn it off in Settings → About.",
                "O Keywright agora procura versões novas uma vez por dia (só lê qual é a mais recente). Desligue em Configurações → Sobre.",
            ),
        );
    }

    // A moment after the last window is gone.
    let waiting = std::rc::Rc::new(std::cell::Cell::new(false));
    cx.on_window_closed(move |cx, _| {
        if !cx.windows().is_empty() || waiting.replace(true) {
            return;
        }
        let waiting = waiting.clone();
        cx.spawn(async move |cx| {
            cx.background_executor().timer(GIVE_BACK_AFTER).await;
            waiting.set(false);
            if cx.update(|cx| cx.windows().is_empty()) {
                cx.background_executor()
                    .spawn(async { system::give_back_memory() })
                    .await;
            }
        })
        .detach();
    })
    .detach();

    cx.spawn(async move |cx| {
        let mut rx = rx;
        while let Some(ev) = rx.next().await {
            cx.update(|cx| handle(ev, cx));
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(LATENCY_REPORT).await;
            cx.update(|cx| cx.global::<Keywright>().send(Request::ReportLatency));
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(HOUSEKEEPING).await;
            cx.update(housekeeping);
        }
    })
    .detach();
    cx.spawn(async move |cx| {
        loop {
            cx.background_executor().timer(CALL_POLL).await;
            cx.update(call_tick);
        }
    })
    .detach();
    // Daily update check, only when turned on (first one a few minutes
    // after start, so it never slows the start).
    cx.spawn(async move |cx| {
        cx.background_executor().timer(UPDATE_FIRST).await;
        loop {
            cx.update(|cx| {
                if cx.global::<Keywright>().settings.general.check_updates {
                    check_updates(false, cx);
                }
            });
            // A laptop is often without internet: soon again when it failed.
            cx.background_executor().timer(UPDATE_AGAIN).await;
            let failed =
                cx.update(|cx| matches!(cx.global::<Keywright>().update, UpdateState::Failed(_)));
            if !failed {
                let rest = UPDATE_EVERY - UPDATE_AGAIN;
                cx.background_executor().timer(rest).await;
            }
        }
    })
    .detach();
}

/// How often the microphone is checked for a call (session state only).
const CALL_POLL: Duration = Duration::from_secs(2);

struct InCall {
    apps: Vec<String>,
    ducked: Vec<audio::Ducked>,
}

/// While a program uses the microphone, keeps the other programs lower;
/// gives their volume back when the call ends or the option is turned off.
fn call_tick(cx: &mut App) {
    // Only looked at: `global_mut` makes every open window draw itself, and
    // most of the time nothing is different from two seconds ago.
    let st = cx.global::<Keywright>();
    let on = st.settings.audio.enabled && st.settings.audio.duck_calls && !st.paused;
    let apps = if on {
        audio::capturing_apps()
    } else {
        Vec::new()
    };
    let level = f32::from(st.settings.audio.duck_level.min(100)) / 100.0;
    // Sounds that start during a call are lowered too.
    let more = match &st.in_call {
        None if apps.is_empty() => return,
        Some(call) if !apps.is_empty() => {
            let more = audio::duck(&apps, level, &call.ducked);
            if more.is_empty() && call.apps == apps {
                return;
            }
            more
        }
        _ => Vec::new(),
    };
    let st = cx.global_mut::<Keywright>();
    let msg = match (st.in_call.as_mut(), apps.is_empty()) {
        (None, true) => None,
        (None, false) => {
            let ducked = audio::duck(&apps, level, &[]);
            let who = apps.join(", ");
            st.log.line(&format!(
                "call started ({who}): {} sounds lowered",
                ducked.len()
            ));
            let msg = if ducked.is_empty() {
                None
            } else if st.pt() {
                Some(format!("Em chamada ({who}): outros sons abaixados"))
            } else {
                Some(format!("On a call ({who}): other sounds lowered"))
            };
            st.in_call = Some(InCall { apps, ducked });
            msg
        }
        (Some(call), false) => {
            call.ducked.extend(more);
            call.apps = apps;
            None
        }
        (Some(_), true) => {
            let call = st.in_call.take().expect("matched Some");
            audio::unduck(&call.ducked);
            st.log.line("call ended: sounds restored");
            (!call.ducked.is_empty()).then(|| {
                st.tr("Call ended: sounds back", "Chamada terminou: sons de volta")
                    .to_string()
            })
        }
    };
    if let Some(m) = msg {
        ui::osd::show(&m, cx);
    }
}

const UPDATE_FIRST: Duration = Duration::from_secs(180);
const UPDATE_EVERY: Duration = Duration::from_secs(24 * 3600);
const UPDATE_AGAIN: Duration = Duration::from_secs(3600);

/// Starts an update check on a thread. `manual`: the user asked from where
/// the answer does not show, so a notice tells it whatever it is; otherwise
/// only a new version is announced.
pub fn check_updates(manual: bool, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    if matches!(st.update, UpdateState::Checking | UpdateState::Installing) {
        return;
    }
    st.update = UpdateState::Checking;
    let events = st.events.clone();
    std::thread::spawn(move || {
        let result = super::update::check();
        let _ = events.unbounded_send(Event::UpdateChecked { result, manual });
    });
    cx.refresh_windows();
}

/// Looks up the public IP on a thread; `copy` puts it on the clipboard
/// when it arrives.
pub fn fetch_public_ip(copy: bool, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    st.copy_public_ip |= copy;
    if st.public_ip == PublicIp::Loading {
        return;
    }
    st.public_ip = PublicIp::Loading;
    let events = st.events.clone();
    std::thread::spawn(move || {
        let r = net::public_ip().map(|ip| ip.to_string());
        let _ = events.unbounded_send(Event::PublicIp(r));
    });
    cx.refresh_windows();
}

fn public_ip_result(r: Result<String, FetchError>, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    let copy = std::mem::take(&mut st.copy_public_ip);
    match r {
        Ok(ip) => {
            st.public_ip = PublicIp::Known(ip.clone());
            if copy {
                ui::menus::copy_text(ip, cx);
            }
        }
        Err(e) => {
            st.log.line(&format!("public IP: {}", e.text(false)));
            let e = e.text(st.pt());
            let msg = format!(
                "{} {e}",
                st.tr("Public IP lookup failed:", "Falha ao obter o IP público:")
            );
            st.public_ip = PublicIp::Failed(e);
            ui::osd::show(&msg, cx);
        }
    }
    cx.refresh_windows();
}

fn install_update(cx: &mut App) -> Result<String, ActionError> {
    let st = cx.global_mut::<Keywright>();
    let (UpdateState::Available(r) | UpdateState::NotInstalled(r, _)) = st.update.clone() else {
        return fail(st.tr(
            "No update found yet: check for updates first",
            "Nenhuma atualização encontrada: procure atualizações antes",
        ));
    };
    st.update = UpdateState::Installing;
    let events = st.events.clone();
    let msg = st.tr("Downloading the update…", "Baixando a atualização…");
    ui::osd::show(msg, cx);
    std::thread::spawn(move || {
        let done = super::update::install(&r);
        let _ = events.unbounded_send(Event::UpdateInstalled(r, done));
    });
    cx.refresh_windows();
    Ok("installing".into())
}

fn update_result(ev: Event, cx: &mut App) {
    let mut toast: Option<String> = None;
    match ev {
        Event::UpdateChecked { result, manual } => {
            let st = cx.global_mut::<Keywright>();
            let pt = st.pt();
            st.update = match result {
                Ok(Some(r)) => {
                    st.log.line(&format!("update check: {} is out", r.tag));
                    let title = format!("Keywright {}", r.tag.trim_start_matches('v'));
                    let body = if pt {
                        "Nova versão disponível. Configurações → Sobre para atualizar."
                    } else {
                        "A new version is available. Settings → About to update."
                    };
                    st.balloon_info(&title, body);
                    UpdateState::Available(r)
                }
                Ok(None) => {
                    st.log.line("update check: up to date");
                    if manual {
                        toast = Some(
                            st.tr("Keywright is up to date", "O Keywright está atualizado")
                                .into(),
                        );
                    }
                    UpdateState::UpToDate
                }
                Err(e) => {
                    st.log
                        .line(&format!("update check failed: {}", e.text(false)));
                    let e = e.text(pt);
                    if manual {
                        toast = Some(format!(
                            "{} {e}",
                            st.tr("Update check failed:", "Falha ao procurar atualização:")
                        ));
                    }
                    UpdateState::Failed(e)
                }
            };
        }
        Event::UpdateInstalled(_, Ok(())) => {
            cx.global_mut::<Keywright>()
                .log
                .line("update installed, restarting");
            quit_app(cx);
            return;
        }
        Event::UpdateInstalled(r, Err(e)) => {
            let st = cx.global_mut::<Keywright>();
            st.log.line(&format!("update install: {}", e.text(false)));
            let e = e.text(st.pt());
            toast = Some(format!(
                "{} {e}",
                st.tr("Update failed:", "A atualização falhou:")
            ));
            st.update = UpdateState::NotInstalled(r, e);
        }
        _ => {}
    }
    if let Some(t) = toast {
        ui::osd::show(&t, cx);
    }
    refresh_menu(cx);
    cx.refresh_windows();
}

/// Hourly: drop clipboard items older than the limit.
fn housekeeping(cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    let days = st.settings.clipboard.max_days;
    let before = st.history.items.len();
    for b in st.history.expire(now_secs(), days) {
        st.store.delete_blob(&b);
    }
    if st.history.items.len() != before {
        schedule_save(Saved::History, cx);
        cx.refresh_windows();
    }
}

/// Moves messages from a worker channel into the app channel.
fn forward<T: Send + 'static>(
    from: crossbeam_channel::Receiver<T>,
    to: UnboundedSender<Event>,
    wrap: fn(T) -> Event,
) {
    let _ = std::thread::Builder::new()
        .name("keywright-forward".into())
        .spawn(move || {
            for item in from {
                if to.unbounded_send(wrap(item)).is_err() {
                    break;
                }
            }
        });
}

fn watch(
    files: Vec<(PathBuf, String, Cfg)>,
    tx: UnboundedSender<Event>,
    log: &mut Log,
) -> Option<notify::RecommendedWatcher> {
    let names: Vec<(String, Cfg)> = files
        .iter()
        .map(|(_, n, c)| (n.to_lowercase(), *c))
        .collect();
    let handler = move |res: notify::Result<notify::Event>| {
        let Ok(ev) = res else { return };
        for p in &ev.paths {
            let Some(f) = p.file_name() else { continue };
            let f = f.to_string_lossy().to_lowercase();
            if let Some((_, c)) = names.iter().find(|(n, _)| *n == f) {
                let _ = tx.unbounded_send(Event::FileChanged(*c));
            }
        }
    };
    let mut w = match notify::recommended_watcher(handler) {
        Ok(w) => w,
        Err(e) => {
            log.line(&format!("warning: config watcher off: {e}"));
            return None;
        }
    };
    let mut dirs: Vec<PathBuf> = files.into_iter().map(|(d, _, _)| d).collect();
    dirs.sort();
    dirs.dedup();
    for d in dirs {
        let _ = std::fs::create_dir_all(&d);
        if let Err(e) = w.watch(&d, RecursiveMode::NonRecursive) {
            log.line(&format!("warning: not watching {}: {e}", d.display()));
        }
    }
    Some(w)
}

use notify::{RecursiveMode, Watcher};

/// The colours of the light on the edges of the screen, if it is on.
fn glow(cx: &App) -> Option<(u32, u32)> {
    let l = ui::theme::look(cx);
    l.cfg.edge_light.then_some((l.c.accent, l.c.second))
}

/// Compiles the keyboard settings and hands them to the engine and Windows.
pub fn apply_keyboard(cx: &mut App) {
    let glow = glow(cx);
    let st = cx.global_mut::<Keywright>();
    let (keymap, global, mut problems) = keyboard_profile(st);
    if let Some(keymap) = keymap {
        st.send(Request::SetKeymap(keymap));
    }
    st.send(Request::SetCheatSheet(st.settings.keyboard.cheat_sheet));
    st.send(Request::SetAccents(st.settings.keyboard.accent_map.clone()));
    st.send(Request::SetGlow(glow));
    let hwnd = st.hwnd;
    problems.extend(st.hotkeys.set(hwnd, &global));
    if !problems.is_empty() {
        st.log
            .line(&format!("keyboard: {} problem(s)", problems.len()));
    }
    let pt = st.pt();
    st.keyboard_problems = problems.iter().map(|e| i18n::known(e, pt)).collect();
}

/// Rebuilds the tray menu from the current state.
pub fn refresh_menu(cx: &mut App) {
    let st = cx.global::<Keywright>();
    let mut items = Vec::new();
    let mut actions = Vec::new();
    let header = match st.config_error() {
        Some(_) => format!("Keywright {} — ⚠ config", keywright_core::VERSION),
        None => format!("Keywright {}", keywright_core::VERSION),
    };
    items.push(MenuItem::Header(header));
    items.push(MenuItem::Separator);
    if let UpdateState::Available(r) | UpdateState::NotInstalled(r, _) = &st.update {
        let v = r.tag.trim_start_matches('v');
        let text = if st.pt() {
            format!("Atualizar para a {v} e reiniciar")
        } else {
            format!("Update to {v} and restart")
        };
        actions.push("app.install_update".to_string());
        items.push(MenuItem::Item {
            id: actions.len() as u32,
            text,
            checked: false,
        });
        items.push(MenuItem::Separator);
    }
    let mut add = |items: &mut Vec<MenuItem>, id: &str, text: String, checked: bool| {
        actions.push(id.to_string());
        items.push(MenuItem::Item {
            id: actions.len() as u32,
            text,
            checked,
        });
    };
    let with_keys = |id: &str, label: String| match st.keys_label_for(id) {
        Some(k) => format!("{label}\t{k}"),
        None => label,
    };
    for id in [
        "palette.open",
        "clipboard.open",
        "everything.search",
        "audio.mixer",
        "shelf.toggle",
    ] {
        add(&mut items, id, with_keys(id, st.action_label(id)), false);
    }
    let rec = if st.recording {
        st.tr("Stop recording", "Parar gravação")
    } else {
        st.tr("Record macro", "Gravar macro")
    };
    add(
        &mut items,
        "macro.record_toggle",
        with_keys("macro.record_toggle", rec.to_string()),
        st.recording,
    );
    add(
        &mut items,
        "awake.toggle",
        st.action_label("awake.toggle"),
        st.awake,
    );
    let mut quick = Vec::new();
    for id in [
        "network.open",
        "network.check",
        "network.route",
        "network.ping",
        "system.copy_ip",
        "system.public_ip",
        "power.next_plan",
        "power.battery",
        "system.flush_dns",
        "system.clean_temp",
        "system.empty_recycle_bin",
        "system.restart_explorer",
        "system.screen_off",
        "system.lock",
    ] {
        add(&mut quick, id, with_keys(id, st.action_label(id)), false);
    }
    quick.push(MenuItem::Separator);
    add(
        &mut quick,
        "settings.page:system",
        st.tr("This PC…", "Este PC…").to_string(),
        false,
    );
    let mut desks = Vec::new();
    add(
        &mut desks,
        "desk.save",
        with_keys("desk.save", st.action_label("desk.save")),
        false,
    );
    if !st.desks.desks.is_empty() {
        desks.push(MenuItem::Separator);
    }
    for d in &st.desks.desks {
        let id = format!("desk.restore:{}", d.name);
        let text = with_keys(&id, st.action_label(&id));
        add(&mut desks, &id, text, false);
    }
    let mut dns = Vec::new();
    for id in tasks::dns_choices(&st.settings) {
        let text = keywright_core::dns::label(&id, st.pt());
        add(&mut dns, &format!("dns.set:{id}"), text, false);
    }
    for id in ["screen.copy_text", "queue.toggle"] {
        add(&mut items, id, with_keys(id, st.action_label(id)), false);
    }
    if !st.ghosts.is_empty() {
        let text = if st.pt() {
            format!("Restaurar janelas fantasma ({})", st.ghosts.len())
        } else {
            format!("Restore ghost windows ({})", st.ghosts.len())
        };
        add(&mut items, "window.unghost_all", text, false);
    }
    items.push(MenuItem::Submenu {
        text: st.tr("Quick actions", "Ações rápidas").to_string(),
        items: quick,
    });
    items.push(MenuItem::Submenu {
        text: st.tr("Desks", "Mesas").to_string(),
        items: desks,
    });
    items.push(MenuItem::Submenu {
        text: st
            .tr(
                "Change DNS (asks for administrator)",
                "Trocar DNS (pede administrador)",
            )
            .to_string(),
        items: dns,
    });
    items.push(MenuItem::Separator);
    add(
        &mut items,
        "core.toggle_pause",
        if st.paused {
            st.tray_text.resume
        } else {
            st.tray_text.pause
        }
        .to_string(),
        st.paused,
    );
    add(
        &mut items,
        "settings.open",
        st.action_label("settings.open"),
        false,
    );
    add(
        &mut items,
        "autostart.toggle",
        st.tray_text.start_at_login.to_string(),
        autostart::is_on(),
    );
    items.push(MenuItem::Separator);
    add(
        &mut items,
        "core.quit",
        st.tray_text.quit.to_string(),
        false,
    );
    hidden::set_menu(items, actions);
}

fn handle(ev: Event, cx: &mut App) {
    match ev {
        Event::Notice(n) => notice(n, cx),
        Event::Call(c) => {
            let quit = c.request.method == method::QUIT;
            let response = call(
                &c.request.method,
                c.request.action_name(),
                c.request.id.clone(),
                cx,
            );
            let _ = c.reply.send(response);
            if quit {
                let _ = c.read.recv_timeout(Duration::from_millis(500));
                quit_app(cx);
            }
        }
        Event::FileChanged(which) => {
            let key = format!("cfg:{which:?}");
            let g = cx.global_mut::<Keywright>().bump(&key);
            cx.spawn(async move |cx| {
                cx.background_executor().timer(RELOAD_DEBOUNCE).await;
                cx.update(|cx| {
                    if cx.global::<Keywright>().current(&key) == g {
                        let _ = reload(which, true, cx);
                    }
                });
            })
            .detach();
        }
        Event::Action(a) => run_reported(&a, Via::Menu, cx),
        Event::ClipboardChanged => {
            let st = cx.global::<Keywright>();
            if keeps_history(st) || st.queue.is_active() {
                st.clip.read(clip_limits(&st.settings));
            }
        }
        Event::Clipboard(r) => on_clipboard(r, cx),
        Event::ClipboardWritten(ok) => {
            if !ok {
                cx.global_mut::<Keywright>()
                    .log
                    .line("clipboard busy; item not placed");
            }
        }
        Event::SearchResults(hits) => {
            let st = cx.global_mut::<Keywright>();
            st.search_results = hits;
            st.everything_running = true;
            cx.refresh_windows();
        }
        Event::Hotkey(id) => {
            let action = cx
                .global::<Keywright>()
                .hotkeys
                .action(id)
                .map(str::to_string);
            if let Some(a) = action {
                run_reported(&a, Via::Shortcut, cx);
            }
        }
        Event::Apps(apps) => {
            let st = cx.global_mut::<Keywright>();
            st.apps = apps;
            st.apps_loaded = Some(Instant::now());
            cx.refresh_windows();
        }
        Event::ShellFailed(msg) => {
            let st = cx.global_mut::<Keywright>();
            st.log.line(&format!("shell: {msg}"));
            st.tray.balloon(Balloon::Error, "Keywright", &msg);
        }
        Event::Toast(msg) => ui::osd::show(&msg, cx),
        Event::NothingSelected => {
            let msg = cx
                .global::<Keywright>()
                .tr("Select some text first", "Selecione um texto antes");
            ui::osd::show(msg, cx);
        }
        Event::NotPasted => {
            let msg = cx.global::<Keywright>().tr(
                "Copied: press Ctrl+V where you want it",
                "Copiado: aperte Ctrl+V onde quiser",
            );
            ui::osd::show(msg, cx);
        }
        ev @ (Event::UpdateChecked { .. } | Event::UpdateInstalled(..)) => update_result(ev, cx),
        Event::PublicIp(r) => public_ip_result(r, cx),
        Event::Task(d) => tasks::done(d, cx),
        Event::Installed(Ok(())) => {
            cx.global_mut::<Keywright>()
                .log
                .line("installed as a program, restarting from there");
            quit_app(cx);
        }
        Event::Installed(Err(e)) => {
            let st = cx.global_mut::<Keywright>();
            st.log.line(&format!("install: {e}"));
            let msg = format!(
                "{} {e}",
                st.tr("Could not install:", "Não foi possível instalar:")
            );
            ui::osd::show(&msg, cx);
        }
        Event::Resumed => {
            cx.global::<Keywright>().send(Request::Reinstall);
        }
        Event::LookChanged => look_changed(cx),
        Event::TaskbarCreated => {
            let st = cx.global_mut::<Keywright>();
            let (p, s) = (st.paused, st.tray_text);
            st.tray.show(p, s);
        }
    }
}

/// Follows Windows' own look. Windows announces one change several times;
/// only the last one is worth a repaint.
fn look_changed(cx: &mut App) {
    let g = cx.global_mut::<Keywright>().bump("look");
    cx.spawn(async move |cx| {
        cx.background_executor().timer(RELOAD_DEBOUNCE).await;
        cx.update(|cx| {
            let st = cx.global::<Keywright>();
            if st.current("look") != g {
                return;
            }
            let settings = st.settings.clone();
            ui::theme::apply(&settings, cx);
            let glow = glow(cx);
            let st = cx.global::<Keywright>();
            st.send(Request::SetWindows(window_options(&st.settings)));
            st.send(Request::SetGlow(glow));
        });
    })
    .detach();
}

/// The clipboard history is on and not paused.
fn keeps_history(st: &Keywright) -> bool {
    st.settings.clipboard.enabled && !st.capture_paused && !st.paused
}

/// Runs an action the user asked for, counts it for the usage summary and
/// says when it failed.
pub fn run_reported(id: &str, via: Via, cx: &mut App) {
    match run_action(id, cx) {
        Ok(_) => tasks::count(id, via, cx),
        Err(e) => report_action_error(id, &e, cx),
    }
}

/// Runs an action chosen in a popup. Commands about the window in front run
/// after the popup is gone and that window has the focus again.
pub fn run_from_popup(p: Popup, action: String, cx: &mut App) {
    ui::close(p, cx);
    if !actions::acts_behind_popup(&action) {
        run_reported(&action, Via::Menu, cx);
        return;
    }
    if let Some(raw) = cx.global::<Keywright>().prev_foreground {
        shell::run(move || winutil::force_foreground(winutil::from_raw(raw)));
    }
    cx.spawn(async move |cx| {
        cx.background_executor().timer(POPUP_GONE).await;
        cx.update(|cx| run_reported(&action, Via::Menu, cx));
    })
    .detach();
}

/// Time for a closed popup to leave the screen and the focus to go back.
const POPUP_GONE: Duration = Duration::from_millis(180);

fn report_action_error(action: &str, e: &ActionError, cx: &mut App) {
    cx.global_mut::<Keywright>()
        .log
        .line(&format!("action {action}: {e}"));
    if let ActionError::Failed(msg) = e {
        let msg = &i18n::known(msg, cx.global::<Keywright>().pt());
        ui::osd::show(msg, cx);
    }
}

fn notice(n: Notice, cx: &mut App) {
    match n {
        Notice::Ready => cx
            .global_mut::<Keywright>()
            .log
            .line("input hooks installed"),
        Notice::Revived => cx
            .global_mut::<Keywright>()
            .log
            .line("windows had stopped calling the input hooks; installed again"),
        Notice::Paused(p) => {
            let st = cx.global_mut::<Keywright>();
            st.paused = p;
            let s = st.tray_text;
            st.tray.update(p, s);
            st.log.line(if p { "paused" } else { "resumed" });
            if p {
                st.tray
                    .balloon(Balloon::Info, s.paused_title, s.paused_body);
            }
            refresh_menu(cx);
            cx.refresh_windows();
        }
        Notice::Command(c) if c == PAUSE_COMMAND => {}
        Notice::Command(c) => run_reported(&c, Via::Shortcut, cx),
        Notice::RingOpen { x, y } => {
            remember_foreground(cx);
            cx.global_mut::<Keywright>().ring_hover = None;
            ui::ring::show_held(x, y, cx);
        }
        Notice::RingHover(i) => {
            cx.global_mut::<Keywright>().ring_hover = i;
            cx.refresh_windows();
        }
        Notice::RingPick(i) => {
            let st = cx.global::<Keywright>();
            match i.and_then(|i| st.settings.ring.items.get(i)).cloned() {
                Some(action) => run_from_popup(Popup::RingHeld, action, cx),
                None => ui::close(Popup::RingHeld, cx),
            }
        }
        Notice::WaitExpired(target) => {
            let st = cx.global::<Keywright>();
            let msg = if st.pt() {
                format!("Macro parada: a janela {target} não apareceu")
            } else {
                format!("Macro stopped: the window {target} did not appear")
            };
            ui::osd::show(&msg, cx);
        }
        Notice::HookLatency { max_us, events } => {
            if events > 0 {
                cx.global_mut::<Keywright>()
                    .log
                    .line(&format!("hooks: {events} events, slowest {max_us} µs"));
            }
        }
        Notice::Error(e) => cx
            .global_mut::<Keywright>()
            .log
            .line(&format!("input: {e}")),
        Notice::Recording(on) => {
            let st = cx.global_mut::<Keywright>();
            st.recording = on;
            st.log.line(if on {
                "macro recording started"
            } else {
                "macro recording stopped"
            });
            refresh_menu(cx);
            ui::pill::sync(cx);
        }
        Notice::Recorded(steps) => {
            let st = cx.global_mut::<Keywright>();
            if steps.is_empty() {
                return;
            }
            let name = st.macros.next_name();
            let n = steps.len();
            st.macros.put(Macro {
                name: name.clone(),
                steps,
                created: now_secs(),
                speed: st.settings.macros.speed,
                repeat: 1,
            });
            st.last_macro = Some(name.clone());
            // Count only: the content of a macro is never written to the log.
            st.log.line(&format!("macro saved: {name} ({n} steps)"));
            let msg = format!("{} {name} ({n})", st.tr("Macro saved:", "Macro salva:"));
            schedule_save(Saved::Macros, cx);
            ui::osd::show(&msg, cx);
            cx.refresh_windows();
        }
        Notice::PlaybackDone { aborted } => {
            let st = cx.global_mut::<Keywright>();
            st.playing = false;
            st.log.line(if aborted {
                "macro playback stopped"
            } else {
                "macro playback done"
            });
            ui::pill::sync(cx);
        }
        Notice::WindowDenied(exe) => {
            let st = cx.global_mut::<Keywright>();
            if st.denied_shown.insert(exe.clone()) {
                let body = format!("{} ({exe})", st.t.denied_elevated);
                st.tray.balloon(Balloon::Info, "Keywright", &body);
            }
        }
        Notice::Expanded(_) => {}
        Notice::Captured(chord) => {
            let cb = cx.global_mut::<Keywright>().capture_cb.take();
            cx.global::<Keywright>().send(Request::Capture(false));
            if let Some(cb) = cb {
                let value = (chord != "esc").then_some(chord);
                cb(value, cx);
            }
            cx.refresh_windows();
        }
        Notice::HyperHeld(on) => {
            if on {
                ui::sheet::show(false, cx);
            } else {
                ui::sheet::hide_auto(cx);
            }
        }
        Notice::Foreground(app) => {
            cx.global_mut::<Keywright>().focused_app = app;
        }
        Notice::Volume(dir) => {
            let _ = run_action(
                if dir > 0 {
                    "audio.volume_up"
                } else {
                    "audio.volume_down"
                },
                cx,
            );
        }
    }
}

/// Starts recording one shortcut; `done` gets it (None = cancelled).
pub fn capture_shortcut(cx: &mut App, done: impl FnOnce(Option<String>, &mut App) + 'static) {
    let st = cx.global_mut::<Keywright>();
    if let Some(old) = st.capture_cb.take() {
        old(None, cx);
    }
    let st = cx.global_mut::<Keywright>();
    st.capture_cb = Some(Box::new(done));
    st.send(Request::Capture(true));
}

pub fn cancel_capture(cx: &mut App) {
    let cb = cx.global_mut::<Keywright>().capture_cb.take();
    cx.global::<Keywright>().send(Request::Capture(false));
    if let Some(cb) = cb {
        cb(None, cx);
    }
}

pub fn is_capturing(cx: &App) -> bool {
    cx.global::<Keywright>().capture_cb.is_some()
}

fn call(m: &str, name: Option<&str>, id: Value, cx: &mut App) -> Response {
    match m {
        method::STATUS => {
            let st = cx.global::<Keywright>();
            let status = Status {
                version: keywright_core::VERSION.into(),
                paused: st.paused,
                keys: st.keys_label(),
                config_error: st.config_error().map(str::to_string),
                portable: st.dirs.portable,
            };
            Response::ok(id, serde_json::to_value(status).unwrap_or(Value::Null))
        }
        method::PAUSE | method::RESUME => {
            let pause = m == method::PAUSE;
            cx.global::<Keywright>().send(Request::SetPaused(pause));
            Response::ok(id, json!(if pause { "paused" } else { "resumed" }))
        }
        method::RELOAD => {
            let mut errors = Vec::new();
            for c in [Cfg::Settings, Cfg::Snippets, Cfg::Keys] {
                if let Err(e) = reload(c, false, cx) {
                    errors.push(e);
                }
            }
            if errors.is_empty() {
                Response::ok(id, json!("configuration reloaded"))
            } else {
                Response::error(
                    id,
                    code::FAILED,
                    &format!(
                        "{}\n(previous configuration still active)",
                        errors.join("\n")
                    ),
                )
            }
        }
        method::QUIT => Response::ok(id, json!("stopping")),
        method::SHOW => {
            ui::settings::open(cx);
            Response::ok(id, Value::Null)
        }
        method::RUN_ACTION => match name {
            Some(a) => match run_action(a, cx) {
                Ok(msg) => Response::ok(id, json!(msg)),
                Err(ActionError::Unknown) => {
                    Response::error(id, code::NOT_AVAILABLE, &format!("unknown action `{a}`"))
                }
                Err(ActionError::Failed(e)) => Response::error(id, code::FAILED, &e),
            },
            None => Response::error(id, code::INVALID_PARAMS, "missing `name`"),
        },
        _ => Response::error(id, code::METHOD_NOT_FOUND, &format!("unknown method `{m}`")),
    }
}

#[derive(Debug)]
pub enum ActionError {
    Unknown,
    Failed(String),
}

impl std::fmt::Display for ActionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ActionError::Unknown => f.write_str("unknown action"),
            ActionError::Failed(e) => f.write_str(e),
        }
    }
}

pub(super) fn fail<T>(msg: impl Into<String>) -> Result<T, ActionError> {
    Err(ActionError::Failed(msg.into()))
}

/// Remembers the active window before a popup takes the focus.
pub(super) fn remember_foreground(cx: &mut App) {
    let fg = winutil::foreground().filter(|h| winutil::pid(*h) != std::process::id());
    if let Some(h) = fg {
        cx.global_mut::<Keywright>().prev_foreground = Some(winutil::to_raw(h));
    }
}

/// Runs a named action (from a shortcut, the palette, the tray, a macro or
/// `keywright run`). Returns a short message for the CLI.
pub fn run_action(name: &str, cx: &mut App) -> Result<String, ActionError> {
    match actions::split(name) {
        ("launch", Some(id)) => {
            let l = cx
                .global::<Keywright>()
                .settings
                .launchers
                .iter()
                .find(|l| l.id == id)
                .cloned();
            return match l {
                Some(l) => {
                    launch::run(&l);
                    Ok(format!("opening {}", l.name))
                }
                None => fail(format!("no launcher `{id}`")),
            };
        }
        ("macro.play", Some(m)) => return play_macro(m, cx),
        ("profile.load", Some(name)) => return load_profile(name, cx).map_err(ActionError::Failed),
        ("snippet.insert", Some(t)) => {
            let st = cx.global::<Keywright>();
            let Some(s) = st.snippets.iter().find(|s| s.trigger == t).cloned() else {
                return fail(format!("no snippet `{t}`"));
            };
            let target = st.prev_foreground;
            insert_text(&s.replace, target, cx);
            return Ok("inserted".into());
        }
        ("app.open", Some(target)) => {
            shell::launch(target, target, "", "", false);
            return Ok("opening".into());
        }
        ("settings.page", Some(p)) => {
            cx.global_mut::<Keywright>().settings_page = Some(p.to_string());
            ui::settings::open(cx);
            return Ok("settings".into());
        }
        ("settings.find", words) => {
            ui::settings::open_find(words.unwrap_or_default(), cx);
            return Ok("search".into());
        }
        ("look.style", Some(name)) => {
            let s = &cx.global::<Keywright>().settings;
            let Some((look, mode)) = keywright_core::look::style(name, &s.styles, &s.look) else {
                return fail(format!("no style `{name}`"));
            };
            wear(look, mode, cx);
            return Ok("style applied".into());
        }
        ("desk.save", Some(n)) => return tasks::desk_save(n, cx),
        ("desk.restore", Some(n)) => return tasks::desk_restore(Some(n), cx),
        ("dns.set", Some(id)) => return tasks::set_dns(id, cx),
        ("screen.copy_text", Some(a)) => {
            return match keywright_core::ocr::parse_area(a) {
                Some(area) => tasks::copy_screen_text(Some(area), cx),
                None => fail("use screen.copy_text:x,y,width,height"),
            };
        }
        ("text", Some(t)) => {
            cx.global::<Keywright>().clip.transform(t);
            return Ok(format!("text {t}"));
        }
        _ => {}
    }
    if let Some(t) = name.strip_prefix("text.") {
        cx.global::<Keywright>().clip.transform(t);
        return Ok(format!("text {t}"));
    }
    match name {
        "look.toggle_mode" => {
            let dark = gpui_kit::component::ActiveTheme::theme(cx).is_dark();
            update_settings(cx, |s| {
                s.general.theme = if dark { "light" } else { "dark" }.into();
            });
            Ok("switched".into())
        }
        "core.toggle_pause" => {
            let st = cx.global::<Keywright>();
            let p = !st.paused;
            st.send(Request::SetPaused(p));
            Ok(if p { "paused" } else { "resumed" }.into())
        }
        "core.pause" | "core.resume" => {
            cx.global::<Keywright>()
                .send(Request::SetPaused(name == "core.pause"));
            Ok("ok".into())
        }
        "core.reload" => {
            for c in [Cfg::Settings, Cfg::Snippets, Cfg::Keys] {
                reload(c, true, cx).map_err(ActionError::Failed)?;
            }
            Ok("configuration reloaded".into())
        }
        "app.install" => {
            let st = cx.global::<Keywright>();
            if !setup::can_install(&st.dirs) {
                return fail(st.tr(
                    "Nothing to install: already installed, portable, or managed by Scoop or winget",
                    "Nada para instalar: já está instalado, é portátil ou é cuidado pelo Scoop ou winget",
                ));
            }
            let events = st.events.clone();
            std::thread::spawn(move || {
                let _ = events.unbounded_send(Event::Installed(setup::install_from_app()));
            });
            Ok("installing".into())
        }
        "core.quit" => {
            cx.defer(quit_app);
            Ok("stopping".into())
        }
        "settings.open" => {
            ui::settings::open(cx);
            Ok("settings opened".into())
        }
        "popup.close" => {
            ui::close_transient(cx);
            ui::close(ui::Popup::Network, cx);
            Ok("closed".into())
        }
        "shelf.close" => {
            ui::close(ui::Popup::Shelf, cx);
            Ok("closed".into())
        }
        "help.cheatsheet" => {
            ui::sheet::toggle(cx);
            Ok("sheet".into())
        }
        "palette.open" => {
            remember_foreground(cx);
            refresh_apps(cx);
            ui::palette::toggle(cx);
            Ok("palette".into())
        }
        "clipboard.open" => {
            remember_foreground(cx);
            ui::clipboard::toggle(cx);
            Ok("clipboard".into())
        }
        "clipboard.clear" => {
            let st = cx.global_mut::<Keywright>();
            for b in st.history.clear() {
                st.store.delete_blob(&b);
            }
            schedule_save(Saved::History, cx);
            cx.refresh_windows();
            Ok("clipboard history cleared (pinned items kept)".into())
        }
        "clipboard.toggle_capture" => {
            let st = cx.global_mut::<Keywright>();
            st.capture_paused = !st.capture_paused;
            let msg = if st.capture_paused {
                st.tr("Clipboard history paused", "Histórico pausado")
            } else {
                st.tr("Clipboard history on", "Histórico ligado")
            };
            ui::osd::show(msg, cx);
            cx.refresh_windows();
            Ok(msg.into())
        }
        "clipboard.paste_plain" => {
            let st = cx.global::<Keywright>();
            let Some(item) = st.history.items.iter().find(|i| i.content.text().is_some()) else {
                return fail(st.tr("Nothing to paste yet", "Nada para colar ainda"));
            };
            let target = winutil::foreground()
                .filter(|h| winutil::pid(*h) != std::process::id())
                .map(winutil::to_raw);
            st.clip.write(item.content.clone(), None, true, target);
            Ok("pasted as plain text".into())
        }
        "queue.toggle" => tasks::queue_toggle(cx),
        "queue.paste_next" => tasks::queue_next(cx),
        "desk.save" => tasks::desk_save(keywright_core::desks::QUICK, cx),
        "desk.restore" => tasks::desk_restore(None, cx),
        "screen.copy_text" => tasks::copy_screen_text(None, cx),
        "network.check" => tasks::check_network(cx),
        "usage.show" => {
            cx.global_mut::<Keywright>().settings_page = Some("shortcuts".into());
            ui::settings::open(cx);
            Ok("usage summary".into())
        }
        "ring.open" => {
            if cx.global::<Keywright>().settings.ring.items.is_empty() {
                return fail(cx.global::<Keywright>().tr(
                    "The mouse ring has no actions yet",
                    "O menu no mouse ainda não tem ações",
                ));
            }
            remember_foreground(cx);
            ui::ring::toggle(cx);
            Ok("ring".into())
        }
        "everything.search" => {
            remember_foreground(cx);
            cx.global_mut::<Keywright>().everything_running = everything::available();
            ui::search::toggle(cx);
            Ok("search".into())
        }
        "audio.mixer" => {
            ui::mixer::toggle(cx);
            Ok("mixer".into())
        }
        "app.check_updates" => {
            check_updates(true, cx);
            Ok("checking for updates".into())
        }
        "app.install_update" => install_update(cx),
        "network.open" => {
            ui::network::toggle(cx);
            Ok("network".into())
        }
        id if ui::network::tool(id).is_some() => {
            let (verb, host) = actions::split(id);
            if let Some(tab) = ui::network::tool(verb) {
                ui::network::open(tab, host.map(str::to_string), cx);
            }
            Ok(verb.into())
        }
        "system.copy_ip" => {
            // The adapter with a gateway is the real connection; virtual
            // ones (Hyper-V, WSL, VPN taps) usually have none.
            let list = net::adapters();
            let ip = list
                .iter()
                .filter(|a| a.up && !a.gateways.is_empty())
                .chain(list.iter().filter(|a| a.up))
                .find_map(|a| a.main_ip());
            match ip {
                Some(ip) => {
                    ui::menus::copy_text(ip.to_string(), cx);
                    Ok(ip.to_string())
                }
                None => fail("no connected network adapter"),
            }
        }
        "power.next_plan" => {
            let plans = power::plans();
            let st = cx.global::<Keywright>();
            let Some(next) = keywright_core::sys::next_plan(&plans) else {
                return fail(st.tr(
                    "Windows offers only one power plan on this PC",
                    "O Windows oferece só um plano de energia neste PC",
                ));
            };
            power::set_plan(&next.id).map_err(ActionError::Failed)?;
            let msg = format!("{}: {}", st.tr("Power plan", "Plano de energia"), next.name);
            ui::osd::show(&msg, cx);
            Ok(msg)
        }
        "power.battery" => {
            let st = cx.global::<Keywright>();
            let pt = st.pt();
            let Some(b) = power::battery() else {
                return fail(st.tr("This PC has no battery", "Este PC não tem bateria"));
            };
            let mut msg = b.status_text(pt);
            if let Some(h) = b.health_text(pt) {
                msg = format!("{msg} · {h}");
            }
            ui::osd::show(&msg, cx);
            Ok(msg)
        }
        "system.public_ip" => {
            fetch_public_ip(true, cx);
            Ok("looking up the public IP".into())
        }
        "system.flush_dns" => {
            let pt = cx.global::<Keywright>().pt();
            std::thread::spawn(move || {
                shell::toast(match (net::flush_dns(), pt) {
                    (Ok(()), true) => "Cache DNS limpo".to_string(),
                    (Ok(()), false) => "DNS cache cleared".to_string(),
                    (Err(e), _) => format!("ipconfig /flushdns: {e}"),
                });
            });
            Ok("flushing the DNS cache".into())
        }
        "system.clean_temp" => {
            system::clean_temp(cx.global::<Keywright>().pt());
            Ok("cleaning the Temp folder".into())
        }
        "system.empty_recycle_bin" => {
            system::empty_recycle_bin(cx.global::<Keywright>().pt());
            Ok("emptying the Recycle Bin".into())
        }
        "system.restart_explorer" => {
            system::restart_explorer(cx.global::<Keywright>().pt());
            Ok("restarting Explorer".into())
        }
        "system.screen_off" => {
            system::screen_off();
            Ok("screen off".into())
        }
        "system.lock" => {
            if system::lock() {
                Ok("locked".into())
            } else {
                fail("could not lock the PC")
            }
        }
        "audio.volume_up" | "audio.volume_down" => {
            let step = f32::from(cx.global::<Keywright>().settings.audio.step.max(1)) / 100.0;
            let (v, _) = audio::master();
            let nv = if name.ends_with("up") {
                v + step
            } else {
                v - step
            }
            .clamp(0.0, 1.0);
            audio::set_master(nv);
            let pct = (nv * 100.0).round();
            ui::osd::level(pct / 100.0, &format!("{pct}%"), cx);
            Ok(format!("volume {pct}%"))
        }
        "audio.mute" => {
            let (_, m) = audio::master();
            audio::set_master_mute(!m);
            let st = cx.global::<Keywright>();
            let msg = if m {
                st.tr("Sound on", "Som ligado")
            } else {
                st.tr("Sound muted", "Som silenciado")
            };
            ui::osd::show(msg, cx);
            Ok(msg.into())
        }
        "audio.mic_mute" => {
            let muted = audio::toggle_mic().map_err(ActionError::Failed)?;
            let st = cx.global::<Keywright>();
            let msg = if muted {
                st.tr("Microphone muted", "Microfone silenciado")
            } else {
                st.tr("Microphone on", "Microfone ligado")
            };
            ui::osd::show(msg, cx);
            Ok(msg.into())
        }
        "audio.next_output" => {
            let dev = audio::next_output().map_err(ActionError::Failed)?;
            ui::osd::show(&dev, cx);
            Ok(dev)
        }
        "audio.next_input" => {
            let dev = audio::next_input().map_err(ActionError::Failed)?;
            ui::osd::show(&dev, cx);
            Ok(dev)
        }
        "audio.app_up" | "audio.app_down" | "audio.app_mute" => {
            let st = cx.global::<Keywright>();
            let exe = front_app(st).ok_or_else(|| {
                ActionError::Failed(
                    st.tr("No app in front", "Nenhum app em primeiro plano")
                        .into(),
                )
            })?;
            let step = f32::from(st.settings.audio.step.max(1)) / 100.0;
            let (delta, mute) = match name {
                "audio.app_up" => (step, false),
                "audio.app_down" => (-step, false),
                _ => (0.0, true),
            };
            let label = exe.strip_suffix(".exe").unwrap_or(&exe).to_string();
            let Some((v, muted)) = audio::app_volume(&exe, delta, mute) else {
                let msg = format!(
                    "{label}: {}",
                    st.tr("not playing sound", "não está tocando som")
                );
                ui::osd::show(&msg, cx);
                return Ok(msg);
            };
            let pct = (v * 100.0).round();
            if muted {
                let msg = format!("{label}: {}", st.tr("muted", "silenciado"));
                ui::osd::show(&msg, cx);
                Ok(msg)
            } else {
                ui::osd::level(pct / 100.0, &format!("{label} {pct}%"), cx);
                Ok(format!("{label} {pct}%"))
            }
        }
        "audio.solo" => {
            let undo = cx.default_global::<SoloMuted>().0.take();
            let st = cx.global::<Keywright>();
            if let Some(ids) = undo {
                audio::unmute_sessions(&ids);
                let msg = st.tr(
                    "All apps can be heard again",
                    "Todos os apps voltaram a tocar",
                );
                ui::osd::show(msg, cx);
                return Ok(msg.into());
            }
            let exe = front_app(st).ok_or_else(|| {
                ActionError::Failed(
                    st.tr("No app in front", "Nenhum app em primeiro plano")
                        .into(),
                )
            })?;
            let label = exe.strip_suffix(".exe").unwrap_or(&exe).to_string();
            let msg = format!("{} {label}", st.tr("Only hearing", "Ouvindo só"));
            let ids = audio::solo(&exe);
            cx.default_global::<SoloMuted>().0 = Some(ids);
            ui::osd::show(&msg, cx);
            Ok(msg)
        }
        "media.play_pause" | "media.next" | "media.previous" => {
            let vk = match name {
                "media.next" => 0xB0,     // VK_MEDIA_NEXT_TRACK
                "media.previous" => 0xB1, // VK_MEDIA_PREV_TRACK
                _ => 0xB3,                // VK_MEDIA_PLAY_PAUSE
            };
            keywright_input_win::send::tap_vk(vk, 1);
            Ok(name.into())
        }
        "shelf.toggle" => {
            ui::shelf::toggle(cx);
            Ok("shelf".into())
        }
        "awake.toggle" => {
            let st = cx.global_mut::<Keywright>();
            st.awake = !st.awake;
            let flags = if st.awake {
                ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED
            } else {
                ES_CONTINUOUS
            };
            // SAFETY: plain call on the UI thread, which lives as long as
            // the app.
            unsafe {
                SetThreadExecutionState(flags);
            }
            let msg = if st.awake {
                st.tr("Keeping the PC awake", "Mantendo o PC acordado")
            } else {
                st.tr("The PC can sleep again", "O PC pode dormir de novo")
            };
            // Turned off by itself later; turning it on again starts anew.
            let turn = st.bump("awake");
            let hours = st.settings.general.awake_hours;
            if st.awake && hours > 0 {
                cx.spawn(async move |cx| {
                    let time = Duration::from_secs(u64::from(hours) * 3600);
                    cx.background_executor().timer(time).await;
                    cx.update(|cx| {
                        let st = cx.global_mut::<Keywright>();
                        if st.awake && st.current("awake") == turn {
                            st.log.line("keep awake: time is up");
                            let _ = run_action("awake.toggle", cx);
                        }
                    });
                })
                .detach();
            }
            refresh_menu(cx);
            ui::osd::show(msg, cx);
            Ok(msg.into())
        }
        "macro.record_toggle" => {
            let st = cx.global::<Keywright>();
            if !st.settings.macros.enabled {
                return fail(st.tr(
                    "Macros are turned off in Settings",
                    "As macros estão desligadas nas Configurações",
                ));
            }
            if st.recording {
                st.send(Request::StopRecording);
                Ok("recording stopped".into())
            } else {
                st.send(Request::StartRecording {
                    record_moves: st.settings.macros.record_moves,
                    max_seconds: st.settings.macros.max_seconds,
                });
                Ok("recording started".into())
            }
        }
        "macro.play_last" => {
            let st = cx.global::<Keywright>();
            let name = st.last_macro.clone();
            match name {
                Some(n) => play_macro(&n, cx),
                None => fail(st.tr("No macro recorded yet", "Nenhuma macro gravada ainda")),
            }
        }
        "macro.stop" => {
            cx.global::<Keywright>().send(Request::AbortPlayback);
            Ok("stopped".into())
        }
        "window.toggle_topmost" => {
            let h = active_window(cx)?;
            let on = winutil::toggle_topmost(h);
            let st = cx.global::<Keywright>();
            if st.settings.windows.topmost_border {
                winutil::set_border_color(h, on.then_some(ui::theme::accent_rgb()));
            }
            let msg = if on {
                st.tr("Always on top", "Sempre visível")
            } else {
                st.tr("Normal window", "Janela normal")
            };
            ui::osd::show(msg, cx);
            Ok(msg.into())
        }
        "window.ghost" => {
            let h = active_window(cx)?;
            let st = cx.global_mut::<Keywright>();
            let raw = winutil::to_raw(h);
            let msg = if let Some(i) = st.ghosts.iter().position(|(w, _)| *w == raw) {
                let (_, g) = st.ghosts.remove(i);
                winutil::unghost(h, g);
                st.tr("Normal window", "Janela normal")
            } else {
                let g = winutil::ghost(h, st.settings.windows.ghost_opacity);
                st.ghosts.push((raw, g));
                st.tr(
                    "Ghost window: clicks pass through. Restore from the tray menu.",
                    "Janela fantasma: os cliques atravessam. Restaure pelo menu da bandeja.",
                )
            };
            ui::osd::show(msg, cx);
            refresh_menu(cx);
            Ok(msg.into())
        }
        "window.unghost_all" => {
            let n = unghost_all(cx);
            refresh_menu(cx);
            let st = cx.global::<Keywright>();
            let msg = if st.pt() {
                keywright_core::text::count(n, "janela restaurada", "janelas restauradas")
            } else {
                keywright_core::text::count(n, "window restored", "windows restored")
            };
            ui::osd::show(&msg, cx);
            Ok(msg)
        }
        "window.maximize_in_zone" => {
            let h = active_window(cx)?;
            if winutil::is_maximized(h) {
                winutil::restore(h);
                Ok("restored".into())
            } else {
                winutil::maximize(h);
                Ok("maximized".into())
            }
        }
        "window.minimize" => {
            let h = active_window(cx)?;
            winutil::minimize(h);
            Ok("minimized".into())
        }
        "window.center" | "window.almost_maximize" => {
            let h = active_window(cx)?;
            if winutil::is_maximized(h) {
                winutil::restore(h);
            }
            let work = winutil::work_area_of(h);
            let target = if name == "window.center" {
                zones::centered(winutil::visible_rect(h), work)
            } else {
                zones::almost_maximized(work)
            };
            winutil::place_visible(h, target, winutil::frame_margins(h), true);
            Ok("placed".into())
        }
        "window.monitor_next" | "window.monitor_prev" => {
            let h = active_window(cx)?;
            let mons = winutil::monitors();
            if mons.len() < 2 {
                return fail(
                    cx.global::<Keywright>()
                        .tr("Only one screen", "Só há uma tela"),
                );
            }
            let from = winutil::work_area_of(h);
            let i = mons.iter().position(|m| *m == from).unwrap_or(0);
            let n = mons.len();
            let j = if name.ends_with("next") {
                (i + 1) % n
            } else {
                (i + n - 1) % n
            };
            let was_max = winutil::is_maximized(h);
            if was_max {
                winutil::restore(h);
            }
            let r = zones::to_monitor(winutil::visible_rect(h), from, mons[j]);
            winutil::place_visible(h, r, winutil::frame_margins(h), true);
            if was_max {
                winutil::maximize(h);
            }
            Ok(format!("monitor {}", j + 1))
        }
        "window.zone_left" | "window.zone_right" | "window.zone_up" | "window.zone_down" => {
            let dir = match name {
                "window.zone_left" => Dir::Left,
                "window.zone_right" => Dir::Right,
                "window.zone_up" => Dir::Up,
                _ => Dir::Down,
            };
            let h = active_window(cx)?;
            let w = &cx.global::<Keywright>().settings.windows;
            let work = winutil::work_area_of(h);
            let zs = zones::layout(&w.zones, work, w.zone_gap as i32);
            let cur = winutil::visible_rect(h);
            let Some(i) = zones::neighbor_zone(&zs, cur, dir) else {
                return fail("no zone in that direction");
            };
            if winutil::is_maximized(h) {
                winutil::restore(h);
            }
            winutil::place_visible(h, zs[i], winutil::frame_margins(h), true);
            Ok(format!("zone {}", i + 1))
        }
        "expansion.toggle" => {
            let on = {
                let st = cx.global_mut::<Keywright>();
                st.settings.expansion.enabled = !st.settings.expansion.enabled;
                st.settings.expansion.enabled
            };
            save_settings(cx);
            let st = cx.global::<Keywright>();
            let msg = if on {
                st.tr("Text expansion on", "Expansão de texto ligada")
            } else {
                st.tr("Text expansion off", "Expansão de texto desligada")
            };
            ui::osd::show(msg, cx);
            Ok(msg.into())
        }
        "keys.open" => {
            let p = cx.global::<Keywright>().keys_path.clone();
            if !p.exists() {
                if let Some(d) = p.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                let _ = std::fs::write(&p, DEFAULT_KEYS_TOML);
            }
            shell::open(&p);
            Ok(p.display().to_string())
        }
        "snippets.open" => {
            let p = cx.global::<Keywright>().snippets_path();
            if !p.exists() {
                save_snippets(cx);
            }
            shell::open(&p);
            Ok(p.display().to_string())
        }
        "config.open" => {
            let d = cx.global::<Keywright>().dirs.config.clone();
            let _ = std::fs::create_dir_all(&d);
            shell::open(&d);
            Ok(d.display().to_string())
        }
        "data.open" => {
            let d = cx.global::<Keywright>().dirs.data.clone();
            let _ = std::fs::create_dir_all(&d);
            shell::open(&d);
            Ok(d.display().to_string())
        }
        "log.open" => {
            let p = cx.global::<Keywright>().log.path().to_path_buf();
            shell::open(&p);
            Ok(p.display().to_string())
        }
        "autostart.toggle" => {
            let on = autostart::is_on();
            autostart::set(!on).map_err(ActionError::Failed)?;
            refresh_menu(cx);
            Ok(if on { "autostart off" } else { "autostart on" }.into())
        }
        _ => Err(ActionError::Unknown),
    }
}

/// Types text into the window that was active before a popup.
pub fn insert_text(text: &str, target: Option<isize>, cx: &mut App) {
    let st = cx.global::<Keywright>();
    st.clip
        .write(Content::Text(text.to_string()), None, true, target);
}

/// The active window, if Keywright may move it.
fn active_window(cx: &App) -> Result<HWND, ActionError> {
    let st = cx.global::<Keywright>();
    match winutil::foreground() {
        Some(h) if !winutil::is_shell(h) && winutil::is_usable(h) => {
            if winutil::pid(h) == std::process::id() {
                return fail(st.tr("No active window", "Nenhuma janela ativa"));
            }
            if !winutil::can_control(h) {
                return fail(st.tr(
                    "That window runs as administrator",
                    "Essa janela roda como administrador",
                ));
            }
            Ok(h)
        }
        _ => fail(st.tr("No active window", "Nenhuma janela ativa")),
    }
}

/// Reloads the Start menu app list when it is missing or old.
pub fn refresh_apps(cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    if st.apps_loaded.is_none_or(|t| t.elapsed() > APPS_MAX_AGE) {
        st.apps_loaded = Some(Instant::now());
        launch::load_apps(st.events.clone());
    }
}

pub fn play_macro(name: &str, cx: &mut App) -> Result<String, ActionError> {
    let st = cx.global_mut::<Keywright>();
    let Some(m) = st.macros.get(name).cloned() else {
        return fail(format!("no macro named `{name}`"));
    };
    if st.recording {
        return fail(st.tr("Stop the recording first", "Pare a gravação primeiro"));
    }
    st.playing = true;
    st.last_macro = Some(name.to_string());
    st.send(Request::Play(m));
    ui::pill::sync(cx);
    Ok(format!("playing {name}"))
}

pub fn delete_macro(name: &str, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    st.macros.remove(name);
    if st.last_macro.as_deref() == Some(name) {
        st.last_macro = st.macros.macros.last().map(|m| m.name.clone());
    }
    let action = format!("macro.play:{name}");
    let changed = st.settings.forget_action(&action);
    schedule_save(Saved::Macros, cx);
    if changed {
        save_settings(cx);
    }
}

/// Renames a macro (and its shortcut). Returns false when the name is taken.
pub fn rename_macro(old: &str, new: &str, cx: &mut App) -> bool {
    let new = new.trim();
    let st = cx.global_mut::<Keywright>();
    let taken = |m: &Macro| !m.name.eq_ignore_ascii_case(old);
    if new.is_empty() || st.macros.get(new).is_some_and(taken) {
        return false;
    }
    let Some(mut m) = st.macros.get(old).cloned() else {
        return false;
    };
    st.macros.remove(old);
    m.name = new.to_string();
    st.macros.put(m);
    if st.last_macro.as_deref() == Some(old) {
        st.last_macro = Some(new.to_string());
    }
    let (from, to) = (format!("macro.play:{old}"), format!("macro.play:{new}"));
    let changed = st.settings.rename_action(&from, &to);
    schedule_save(Saved::Macros, cx);
    if changed {
        save_settings(cx);
    }
    true
}

/// Changes a macro in place (speed, repeat, steps).
pub fn update_macro(name: &str, cx: &mut App, f: impl FnOnce(&mut Macro)) {
    let st = cx.global_mut::<Keywright>();
    if let Some(mut m) = st.macros.get(name).cloned() {
        f(&mut m);
        st.macros.put(m);
        schedule_save(Saved::Macros, cx);
    }
}

/// Sets (or clears, with None) the shortcut of an action.
pub fn set_shortcut(action: &str, keys: Option<String>, cx: &mut App) {
    update_settings(cx, |s| {
        // A new combination keeps the app it was limited to, if it can.
        let app = s
            .shortcuts
            .iter()
            .find(|x| x.action == action)
            .map(|x| x.app.clone())
            .unwrap_or_default();
        s.shortcuts.retain(|x| x.action != action);
        if let Some(k) = keys {
            let hyper = keywright_core::keyboard::Chord::parse(&k).is_ok_and(|c| c.is_hyper());
            let app = if hyper { app } else { String::new() };
            // One action per chord (in the same app): the new binding wins.
            s.shortcuts.retain(|x| !(x.keys == k && x.app == app));
            s.shortcuts.push(Shortcut {
                app,
                ..Shortcut::new(&k, action)
            });
        }
    });
}

/// Limits an action's shortcut to one app (exe name), or "" for everywhere.
pub fn set_shortcut_app(action: &str, app: &str, cx: &mut App) {
    let app = app.trim().to_lowercase();
    update_settings(cx, move |s| {
        for x in s.shortcuts.iter_mut().filter(|x| x.action == action) {
            x.app = app.clone();
        }
    });
}

/// Adds or replaces a launcher. Returns its id.
pub fn save_launcher(mut l: Launcher, cx: &mut App) -> String {
    let st = cx.global_mut::<Keywright>();
    if l.id.is_empty() {
        let mut n = st.settings.launchers.len() + 1;
        while st
            .settings
            .launchers
            .iter()
            .any(|x| x.id == format!("app{n}"))
        {
            n += 1;
        }
        l.id = format!("app{n}");
    }
    let id = l.id.clone();
    update_settings(cx, move |s| {
        match s.launchers.iter_mut().find(|x| x.id == l.id) {
            Some(x) => *x = l,
            None => s.launchers.push(l),
        }
    });
    id
}

pub fn delete_launcher(id: &str, cx: &mut App) {
    let action = format!("launch:{id}");
    let id = id.to_string();
    update_settings(cx, move |s| {
        s.launchers.retain(|l| l.id != id);
        s.forget_action(&action);
    });
}

/// Whether a file holds something else than our own last save. A file that is
/// gone (for a moment, when an editor replaces it) counts as no change: what
/// is running stays, and the next change writes it again.
fn changed(path: &Path, written: Option<&str>) -> bool {
    match files::read_text(path) {
        Ok(None) => false,
        Ok(Some(text)) => written != Some(text.as_str()),
        Err(_) => true,
    }
}

/// Re-reads one config file. On error the running config stays (D-009).
fn reload(which: Cfg, announce: bool, cx: &mut App) -> Result<(), String> {
    let st = cx.global_mut::<Keywright>();
    let result = match which {
        Cfg::Keys => {
            if st.settings.keyboard.advanced_file {
                apply_keyboard(cx);
                let st = cx.global::<Keywright>();
                match st.keyboard_problems.first() {
                    Some(e) => Err(e.clone()),
                    None => Ok(()),
                }
            } else {
                Ok(())
            }
        }
        Cfg::Settings => {
            let path = st.settings_path();
            if !changed(&path, st.settings_written.as_deref()) {
                st.solved(which);
                return Ok(());
            }
            let c = files::read_checked(&path, Settings::from_toml);
            let parsed = match (c.problem, c.value) {
                (Some(e), _) => Err(e),
                (None, Some(s)) => Ok(s),
                (None, None) => return Ok(()),
            };
            match parsed {
                Ok(s) => {
                    st.settings = s;
                    apply_settings(cx);
                    // In advanced mode the keymap comes from keys.toml; if that
                    // file is broken, say so instead of reporting success
                    // (both files can change in the same batch).
                    let st = cx.global::<Keywright>();
                    match st.keyboard_problems.first() {
                        Some(e) if st.settings.keyboard.advanced_file => Err(e.clone()),
                        _ => Ok(()),
                    }
                }
                Err(e) => Err(e),
            }
        }
        Cfg::Snippets => {
            let path = st.snippets_path();
            if !changed(&path, st.snippets_written.as_deref()) {
                st.solved(which);
                return Ok(());
            }
            match load_snippets(&path) {
                (_, Some(e)) => Err(e),
                (list, None) => {
                    st.snippets = list;
                    let opts = expansion_options(&st.settings, &st.snippets);
                    st.send(Request::SetExpansion(opts));
                    Ok(())
                }
            }
        }
    };
    let st = cx.global_mut::<Keywright>();
    match &result {
        Ok(()) => {
            st.solved(which);
            st.log.line(&format!("config reloaded: {which:?}"));
            if announce && st.settings.general.notify_reload {
                st.tray
                    .balloon(Balloon::Info, "Keywright", st.tray_text.config_reloaded);
            }
        }
        Err(e) => {
            st.log.line(&format!("config error (previous kept): {e}"));
            st.tray
                .balloon(Balloon::Error, st.tray_text.config_error_title, e);
            st.solved(which);
            st.config_problems.push((which, e.clone()));
        }
    }
    refresh_menu(cx);
    cx.refresh_windows();
    result
}

/// Pushes the current settings to every part of the app.
fn apply_settings(cx: &mut App) {
    // First: the accent is part of what the input thread draws with.
    let settings = cx.global::<Keywright>().settings.clone();
    ui::theme::apply(&settings, cx);
    let st = cx.global_mut::<Keywright>();
    st.send(Request::SetWindows(window_options(&st.settings)));
    st.send(Request::SetExpansion(expansion_options(
        &st.settings,
        &st.snippets,
    )));
    st.send(Request::SetRing(ring_options(&st.settings)));
    let listen = st.settings.clipboard.enabled || st.queue.is_active();
    hidden::listen_clipboard(st.hwnd, listen);
    let max = st.settings.clipboard.max_items as usize;
    for b in st.history.trim(max) {
        st.store.delete_blob(&b);
    }
    let lang = pick_lang(&st.settings.general.language);
    if lang != st.lang {
        st.lang = lang;
        st.t = ui::text::text(lang);
        st.tray_text = strings(lang);
        let (p, s) = (st.paused, st.tray_text);
        st.tray.update(p, s);
    }
    apply_keyboard(cx);
    watching::sync(cx);
    refresh_menu(cx);
    cx.refresh_windows();
}

/// Writes settings.toml and applies it.
pub fn save_settings(cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    st.settings = std::mem::take(&mut st.settings).normalized();
    let text = st.settings.to_toml();
    let path = st.settings_path();
    match files::write(&path, text.as_bytes()) {
        Ok(()) => st.settings_written = Some(text),
        Err(e) => st.log.line(&format!("could not save settings: {e}")),
    }
    schedule_save(Saved::Good, cx);
    apply_settings(cx);
}

/// Writes the current keyboard profile to keys.toml so it can be edited by
/// hand (advanced mode). An existing file is kept as keys.toml.bak.
pub fn export_keys(cx: &mut App) -> Result<PathBuf, String> {
    let st = cx.global::<Keywright>();
    let (text, _, _) = keyboard::keys_toml(&st.settings.keyboard, &st.settings.shortcuts);
    let p = st.keys_path.clone();
    if let Some(d) = p.parent() {
        std::fs::create_dir_all(d).map_err(|e| e.to_string())?;
    }
    if p.exists() {
        std::fs::copy(&p, p.with_extension("toml.bak")).map_err(|e| e.to_string())?;
    }
    files::write(&p, text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(p)
}

/// Makes an output device the default one, off the UI thread.
pub fn set_default_output(id: String, name: String, cx: &mut App) {
    let events = cx.global::<Keywright>().events.clone();
    shell::run(move || {
        let msg = match audio::set_default_output(&id) {
            Ok(()) => name,
            Err(e) => format!("{name}: {e}"),
        };
        let _ = events.unbounded_send(Event::Toast(msg));
    });
}

/// Changes settings through a closure, then saves and applies them.
pub fn update_settings(cx: &mut App, f: impl FnOnce(&mut Settings)) {
    f(&mut cx.global_mut::<Keywright>().settings);
    save_settings(cx);
}

/// Shows a look while a slider moves; [`save_settings`] keeps it.
pub fn preview_look(cx: &mut App, f: impl FnOnce(&mut keywright_core::look::LookCfg)) {
    let s = &mut cx.global_mut::<Keywright>().settings;
    f(&mut s.look);
    s.look.normalize();
    let settings = s.clone();
    ui::theme::apply(&settings, cx);
    cx.refresh_windows();
}

/// Writes snippets.toml from the in-app list and applies it.
pub fn save_snippets(cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    let file = SnippetFile {
        schema_version: 1,
        snippets: st.snippets.clone(),
    };
    let text = file.to_toml();
    let p = st.snippets_path();
    match files::write(&p, text.as_bytes()) {
        Ok(()) => st.snippets_written = Some(text),
        Err(e) => st.log.line(&format!("could not save snippets: {e}")),
    }
    schedule_save(Saved::Good, cx);
    let st = cx.global::<Keywright>();
    let opts = expansion_options(&st.settings, &st.snippets);
    st.send(Request::SetExpansion(opts));
    cx.refresh_windows();
}

/// Changes the snippet list through a closure, then saves it.
pub fn update_snippets(cx: &mut App, f: impl FnOnce(&mut Vec<Snippet>)) {
    f(&mut cx.global_mut::<Keywright>().snippets);
    save_snippets(cx);
}

/// Imports an Espanso match file into snippets.toml. Returns (added, skipped).
pub fn import_espanso(path: &Path, cx: &mut App) -> Result<(usize, usize), String> {
    let files = yaml_files(path);
    if files.is_empty() {
        return Err(format!("no .yml files in {}", path.display()));
    }
    let st = cx.global_mut::<Keywright>();
    let (mut added, mut skipped) = (0, 0);
    for f in files {
        let yaml = std::fs::read_to_string(&f).map_err(|e| format!("{}: {e}", f.display()))?;
        let (found, s) = snippets::import_espanso(&yaml);
        skipped += s;
        for s in found {
            if st.snippets.iter().any(|e| e.trigger == s.trigger) {
                skipped += 1;
            } else {
                st.snippets.push(s);
                added += 1;
            }
        }
    }
    st.log
        .line(&format!("espanso import: {added} added, {skipped} skipped"));
    save_snippets(cx);
    Ok((added, skipped))
}

/// The .yml/.yaml files of a file or folder (folders up to 4 levels deep).
fn yaml_files(path: &Path) -> Vec<PathBuf> {
    fn walk(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
        let Ok(rd) = std::fs::read_dir(dir) else {
            return;
        };
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() {
                if depth < 4 {
                    walk(&p, depth + 1, out);
                }
            } else if p
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("yml") || x.eq_ignore_ascii_case("yaml"))
            {
                out.push(p);
            }
        }
    }
    let mut out = Vec::new();
    if path.is_dir() {
        walk(path, 0, &mut out);
        out.sort();
    } else if path.is_file() {
        out.push(path.to_path_buf());
    }
    out
}

/// Espanso's match folder for this user, when it exists.
pub fn espanso_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    let dir = PathBuf::from(appdata).join("espanso").join("match");
    dir.is_dir().then_some(dir)
}

fn on_clipboard(r: clip::Read, cx: &mut App) {
    let queued = cx.global::<Keywright>().queue.is_active();
    if queued && let clip::Read::Skipped(why) = &r {
        let why = why.text(cx.global::<Keywright>().pt());
        tasks::queue_skipped(&why, cx);
    }
    let st = cx.global_mut::<Keywright>();
    let now = now_secs();
    if !keeps_history(st) {
        // Read only for the paste sequence: nothing goes to the history.
        if queued && let clip::Read::Got(c) = r {
            tasks::queue_add(c.content, c.png, cx);
        }
        return;
    }
    match r {
        clip::Read::Got(mut c) => {
            let png = queued.then(|| c.png.clone()).flatten();
            if let Some(png) = c.png.take() {
                match st.store.save_blob(&png) {
                    Ok(id) => {
                        if let Content::Image { blob, .. } = &mut c.content {
                            *blob = id;
                        }
                    }
                    Err(e) => {
                        st.last_capture = Some((now, Err(Why::NotSaved(e))));
                        return;
                    }
                }
            }
            let what = (c.content.kind(), c.source.clone());
            let max = st.settings.clipboard.max_items as usize;
            let copy = queued.then(|| c.content.clone());
            let (_, gone) = st.history.push(c.content, now, c.source, max);
            for b in gone {
                st.store.delete_blob(&b);
            }
            st.last_capture = Some((now, Ok(what)));
            if let Some(content) = copy {
                tasks::queue_add(content, png, cx);
            }
            schedule_save(Saved::History, cx);
            tasks::read_images(cx);
            cx.refresh_windows();
        }
        clip::Read::Skipped(why) => {
            st.last_capture = Some((now, Err(why)));
        }
        clip::Read::Nothing => {}
    }
}

/// Pastes a history item into the window the popup was opened from (or only
/// copies it, when the settings say so).
pub fn pick_clip(id: u64, plain: bool, cx: &mut App) {
    let paste = cx.global::<Keywright>().settings.clipboard.paste_on_pick;
    use_clip(id, plain, paste, cx);
}

/// Puts a history item on the clipboard, with its formatting, and nothing
/// else.
pub fn copy_clip(id: u64, cx: &mut App) {
    use_clip(id, false, false, cx);
}

fn use_clip(id: u64, plain: bool, paste: bool, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    let Some(item) = st.history.get(id).cloned() else {
        return;
    };
    let png = match &item.content {
        Content::Image { blob, .. } => match st.store.load_blob(blob) {
            Some(p) => Some(p),
            None => {
                st.log.line("image is missing from the vault");
                let msg = st.tr("That picture is gone", "Essa imagem não existe mais");
                ui::osd::show(msg, cx);
                return;
            }
        },
        _ => None,
    };
    let max = st.settings.clipboard.max_items as usize;
    let target = st.prev_foreground.take().filter(|_| paste);
    let _ = st
        .history
        .push(item.content.clone(), now_secs(), item.source, max);
    st.clip.write(item.content, png, plain, target);
    schedule_save(Saved::History, cx);
    ui::close(Popup::Clipboard, cx);
}

/// Pastes a part of a text chosen in the preview. The part becomes an item
/// of its own.
pub fn paste_part(text: String, cx: &mut App) {
    let target = cx.global_mut::<Keywright>().prev_foreground.take();
    remember_text(&text, cx);
    insert_text(&text, target, cx);
    ui::close(Popup::Clipboard, cx);
}

/// Pastes an item reformatted ("Paste as": table, list...).
pub fn pick_clip_as(id: u64, format: &str, cx: &mut App) {
    paste_converted(id, cx, |t| keywright_core::text::paste_as(format, t));
}

/// Puts transformed text of an item on the clipboard and pastes it.
pub fn pick_clip_transformed(id: u64, transform: &str, cx: &mut App) {
    paste_converted(id, cx, |t| keywright_core::text::transform(transform, t));
}

fn paste_converted(id: u64, cx: &mut App, convert: impl FnOnce(&str) -> String) {
    let st = cx.global_mut::<Keywright>();
    let Some(text) = st
        .history
        .get(id)
        .and_then(|i| i.content.text())
        .map(str::to_string)
    else {
        return;
    };
    let out = convert(&text);
    let target = st.prev_foreground.take();
    let paste = st.settings.clipboard.paste_on_pick;
    st.clip.write(
        Content::Text(out),
        None,
        true,
        if paste { target } else { None },
    );
    ui::close(Popup::Clipboard, cx);
}

/// Copies text Keywright read from the screen. Unlike our other writes it is
/// new to the user, so it joins the history under the same rules as a copy.
pub fn copy_new_text(text: String, cx: &mut App) {
    remember_text(&text, cx);
    if cx.global::<Keywright>().queue.is_active() {
        tasks::queue_add(Content::Text(text.clone()), None, cx);
    }
    copy_content(Content::Text(text), cx);
}

/// Adds a text made inside Keywright to the history, which does not watch
/// its own copies.
fn remember_text(text: &str, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    let private =
        st.settings.clipboard.skip_sensitive && keywright_core::clip::sensitive(text).is_some();
    if keeps_history(st) && !private {
        let max = st.settings.clipboard.max_items as usize;
        let source = Some("keywright.exe".to_string());
        let (_, gone) = st
            .history
            .push(Content::Text(text.to_string()), now_secs(), source, max);
        for b in gone {
            st.store.delete_blob(&b);
        }
        schedule_save(Saved::History, cx);
    }
}

/// Copies arbitrary content (shelf files, search paths).
pub fn copy_content(content: Content, cx: &mut App) {
    cx.global::<Keywright>()
        .clip
        .write(content, None, false, None);
}

pub fn toggle_pin(id: u64, cx: &mut App) {
    cx.global_mut::<Keywright>().history.toggle_pin(id);
    schedule_save(Saved::History, cx);
}

pub fn remove_clip(id: u64, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    for b in st.history.remove(id) {
        st.store.delete_blob(&b);
    }
    schedule_save(Saved::History, cx);
}

pub fn shelf_add(paths: Vec<String>, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    for p in paths {
        if !st.shelf.contains(&p) {
            st.shelf.push(p);
        }
    }
    schedule_save(Saved::Shelf, cx);
}

pub fn shelf_remove(path: &str, cx: &mut App) {
    cx.global_mut::<Keywright>().shelf.retain(|p| p != path);
    schedule_save(Saved::Shelf, cx);
}

pub fn shelf_clear(cx: &mut App) {
    cx.global_mut::<Keywright>().shelf.clear();
    schedule_save(Saved::Shelf, cx);
}

pub fn search(query: &str, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    if query.trim().is_empty() {
        st.search_results.clear();
        return;
    }
    let max = st.settings.everything.max_results;
    let q = if st.settings.everything.match_path && !query.contains("path:") {
        format!("path:{query}")
    } else {
        query.to_string()
    };
    st.everything_running = everything::query(st.hwnd, &q, max);
}

/// Exports settings, snippets and macros to one file (no clipboard data).
pub fn export_backup(path: &Path, cx: &mut App) -> Result<(), String> {
    let st = cx.global::<Keywright>();
    let backup = json!({
        "keywright_backup": 1,
        "version": keywright_core::VERSION,
        "settings": st.settings.to_toml(),
        "snippets": SnippetFile { schema_version: 1, snippets: st.snippets.clone() }.to_toml(),
        "macros": serde_json::to_value(&st.macros).unwrap_or(Value::Null),
    });
    let text = serde_json::to_string_pretty(&backup).map_err(|e| e.to_string())?;
    files::write(path, text.as_bytes()).map_err(|e| e.to_string())
}

fn profiles_dir(cx: &App) -> PathBuf {
    cx.global::<Keywright>().dirs.config.join("profiles")
}

/// Saved profile names, sorted.
pub fn list_profiles(cx: &App) -> Vec<String> {
    let files = std::fs::read_dir(profiles_dir(cx))
        .map(|rd| {
            rd.filter_map(Result::ok)
                .map(|e| e.file_name().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    keywright_core::profiles::names(files)
}

/// Saves the current settings as a profile (replacing one with that name).
pub fn save_profile(name: &str, cx: &mut App) -> Result<(), String> {
    let file = keywright_core::profiles::file_name(name)?;
    let name = name.trim().to_string();
    let dir = profiles_dir(cx);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    // Reuse the spelling of an existing profile with the same name.
    let name = list_profiles(cx)
        .into_iter()
        .find(|n| n.eq_ignore_ascii_case(&name))
        .unwrap_or(name);
    let file = keywright_core::profiles::file_name(&name).unwrap_or(file);
    cx.global_mut::<Keywright>().settings.general.profile = name;
    save_settings(cx);
    let text = cx.global::<Keywright>().settings.to_toml();
    files::write(&dir.join(file), text.as_bytes()).map_err(|e| e.to_string())
}

/// Switches to a saved profile.
pub fn load_profile(name: &str, cx: &mut App) -> Result<String, String> {
    let file = keywright_core::profiles::file_name(name)?;
    let path = profiles_dir(cx).join(file);
    let text = files::read_text(&path)?.ok_or_else(|| format!("no profile \"{name}\""))?;
    let mut s = Settings::from_toml(&text).map_err(|e| format!("profile \"{name}\": {e}"))?;
    s.general.profile = name.trim().to_string();
    let st = cx.global_mut::<Keywright>();
    // Saved styles belong to the user, not to a profile.
    s.styles = std::mem::take(&mut st.settings.styles);
    st.settings = s;
    save_settings(cx);
    let msg = format!(
        "{} {}",
        if cx.global::<Keywright>().lang == Lang::Pt {
            "Perfil:"
        } else {
            "Profile:"
        },
        name.trim()
    );
    ui::osd::show(&msg, cx);
    Ok(msg)
}

/// Puts a style on. What was there can be put back (Appearance page): trying
/// several styles in a row still leads back to a mix that has no name.
pub fn wear(look: LookCfg, mode: String, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    let s = &st.settings;
    let now = (s.look.clone(), s.general.theme.clone());
    if now.0 == look && now.1 == mode {
        return;
    }
    // Back at the one kept, or leaving one without a name: this one counts.
    let kept = match &st.look_before {
        Some(b) => (&b.0, &b.1) != (&look, &mode) && look::known(&now.0, &now.1, &s.styles),
        None => false,
    };
    if !kept {
        st.look_before = Some(now);
    }
    update_settings(cx, |s| {
        s.look = look;
        s.general.theme = mode;
    });
}

/// Undoes the last changes of style.
pub fn wear_before(cx: &mut App) {
    let Some((look, mode)) = cx.global_mut::<Keywright>().look_before.take() else {
        return;
    };
    update_settings(cx, |s| {
        s.look = look;
        s.general.theme = mode;
    });
}

/// Deletes a saved profile file. The current settings stay as they are.
pub fn delete_profile(name: &str, cx: &mut App) -> Result<(), String> {
    let file = keywright_core::profiles::file_name(name)?;
    std::fs::remove_file(profiles_dir(cx).join(file)).map_err(|e| e.to_string())?;
    if cx
        .global::<Keywright>()
        .settings
        .general
        .profile
        .eq_ignore_ascii_case(name.trim())
    {
        update_settings(cx, |s| s.general.profile.clear());
    }
    Ok(())
}

/// What a restored backup took the place of.
pub struct Before {
    settings: Settings,
    snippets: Vec<Snippet>,
    macros: Library,
}

/// Puts back what was there before the last restored backup.
pub fn undo_import(cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    let Some(b) = st.before_import.take() else {
        return;
    };
    st.macros = b.macros;
    st.snippets = b.snippets;
    st.settings = b.settings;
    schedule_save(Saved::Macros, cx);
    save_snippets(cx);
    save_settings(cx);
}

/// The encrypted files cannot be opened (another PC, a new Windows
/// account): puts them aside and begins again.
pub fn start_over(cx: &mut App) -> Result<(), String> {
    let st = cx.global_mut::<Keywright>();
    st.store.start_over()?;
    st.log.line("vault: the old files were set aside; new key");
    for w in [Saved::History, Saved::Macros, Saved::Shelf, Saved::Desks] {
        schedule_save(w, cx);
    }
    cx.refresh_windows();
    Ok(())
}

/// Restores a backup made by [`export_backup`].
pub fn import_backup(path: &Path, cx: &mut App) -> Result<(), String> {
    let text = files::read_text(path)?.ok_or("the file is not there")?;
    let v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    if v.get("keywright_backup").is_none() {
        return Err("this is not a Keywright backup".into());
    }
    let settings = v
        .get("settings")
        .and_then(Value::as_str)
        .map(Settings::from_toml)
        .transpose()?;
    let snips = v
        .get("snippets")
        .and_then(Value::as_str)
        .map(SnippetFile::from_toml)
        .transpose()?;
    let macros: Option<Library> = v
        .get("macros")
        .cloned()
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| e.to_string())?;
    let st = cx.global_mut::<Keywright>();
    st.before_import = Some(Before {
        settings: st.settings.clone(),
        snippets: st.snippets.clone(),
        macros: st.macros.clone(),
    });
    if let Some(m) = macros {
        st.macros = m;
        schedule_save(Saved::Macros, cx);
    }
    if let Some(f) = snips {
        cx.global_mut::<Keywright>().snippets = f.snippets;
        save_snippets(cx);
    }
    if let Some(s) = settings {
        cx.global_mut::<Keywright>().settings = s;
        save_settings(cx);
    }
    Ok(())
}

/// Writes a vault file a moment after the last change.
pub fn schedule_save(what: Saved, cx: &mut App) {
    let key = format!("save:{what:?}");
    let g = cx.global_mut::<Keywright>().bump(&key);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(SAVE_DEBOUNCE).await;
        cx.update(|cx| {
            let st = cx.global_mut::<Keywright>();
            if st.current(&key) == g {
                save_now(what, st);
            }
        });
    })
    .detach();
}

fn save_now(what: Saved, st: &mut Keywright) {
    let r = match what {
        Saved::History => st.store.save(store::HISTORY, &st.history),
        Saved::Macros => st.store.save(store::MACROS, &st.macros),
        Saved::Shelf => st.store.save(store::SHELF, &st.shelf),
        Saved::Desks => st.store.save(store::DESKS, &st.desks),
        Saved::Usage => st.store.save(store::USAGE, &st.usage),
        Saved::Good => {
            for (path, text) in [
                (st.settings_path(), &st.settings_written),
                (st.snippets_path(), &st.snippets_written),
            ] {
                if let Some(t) = text {
                    files::keep_good(&path, t);
                }
            }
            Ok(())
        }
    };
    if let Err(e) = r {
        st.log.line(&format!("could not save {what:?}: {e}"));
    }
    for e in st.store.take_errors() {
        st.log.line(&e);
    }
}

/// Sessions muted by `audio.solo`, to unmute them on the next run.
#[derive(Default)]
struct SoloMuted(Option<Vec<String>>);

impl Global for SoloMuted {}

/// Exe of the app the user is working in: the foreground window, or the
/// one that was in front before our palette opened.
fn front_app(st: &Keywright) -> Option<String> {
    let me = std::process::id();
    let fg = winutil::foreground()
        .filter(|h| winutil::pid(*h) != me)
        .or_else(|| st.prev_foreground.map(winutil::from_raw))?;
    winutil::exe_of(fg)
}

/// Brings every ghost window back; returns how many were still open.
fn unghost_all(cx: &mut App) -> usize {
    let list = std::mem::take(&mut cx.global_mut::<Keywright>().ghosts);
    let mut n = 0;
    for (raw, g) in list {
        let h = winutil::from_raw(raw);
        if winutil::exists(h) {
            winutil::unghost(h, g);
            n += 1;
        }
    }
    n
}

fn quit_app(cx: &mut App) {
    shut_down(cx);
    cx.quit();
}

/// Everything that must happen before the process ends. Runs from `quit_app`
/// and again from GPUI's quit callback, which is the only code that still
/// runs when Windows signs out or shuts down: GPUI answers WM_ENDSESSION by
/// running that callback and exiting at once.
fn shut_down(cx: &mut App) {
    if std::mem::replace(&mut cx.global_mut::<Keywright>().stopped, true) {
        return;
    }
    super::dragout::clean_temp();
    // A ghost left behind would stay unclickable after we are gone, and
    // sounds lowered for a call would stay low.
    unghost_all(cx);
    if let Some(call) = cx.global_mut::<Keywright>().in_call.take() {
        audio::unduck(&call.ducked);
    }
    // Windows remembers a mute, and the way back ends with this process.
    if let Some(ids) = cx.default_global::<SoloMuted>().0.take() {
        audio::unmute_sessions(&ids);
    }
    let st = cx.global_mut::<Keywright>();
    for w in [
        Saved::History,
        Saved::Macros,
        Saved::Shelf,
        Saved::Desks,
        Saved::Usage,
        Saved::Good,
    ] {
        save_now(w, st);
    }
    st.store.flush();
    for e in st.store.take_errors() {
        st.log.line(&e);
    }
    if st.awake {
        // SAFETY: plain call.
        unsafe {
            SetThreadExecutionState(ES_CONTINUOUS);
        }
    }
    let hwnd = st.hwnd;
    st.hotkeys.clear(hwnd);
    if let Some(input) = st.input.take() {
        input.stop();
    }
    st.log.line("stop");
    st.tray.remove();
    crash::clean_exit(&st.dirs.data);
    hidden::destroy(st.hwnd);
}
