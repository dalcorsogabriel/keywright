//! Crash safety (D-023).
//!
//! Keywright installs system-wide keyboard and mouse hooks. If the process
//! crashes and Windows Error Reporting suspends it to write a report, the
//! hooks stay installed but nobody answers them, and the whole desktop's
//! input stalls until the report is done. So on any panic or crash we write
//! a short report ourselves and end the process at once: the hooks vanish
//! with it.
//!
//! A marker file says "running"; when it is still there at the next start,
//! the previous run was cut short. Only when that run also left a report was
//! it a crash, and only then is the user told: a power cut or a kill from
//! Task Manager just gets a log line. Reports hold no typed text, clipboard
//! content or macro steps.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

static REPORT: OnceLock<PathBuf> = OnceLock::new();

pub const MARKER: &str = "running.marker";
pub const REPORT_FILE: &str = "crash-report.txt";

/// How the previous run ended.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LastRun {
    Clean,
    /// Cut short without a report: power loss or killed from outside.
    Cut,
    /// Left a crash report.
    Crashed,
}

/// Installs the panic hook and the crash filter. Returns how the previous
/// run ended.
pub fn install(data_dir: &Path) -> LastRun {
    let _ = std::fs::create_dir_all(data_dir);
    let _ = REPORT.set(data_dir.join(REPORT_FILE));
    let marker = data_dir.join(MARKER);
    // The marker is written at start, so a report at least as new as it
    // comes from that run and not from an older one.
    let written = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let last = match (written(&marker), written(&data_dir.join(REPORT_FILE))) {
        (None, _) => LastRun::Clean,
        (Some(m), Some(r)) if r >= m => LastRun::Crashed,
        _ => LastRun::Cut,
    };
    let _ = std::fs::write(&marker, std::process::id().to_string());

    std::panic::set_hook(Box::new(|info| {
        let where_ = info
            .location()
            .map(|l| format!("{}:{}", l.file(), l.line()))
            .unwrap_or_default();
        let what = info
            .payload()
            .downcast_ref::<&str>()
            .map(|s| s.to_string())
            .or_else(|| info.payload().downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "panic".into());
        let thread = std::thread::current()
            .name()
            .unwrap_or("unnamed")
            .to_string();
        let bt = std::backtrace::Backtrace::force_capture();
        write_report(&format!(
            "panic in thread '{thread}' at {where_}: {what}\n\n{bt}"
        ));
        end_now(101);
    }));
    filter::install();
    last
}

/// Removes the marker (clean exit).
pub fn clean_exit(data_dir: &Path) {
    let _ = std::fs::remove_file(data_dir.join(MARKER));
}

pub fn report_path(data_dir: &Path) -> PathBuf {
    data_dir.join(REPORT_FILE)
}

fn write_report(body: &str) {
    if let Some(p) = REPORT.get()
        && let Ok(mut f) = std::fs::File::create(p)
    {
        let _ = writeln!(
            f,
            "Keywright {} crash report (local only, never sent)\n\
             unix time: {}\n",
            keywright_core::VERSION,
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs())
        );
        let _ = f.write_all(body.as_bytes());
        let _ = f.flush();
    }
}

/// Ends the process immediately; the hooks are removed by Windows with it.
fn end_now(code: u32) -> ! {
    // SAFETY: terminating our own process.
    unsafe {
        let _ = windows::Win32::System::Threading::TerminateProcess(
            windows::Win32::System::Threading::GetCurrentProcess(),
            code,
        );
    }
    std::process::abort()
}

mod filter {
    use windows::Win32::System::Diagnostics::Debug::{
        EXCEPTION_POINTERS, SetUnhandledExceptionFilter,
    };

    unsafe extern "system" fn on_crash(info: *const EXCEPTION_POINTERS) -> i32 {
        // SAFETY: the system passes a valid pointer (or null).
        let code = unsafe {
            info.as_ref()
                .and_then(|i| i.ExceptionRecord.as_ref())
                .map_or(0, |r| r.ExceptionCode.0 as u32)
        };
        super::write_report(&format!("unhandled exception 0x{code:08X}\n"));
        super::end_now(102)
    }

    pub fn install() {
        // SAFETY: a process-wide filter that only writes a file and exits.
        unsafe {
            SetUnhandledExceptionFilter(Some(on_crash));
        }
    }
}
