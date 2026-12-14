//! Spike S1: can a GPUI-based Keywright meet its UI budgets?
//!
//! Measures, in one run:
//! * private bytes / working set at idle **with no window open**
//! * idle CPU over 10 s with no window
//! * time from `open_window` to the first presented frame, 10 times
//! * memory after the 10 windows were opened and closed (leaks, caches)
//!
//! Prints one JSON object on stdout (and to the file in `S1_OUT` if set),
//! then quits. Windows only; on other platforms it prints a notice.

use std::time::{Duration, Instant};

use gpui_kit::component::label::Label;
use gpui_kit::*;

const RUNS: usize = 10;

struct Probe {
    rows: usize,
}

impl Render for Probe {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_1()
            .p_4()
            .child(Label::new("Keywright S1 spike: settings-like content"))
            .children(
                (0..self.rows).map(|i| Label::new(format!("Row {i}: a setting with a label"))),
            )
    }
}

#[derive(Default)]
struct Report {
    startup_to_run_ms: f64,
    idle_no_window: Mem,
    idle_cpu_percent_10s: f64,
    first_frame_ms: Vec<f64>,
    after_windows: Mem,
    backdrop: &'static str,
}

#[derive(Default, Clone, Copy)]
struct Mem {
    private_mb: f64,
    working_set_mb: f64,
}

fn main() {
    let t0 = Instant::now();
    if !cfg!(windows) {
        eprintln!("S1 measures Windows behavior; run it on Windows.");
    }
    // GPUI's default on Windows is QuitMode::LastWindowClosed: closing the first
    // window would end the process. A tray app must only quit when asked.
    application()
        .with_assets(assets::Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            init(cx);
            let startup = t0.elapsed();
            cx.spawn(async move |cx| {
                let mut report = Report {
                    startup_to_run_ms: ms(startup),
                    backdrop: "MicaBackdrop",
                    ..Report::default()
                };
                let executor = cx.update(|cx| cx.background_executor().clone());

                // Let start-up settle, then measure with no window at all.
                executor.timer(Duration::from_secs(3)).await;
                report.idle_no_window = platform_probe::memory();
                eprintln!("s1: idle memory measured");
                let cpu0 = platform_probe::cpu_time();
                let wall0 = Instant::now();
                executor.timer(Duration::from_secs(10)).await;
                report.idle_cpu_percent_10s = 100.0
                    * (platform_probe::cpu_time() - cpu0).as_secs_f64()
                    / wall0.elapsed().as_secs_f64()
                    / platform_probe::cpu_count() as f64;

                eprintln!("s1: idle cpu measured, opening windows");
                for run in 0..RUNS {
                    let (tx, rx) = futures::channel::oneshot::channel::<f64>();
                    let opened = Instant::now();
                    let options = WindowOptions {
                        window_bounds: Some(WindowBounds::Windowed(Bounds {
                            origin: point(px(120.), px(80.)),
                            size: size(px(880.), px(600.)),
                        })),
                        window_background: WindowBackgroundAppearance::MicaBackdrop,
                        ..WindowOptions::default()
                    };
                    let task = cx.update(|cx| {
                        open_window(options, cx, move |window, cx| {
                            window.on_next_frame(move |_, _| {
                                let _ = tx.send(ms(opened.elapsed()));
                            });
                            cx.new(|_| Probe { rows: 40 })
                        })
                    });
                    let Ok((handle, _view)) = task.await else {
                        eprintln!("open_window failed");
                        break;
                    };
                    if let Ok(first_frame) = rx.await {
                        report.first_frame_ms.push(first_frame);
                        eprintln!("s1: window {run}: first frame {first_frame:.1} ms");
                    }
                    executor.timer(Duration::from_millis(400)).await;
                    let _ =
                        cx.update(|cx| handle.update(cx, |_, window, _| window.remove_window()));
                    executor.timer(Duration::from_millis(400)).await;
                }

                executor.timer(Duration::from_secs(3)).await;
                report.after_windows = platform_probe::memory();
                let json = to_json(&report);
                println!("{json}");
                if let Some(path) = std::env::var_os("S1_OUT") {
                    let _ = std::fs::write(path, &json);
                }
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
}

fn ms(d: Duration) -> f64 {
    (d.as_secs_f64() * 1000.0 * 10.0).round() / 10.0
}

fn to_json(r: &Report) -> String {
    let mut sorted = r.first_frame_ms.clone();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let median = sorted.get(sorted.len() / 2).copied().unwrap_or(f64::NAN);
    let frames: Vec<String> = r.first_frame_ms.iter().map(|v| format!("{v:.1}")).collect();
    format!(
        concat!(
            "{{\"spike\":\"S1-gpui\",\"gpui_kit\":\"0.13.0\",\"backdrop\":\"{}\",",
            "\"startup_to_run_ms\":{:.1},",
            "\"idle_no_window\":{{\"private_mb\":{:.1},\"working_set_mb\":{:.1}}},",
            "\"idle_cpu_percent_10s\":{:.3},",
            "\"first_frame_ms\":[{}],\"first_frame_median_ms\":{:.1},",
            "\"after_{}_windows\":{{\"private_mb\":{:.1},\"working_set_mb\":{:.1}}}}}"
        ),
        r.backdrop,
        r.startup_to_run_ms,
        r.idle_no_window.private_mb,
        r.idle_no_window.working_set_mb,
        r.idle_cpu_percent_10s,
        frames.join(","),
        median,
        RUNS,
        r.after_windows.private_mb,
        r.after_windows.working_set_mb,
    )
}

#[cfg(windows)]
mod platform_probe {
    use std::time::Duration;

    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::ProcessStatus::{
        GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
    };
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

    use super::Mem;

    pub fn memory() -> Mem {
        let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
        // SAFETY: the struct is sized correctly and owned by us.
        unsafe {
            let _ = GetProcessMemoryInfo(
                GetCurrentProcess(),
                &mut c as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS,
                std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32,
            );
        }
        Mem {
            private_mb: c.PrivateUsage as f64 / 1_048_576.0,
            working_set_mb: c.WorkingSetSize as f64 / 1_048_576.0,
        }
    }

    pub fn cpu_time() -> Duration {
        let (mut a, mut b, mut kernel, mut user) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        // SAFETY: out-pointers to owned FILETIMEs.
        unsafe {
            let _ = GetProcessTimes(GetCurrentProcess(), &mut a, &mut b, &mut kernel, &mut user);
        }
        let t = |f: FILETIME| (u64::from(f.dwHighDateTime) << 32) | u64::from(f.dwLowDateTime);
        Duration::from_nanos((t(kernel) + t(user)) * 100)
    }

    pub fn cpu_count() -> usize {
        std::thread::available_parallelism().map_or(1, |n| n.get())
    }
}

#[cfg(not(windows))]
mod platform_probe {
    use std::time::Duration;

    use super::Mem;

    pub fn memory() -> Mem {
        Mem::default()
    }
    pub fn cpu_time() -> Duration {
        Duration::ZERO
    }
    pub fn cpu_count() -> usize {
        1
    }
}
