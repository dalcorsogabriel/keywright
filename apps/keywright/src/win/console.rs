//! The exe uses the GUI subsystem (no console window for the tray app).
//! For CLI verbs we attach to the console of the shell that started us, so
//! `println!` reaches it. If output is redirected to a file or pipe, the
//! inherited handles already work and we leave them alone.

use windows::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE,
};

pub fn attach() {
    // SAFETY: plain Win32 calls without pointers.
    unsafe {
        let has_stdout =
            GetStdHandle(STD_OUTPUT_HANDLE).is_ok_and(|h| !h.is_invalid() && !h.0.is_null());
        if !has_stdout {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
