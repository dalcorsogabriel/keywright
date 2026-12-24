//! Embeds the app icon (drawn by `keywright_core::icon`) as resource 1 of
//! the exe: Explorer, the taskbar, Alt+Tab and the window title bar use it.
//! The .res file is written directly, so no resource compiler is needed.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=../../crates/keywright-core/src/icon.rs");
    let target = std::env::var("TARGET").unwrap_or_default();
    if !target.contains("windows-msvc") {
        return;
    }
    let out = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let res = out.join("keywright.res");
    let bytes = keywright_core::icon::res_file(
        &[16, 20, 24, 32, 40, 48, 64, 128, 256],
        env!("CARGO_PKG_VERSION"),
    );
    std::fs::write(&res, bytes).expect("write keywright.res");
    println!("cargo:rustc-link-arg-bins={}", res.display());
}
