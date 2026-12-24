//! Commands that take a while or need the network: paste in sequence, saved
//! desks, the connection check, the DNS switch, text from the screen and
//! the usage summary. The slow part runs on a thread and comes back to the
//! app as [`Event::Task`].

use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use gpui_kit::*;
use keywright_core::clip::Content;
use keywright_core::desks::{self, Desk};
use keywright_core::settings::Settings;
use keywright_core::text::count as amount;
use keywright_core::usage::Via;
use keywright_core::zones::Rect;
use keywright_core::{diag as model, dns};
use keywright_input_win::winutil;

use super::app::{self, ActionError, Event, Keywright, Saved, fail, now_secs, schedule_save};
use super::{desk, diag, hidden, net, ocr, shell};
use crate::ui;

/// Results of the threads started here.
pub enum Done {
    DeskSaved(Desk),
    DeskRestored(String, desk::Restored),
    Checked(model::Probe),
    /// The choice asked for, and `Ok(false)` when the user said no to
    /// Windows' administrator prompt.
    DnsSet(String, Result<bool, String>),
    ScreenText(Result<Option<String>, ocr::Failed>),
    /// Text read from the history image with this id.
    ImageText(u64, Result<String, ocr::Failed>),
    OcrLanguages(Vec<(String, String)>),
    /// One round of tests of the watched servers.
    Watched(keywright_core::watch::Online, super::live::Round),
}

/// The connection check.
#[derive(Clone, Debug, Default)]
pub enum Check {
    #[default]
    Never,
    Running,
    /// When it ran and what it measured.
    Done(u64, model::Probe),
}

type Ran = Result<String, ActionError>;

pub fn done(d: Done, cx: &mut App) {
    match d {
        Done::DeskSaved(d) => desk_saved(d, cx),
        Done::DeskRestored(name, r) => desk_restored(&name, &r, cx),
        Done::Checked(p) => {
            let st = cx.global_mut::<Keywright>();
            st.check = Check::Done(now_secs(), p);
        }
        Done::DnsSet(id, r) => dns_done(&id, r, cx),
        Done::ScreenText(r) => screen_text_done(r, cx),
        Done::ImageText(id, r) => image_text_done(id, r, cx),
        Done::OcrLanguages(l) => cx.global_mut::<Keywright>().ocr_languages = Some(l),
        Done::Watched(online, round) => super::watching::tested(online, round, cx),
    }
    cx.refresh_windows();
}

/// Runs `f` on a thread of its own and hands its result to [`done`].
fn background(cx: &App, f: impl FnOnce() -> Done + Send + 'static) {
    let events = cx.global::<Keywright>().events.clone();
    std::thread::spawn(move || {
        let _ = events.unbounded_send(Event::Task(f()));
    });
}

// --- Paste in sequence -----------------------------------------------------

pub fn queue_toggle(cx: &mut App) -> Ran {
    let st = cx.global_mut::<Keywright>();
    let msg = if st.queue.is_active() {
        end_queue(st);
        st.tr("Sequence cancelled", "Sequência cancelada")
    } else {
        st.queue.start();
        st.queue_images.clear();
        // The history may be off; the sequence still needs the copies.
        hidden::listen_clipboard(st.hwnd, true);
        st.tr(
            "Sequence started: copy the items in order",
            "Sequência iniciada: copie os itens em ordem",
        )
    };
    ui::osd::show(msg, cx);
    ui::pill::sync(cx);
    Ok(msg.into())
}

fn end_queue(st: &mut Keywright) {
    st.queue.clear();
    st.queue_images.clear();
    hidden::listen_clipboard(st.hwnd, st.settings.clipboard.enabled);
}

/// A copy made while a sequence is collecting.
pub fn queue_add(mut content: Content, png: Option<Vec<u8>>, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    if let Content::Image { blob, .. } = &mut content {
        // Images stay here until pasted: the history may drop or never keep
        // them. Named by content, so one copy reported twice counts once.
        let Some(png) = png else { return };
        let mut h = DefaultHasher::new();
        png.hash(&mut h);
        *blob = format!("queue-{:016x}", h.finish());
        st.queue_images.insert(blob.clone(), png);
    }
    let now_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64);
    if st.queue.push(content, now_ms).is_some() {
        ui::pill::sync(cx);
    }
}

/// A copy the clipboard reader left out (a password, an ignored app).
pub fn queue_skipped(why: &str, cx: &mut App) {
    let st = cx.global::<Keywright>();
    let msg = format!("{} {why}", st.tr("Not added:", "Não entrou na sequência:"));
    ui::osd::show(&msg, cx);
}

pub fn queue_next(cx: &mut App) -> Ran {
    if !cx.global::<Keywright>().queue.is_active() {
        return queue_toggle(cx);
    }
    let me = std::process::id();
    let target = winutil::foreground().filter(|h| winutil::pid(*h) != me);
    let st = cx.global_mut::<Keywright>();
    if st.queue.remaining() == 0 {
        return fail(st.tr(
            "The sequence is empty: copy something first",
            "A sequência está vazia: copie algo antes",
        ));
    }
    let Some(target) = target.map(winutil::to_raw).or(st.prev_foreground) else {
        return fail(st.tr("No active window", "Nenhuma janela ativa"));
    };
    let Some(t) = st.queue.take() else {
        return fail("empty");
    };
    let png = match &t.content {
        Content::Image { blob, .. } => st.queue_images.get(blob).cloned(),
        _ => None,
    };
    st.clip.write(t.content, png, false, Some(target));
    let msg = format!("{}/{}", t.position, t.total);
    if !st.queue.is_active() {
        end_queue(st);
        let end = st.tr("Sequence finished", "Sequência terminada");
        ui::osd::show(end, cx);
    }
    ui::pill::sync(cx);
    Ok(format!("pasted {msg}"))
}

// --- Desks -----------------------------------------------------------------

pub fn desk_save(name: &str, cx: &mut App) -> Ran {
    let name = name.trim().to_string();
    if name.is_empty() {
        return fail("the desk needs a name");
    }
    let events = cx.global::<Keywright>().events.clone();
    // The shell worker has COM, which reading Store app ids needs.
    shell::run(move || {
        let d = desk::capture(&name, now_secs());
        let _ = events.unbounded_send(Event::Task(Done::DeskSaved(d)));
    });
    Ok("saving the desk".into())
}

fn desk_saved(d: Desk, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    let (n, pt) = (d.windows.len(), st.pt());
    if n == 0 {
        let msg = st.tr(
            "No open windows to save",
            "Nenhuma janela aberta para salvar",
        );
        ui::osd::show(msg, cx);
        return;
    }
    let name = desks::label(&d.name, pt).to_string();
    // Counts only: titles never reach the log.
    st.log.line(&format!("desk saved ({n} windows)"));
    st.desks.put(d);
    schedule_save(Saved::Desks, cx);
    app::refresh_menu(cx);
    let msg = if pt {
        format!("Mesa “{name}” salva: {}", amount(n, "janela", "janelas"))
    } else {
        format!("Desk “{name}” saved: {}", amount(n, "window", "windows"))
    };
    ui::osd::show(&msg, cx);
}

/// Restores a desk by name, or the one saved last.
pub fn desk_restore(name: Option<&str>, cx: &mut App) -> Ran {
    let st = cx.global_mut::<Keywright>();
    let found = match name {
        Some(n) => st.desks.get(n),
        None => st.desks.latest(),
    };
    let Some(d) = found.cloned() else {
        return fail(st.tr("No desk saved yet", "Nenhuma mesa salva ainda"));
    };
    if st.restoring {
        return fail(st.tr(
            "Already restoring a desk",
            "Já há uma mesa sendo restaurada",
        ));
    }
    st.restoring = true;
    let name = desks::label(&d.name, st.pt()).to_string();
    let msg = format!(
        "{} “{name}”…",
        st.tr("Restoring desk", "Restaurando a mesa")
    );
    ui::osd::show(&msg, cx);
    background(cx, move || Done::DeskRestored(name, desk::restore(&d)));
    Ok("restoring the desk".into())
}

fn desk_restored(name: &str, r: &desk::Restored, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    st.restoring = false;
    st.log.line(&format!(
        "desk restored: {} placed, {} missing, started [{}]",
        r.placed,
        r.missing.len(),
        r.started.join(", ")
    ));
    let mut msg = if st.pt() {
        format!(
            "Mesa “{name}”: {} no lugar",
            amount(r.placed, "janela", "janelas")
        )
    } else {
        format!(
            "Desk “{name}”: {} in place",
            amount(r.placed, "window", "windows")
        )
    };
    if !r.missing.is_empty() {
        msg.push_str(&format!(
            " · {} {}",
            st.tr("not placed:", "sem posicionar:"),
            r.missing.join(", ")
        ));
    }
    ui::osd::show(&msg, cx);
}

pub fn desk_delete(name: &str, cx: &mut App) {
    cx.global_mut::<Keywright>().desks.remove(name);
    schedule_save(Saved::Desks, cx);
    let action = format!("desk.restore:{name}");
    app::update_settings(cx, |s| s.shortcuts.retain(|x| x.action != action));
}

// --- Network ---------------------------------------------------------------

/// Opens the network window and measures (D-038).
pub fn check_network(cx: &mut App) -> Ran {
    ui::network::open(ui::network::Tab::Overview, None, cx);
    start_check(cx);
    Ok("checking the connection".into())
}

pub fn start_check(cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    if matches!(st.check, Check::Running) {
        return;
    }
    st.check = Check::Running;
    background(cx, || Done::Checked(diag::probe()));
    cx.refresh_windows();
}

/// Ids of every DNS choice: automatic, the presets and the user's own.
pub fn dns_choices(s: &Settings) -> Vec<String> {
    std::iter::once(dns::AUTO.to_string())
        .chain(dns::PRESETS.iter().map(|p| p.id.to_string()))
        .chain(s.network.dns.iter().map(|c| c.name.clone()))
        .collect()
}

pub fn set_dns(id: &str, cx: &mut App) -> Ran {
    let st = cx.global_mut::<Keywright>();
    let custom = st.settings.network.dns.clone();
    let servers = dns::servers(id, &custom).map_err(ActionError::Failed)?;
    if st.dns_busy {
        return fail(st.tr(
            "Answer Windows' administrator question first",
            "Responda antes à pergunta de administrador do Windows",
        ));
    }
    let list = net::adapters();
    let Some(a) = keywright_core::net::main_adapter(&list) else {
        return fail(st.tr(
            "No connected network adapter",
            "Nenhum adaptador de rede conectado",
        ));
    };
    let index = a.index;
    st.dns_busy = true;
    let id = id.to_string();
    background(cx, move || {
        let r = switch_dns(index, &servers);
        Done::DnsSet(id, r)
    });
    cx.refresh_windows();
    Ok("asking Windows to change the DNS".into())
}

/// Runs the change as administrator and reads back what is in use.
fn switch_dns(index: u32, servers: &[std::net::IpAddr]) -> Result<bool, String> {
    let system32 = net::system_dir();
    let args = dns::command(&system32, index, servers);
    if shell::run_as_admin(&format!("{system32}\\cmd.exe"), &args)?.is_none() {
        return Ok(false);
    }
    // The exit code only covers the last step, so look at the result.
    let applied = || {
        net::adapters().iter().any(|a| {
            a.index == index
                && if servers.is_empty() {
                    !a.manual_dns
                } else {
                    a.manual_dns && servers.iter().any(|s| a.dns.contains(s))
                }
        })
    };
    for _ in 0..10 {
        if applied() {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    Err("Windows kept the previous servers".into())
}

fn dns_done(id: &str, r: Result<bool, String>, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    st.dns_busy = false;
    st.net_generation += 1;
    let label = dns::label(id, st.pt());
    let msg = match r {
        Ok(true) => format!("DNS: {label}"),
        Ok(false) => st
            .tr(
                "DNS not changed: permission denied",
                "DNS não alterado: permissão recusada",
            )
            .to_string(),
        Err(e) => {
            st.log.line(&format!("dns: {e}"));
            format!("{} {e}", st.tr("DNS not changed:", "DNS não alterado:"))
        }
    };
    ui::osd::show(&msg, cx);
}

// --- Text from the screen --------------------------------------------------

/// Reads `area`, or asks the user to select one.
pub fn copy_screen_text(area: Option<Rect>, cx: &mut App) -> Ran {
    let st = cx.global::<Keywright>();
    let options = ocr::Options {
        area,
        language: st.settings.screen_text.language.clone(),
        keep_lines: st.settings.screen_text.keep_lines,
        hint: st.tr(
            "Drag over the text · Esc cancels",
            "Arraste sobre o texto · Esc cancela",
        ),
        accent: ui::theme::accent_rgb(),
    };
    let events = st.events.clone();
    ocr::start(options, move |r| {
        let _ = events.unbounded_send(Event::Task(Done::ScreenText(r)));
    });
    Ok("select an area".into())
}

fn screen_text_done(r: Result<Option<String>, ocr::Failed>, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    let msg = match r {
        Ok(None) => return,
        Ok(Some(t)) if t.trim().is_empty() => st
            .tr("No text found there", "Nenhum texto encontrado ali")
            .to_string(),
        Ok(Some(t)) => {
            let n = t.chars().count();
            // Length only: what was read never reaches the log.
            st.log.line(&format!("screen text: {n} characters"));
            let first: String = t.split_whitespace().collect::<Vec<_>>().join(" ");
            let short: String = first.chars().take(40).collect();
            let dots = if first.chars().count() > 40 {
                "…"
            } else {
                ""
            };
            let msg = format!("{} “{short}{dots}”", st.tr("Copied:", "Copiado:"));
            app::copy_new_text(t, cx);
            msg
        }
        Err(ocr::Failed::NoLanguage) => {
            st.log
                .line("screen text: no recognition language installed");
            let body = st.tr(
                "Windows has no text recognition language installed. Add one in Windows Settings → Time & language → Language & region.",
                "O Windows não tem nenhum idioma de reconhecimento de texto instalado. Adicione em Configurações do Windows → Hora e idioma → Idioma e região.",
            );
            st.balloon_info("Keywright", body);
            return;
        }
        Err(ocr::Failed::Other(e)) => {
            st.log.line(&format!("screen text: {e}"));
            format!(
                "{} {e}",
                st.tr("Could not read the text:", "Não foi possível ler o texto:")
            )
        }
    };
    ui::osd::show(&msg, cx);
}

/// Pause between two images of the backlog, so reading an old history never
/// shows as load.
const READ_EVERY: Duration = Duration::from_secs(2);
/// Longest text kept for one image.
const MAX_IMAGE_TEXT: usize = 10_000;

/// Whether [`read_images`] is busy, or gave up for this run.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ImageReader {
    #[default]
    Idle,
    Busy,
    /// Windows has no language to read with.
    Off,
}

/// Reads the text of the newest history image that was not read yet, then
/// of the next one, one at a time (D-047). Everything stays on this PC.
pub fn read_images(cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    let c = &st.settings.clipboard;
    if st.image_reader != ImageReader::Idle || !(c.enabled && c.images && c.image_text) {
        return;
    }
    let Some((id, blob)) = st.history.unread_image() else {
        return;
    };
    st.image_reader = ImageReader::Busy;
    let png = st.store.load_blob(&blob);
    let language = st.settings.screen_text.language.clone();
    background(cx, move || {
        let r = match png {
            Some(png) => ocr::read_picture(&png, &language),
            None => Ok(String::new()),
        };
        Done::ImageText(id, r)
    });
}

fn image_text_done(id: u64, r: Result<String, ocr::Failed>, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    let text = match r {
        Ok(t) => t,
        Err(ocr::Failed::NoLanguage) => {
            st.image_reader = ImageReader::Off;
            st.log.line("image text: no recognition language installed");
            return;
        }
        Err(ocr::Failed::Other(e)) => {
            st.log.line(&format!("image text: {e}"));
            String::new()
        }
    };
    // A screenshot can show a card number or a token: such a text is not
    // kept, like a copied one.
    let private = st.settings.clipboard.skip_sensitive
        && keywright_core::clip::sensitive_inside(&text).is_some();
    let text = if private {
        String::new()
    } else {
        text.chars().take(MAX_IMAGE_TEXT).collect()
    };
    st.history.set_seen(id, text);
    st.image_reader = ImageReader::Idle;
    app::schedule_save(app::Saved::History, cx);
    cx.spawn(async move |cx| {
        cx.background_executor().timer(READ_EVERY).await;
        cx.update(read_images);
    })
    .detach();
}

/// Asks Windows once which languages it can read.
pub fn load_ocr_languages(cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    if st.ocr_languages.is_some() {
        return;
    }
    st.ocr_languages = Some(Vec::new());
    background(cx, || Done::OcrLanguages(ocr::languages()));
}

// --- Usage summary ---------------------------------------------------------

/// Day number used by the usage summary.
pub fn today() -> u32 {
    (now_secs() / 86_400) as u32
}

pub fn count(id: &str, via: Via, cx: &mut App) {
    let st = cx.global_mut::<Keywright>();
    if !st.settings.general.usage_stats {
        return;
    }
    st.usage.record(id, via, today());
    schedule_save(Saved::Usage, cx);
}

pub fn clear_usage(cx: &mut App) {
    cx.global_mut::<Keywright>().usage = Default::default();
    schedule_save(Saved::Usage, cx);
    cx.refresh_windows();
}
