//! A second, tiny process that only waits for the first one to end. Whatever ends that, also the Task Manager, the taskbar gets its look
//! and its shape back: while ours covers it the system's own cannot be seen (see `shape::veil`), and must not stay that way. A
//! program that hangs is ended after a while.
//!
//! It is started by a third one that ends at once. So nobody is its parent, and "End process tree" in the Task Manager does not reach it.
use crate::{menu, shape};
use std::os::windows::process::CommandExt;
use std::sync::Once;
use windows::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, IsHungAppWindow};

/// Starts it, once.
pub fn start() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let me = std::process::id().to_string();
        go(&["guard", &me, APART]);
    });
}

/// What the one in between is told.
pub const APART: &str = "apart";

/// What that one does.
pub fn hand_on(pid: u32) {
    go(&["guard", &pid.to_string()]);
}

fn go(args: &[&str]) {
    let r = std::env::current_exe().and_then(|e| std::process::Command::new(e).args(args).creation_flags(0x0800_0000).spawn());
    if let Err(e) = r {
        log!("ERROR nobody looks after the taskbar: {e}");
    }
}

/// What that process does.
pub fn run(pid: u32) {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) else { return };
        let mut hung = 0;
        while WaitForSingleObject(p, 5000) == WAIT_TIMEOUT {
            // four times in a row, that is 15 seconds or more
            hung = if FindWindowW(menu::CLASS, None).is_ok_and(|h| IsHungAppWindow(h).as_bool()) { hung + 1 } else { 0 };
            if hung >= 4 {
                log!("the program hangs and is ended");
                let _ = TerminateProcess(p, 1);
            }
        }
        let _ = CloseHandle(p);
    }
    shape::restore_all();
}
