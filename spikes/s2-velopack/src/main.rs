//! Spike S2: does a Velopack per-user install behave the way Keywright needs?
//!
//! * install hook: register "start at login" (HKCU Run value)
//! * uninstall hook: remove it again, so uninstall leaves nothing behind
//! * `--probe <file>`: write where the app runs from, for CI to check
//!
//! Velopack runs the hooks by launching the exe with special arguments;
//! `VelopackApp::run` handles them and exits, so it must come first.

use velopack::VelopackApp;

const RUN_VALUE: &str = "KeywrightS2";

fn main() {
    VelopackApp::build()
        .on_after_install_fast_callback(|_| autostart::set(true))
        .on_before_uninstall_fast_callback(|_| autostart::set(false))
        .run();

    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--probe") {
        let exe = std::env::current_exe()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let report = format!("exe={exe}\nautostart={}\n", autostart::get());
        match args.get(i + 1) {
            Some(path) => std::fs::write(path, report).expect("write probe file"),
            None => print!("{report}"),
        }
    }
    // Launched by Setup after install: nothing else to do in the spike.
}

#[cfg(windows)]
mod autostart {
    use windows::Win32::Foundation::ERROR_SUCCESS;
    use windows::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    };
    use windows::core::{HSTRING, w};

    const KEY: windows::core::PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

    pub fn set(on: bool) {
        let name = HSTRING::from(super::RUN_VALUE);
        // SAFETY: all pointers are to live, NUL-terminated wide strings we own.
        unsafe {
            if on {
                let exe = std::env::current_exe().unwrap_or_default();
                let data = HSTRING::from(format!("\"{}\" --autostart", exe.display()));
                let bytes = (data.len() + 1) * 2;
                let _ = RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    KEY,
                    &name,
                    REG_SZ.0,
                    Some(data.as_ptr().cast()),
                    bytes as u32,
                );
            } else {
                let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, KEY, &name);
            }
        }
    }

    pub fn get() -> bool {
        let name = HSTRING::from(super::RUN_VALUE);
        // SAFETY: size-only query, no output buffer.
        unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                KEY,
                &name,
                RRF_RT_REG_SZ,
                None,
                None,
                None,
            ) == ERROR_SUCCESS
        }
    }
}

#[cfg(not(windows))]
mod autostart {
    pub fn set(_on: bool) {}
    pub fn get() -> bool {
        false
    }
}
