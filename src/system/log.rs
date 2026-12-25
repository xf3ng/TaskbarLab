//! What happened and when, in taskbar-lab.log next to the program: starts and ends with their reason, changes of the
//! taskbar, errors, and where it crashed. Never titles of windows, names of files or anything else about what the user does.
//! The file stays below 256 KB; the one before it is kept as taskbar-lab.old.log.
use crate::native;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use windows::Win32::System::{Diagnostics::Debug::*, SystemInformation::GetLocalTime, Threading::GetCurrentProcessId};
use windows::Win32::System::LibraryLoader::*;
use windows::core::*;

const FULL: u64 = 256 * 1024;
static GATE: Mutex<()> = Mutex::new(());
static LAST: Mutex<(String, u32)> = Mutex::new((String::new(), 0)); // the same line again is only counted

pub fn path() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.join("taskbar-lab.log"))).unwrap_or_default()
}

fn put(line: &str) {
    let _gate = GATE.try_lock(); // a crash inside must not wait for itself
    let path = path();
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > FULL) {
        let _ = std::fs::rename(&path, path.with_file_name("taskbar-lab.old.log"));
    }
    let t = unsafe { GetLocalTime() };
    let who = crate::bar::here().screen.as_deref().map_or("main", |s| s.trim_start_matches(['\\', '.']));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:03} {who:<8} {:>5} {line}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, t.wMilliseconds, unsafe { GetCurrentProcessId() });
    }
}

pub fn write(line: String) {
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    if last.0 == line {
        last.1 += 1;
        return;
    }
    if last.1 > 0 {
        put(&format!("(the same {} more times)", last.1));
    }
    put(&line);
    *last = (line, 0);
}

#[macro_export]
macro_rules! log {
    ($($t:tt)*) => { $crate::log::write(format!($($t)*)) };
}

/// The code address as a place in a file: "dxgi.dll+1a2b3".
fn place(at: usize) -> String {
    unsafe {
        let mut m = Default::default();
        if GetModuleHandleExW(GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT, PCWSTR(at as _), &mut m).is_err() {
            return format!("{at:x}");
        }
        let mut name = [0u16; 260];
        let n = GetModuleFileNameW(Some(m.into()), &mut name) as usize;
        let name = String::from_utf16_lossy(&name[..n]);
        format!("{}+{:x}", name.rsplit('\\').next().unwrap_or_default(), at - m.0 as usize)
    }
}

fn stack() -> String {
    let mut at = [std::ptr::null_mut(); 40];
    let n = unsafe { RtlCaptureStackBackTrace(1, &mut at, None) } as usize;
    at[..n].iter().map(|a| place(*a as usize)).collect::<Vec<_>>().join(" < ")
}

static DOWN: AtomicBool = AtomicBool::new(false);
pub static CRASHES: AtomicU32 = AtomicU32::new(0); // of the copies before this one, in a row

/// The last thing that runs: the taskbar gets its shape back, and a new copy takes over unless that has failed before.
unsafe extern "system" fn crashed(e: *const EXCEPTION_POINTERS) -> i32 {
    if !DOWN.swap(true, Relaxed) {
        unsafe {
            let r = &*(*e).ExceptionRecord;
            let more: Vec<String> = r.ExceptionInformation[..(r.NumberParameters as usize).min(15)].iter().map(|v| format!("{v:x}")).collect();
            put(&format!("CRASH {:x} at {} ({})", r.ExceptionCode.0, place(r.ExceptionAddress as usize), more.join(", ")));
            put(&format!("  {}", stack()));
        }
        recover();
    }
    0
}

/// Never comes back.
fn recover() -> ! {
    native::restore_all();
    let n = CRASHES.load(Relaxed) + 1;
    // asked to end it stays ended, whatever happens on the way out
    if n <= 3 && !crate::bar::QUIT.load(Relaxed) {
        let args: Vec<String> = std::env::args().skip(1).filter(|a| !a.starts_with("crashes=")).collect();
        let args = if args.is_empty() { vec!["both".into(), "0".into()] } else { args };
        let r = std::process::Command::new(std::env::current_exe().unwrap_or_default()).args(args).arg(format!("crashes={n}")).spawn();
        put(&format!("  a new copy starts: {}", r.is_ok()));
    }
    std::process::exit(1);
}

pub fn watch(crashes: u32) {
    CRASHES.store(crashes, Relaxed);
    unsafe { SetUnhandledExceptionFilter(Some(crashed)) };
    std::panic::set_hook(Box::new(|p| {
        if !DOWN.swap(true, Relaxed) {
            put(&format!("PANIC {p}"));
            put(&format!("  {}", stack()));
            recover();
        }
    }));
}
