//! taskbar-lab: trims the empty parts of the Windows 11 taskbar and lays 2.5D icons over its own buttons.
//!
//!   taskbar-lab read             print what is on the taskbar, change nothing
//!   taskbar-lab clip  [seconds]  only trim the empty parts
//!   taskbar-lab icons [seconds]  only the icons
//!   taskbar-lab both  [seconds]  both (default 20 seconds, 0 = until stopped)
//!   taskbar-lab                  run until it is ended; a second start opens the settings of the first
//!   taskbar-lab windows          print which button every window belongs to
//!   taskbar-lab place <app> <n>  bring an app to a half (0, 1) or a quarter (2 to 5) of the screen
//!   taskbar-lab listen [seconds] print what Windows tells about the taskbar
//!   taskbar-lab stop             end a running copy
//!   taskbar-lab restore          give the taskbar its full shape back
#![windows_subsystem = "windows"] // no window of its own; it still prints when started from a terminal

// what Windows shows and tells
#[macro_use]
mod system;
// what is drawn: the bar, the icons on it, what its material offers to them, a theme over both, and the window they are in
mod canvas;
mod flyout;
mod icons;
mod image;
mod island;
mod items;
mod overlay;
mod pen;
mod snap; // pictures of the screen, and those that stay on it
mod tiles;
mod taskbar;
mod theme;
// what the user can change
mod settings;
// what brings all of it together
mod session;

use icons::{hand::follow, icon::picture as icon};
use items::{search, shown};
use settings::{config, menu, panel};
use system::{badge, bar, desktop, frame, hue, light, listen, log, mouse, native, row, sense, shadow, shape, state, tray, window};
use taskbar::{layout, material::skin};

use bar::QUIT;
use std::sync::atomic::Ordering::Relaxed;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::POINT;
use windows::Win32::System::{Com::*, Console::{ATTACH_PARENT_PROCESS, AttachConsole, SetConsoleCtrlHandler}};
use windows::Win32::UI::{HiDpi::*, WindowsAndMessaging::*};
use windows::core::*;

unsafe extern "system" fn on_ctrl(_: u32) -> BOOL {
    bar::quit();
    std::thread::sleep(Duration::from_millis(1500)); // the main loop restores meanwhile
    true.into()
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = args.first().map_or("both", |s| s.as_str());
    let seconds: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(if args.is_empty() { 0 } else { 20 });
    let named = |key: &str| args.iter().find_map(|a| a.strip_prefix(key).map(|v| v.to_string()));
    unsafe {
        let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    if let Some(name) = named("screen=") {
        bar::enter(name);
    }
    if mode == "guard" {
        let pid = args.get(1).and_then(|p| p.parse().ok()).unwrap_or(0);
        if args.get(2).is_some_and(|a| a == session::guard::APART) {
            session::guard::hand_on(pid);
        } else {
            session::guard::run(pid);
        }
        return Ok(());
    }
    if mode == "restore" {
        println!("restored: {}", shape::restore_all());
        return Ok(());
    }
    if mode == "stop" {
        let Ok(w) = (unsafe { FindWindowW(menu::CLASS, None).or_else(|_| FindWindowW(overlay::CLASS, None)) }) else { return Ok(()) }; // none runs
        return unsafe { PostMessageW(Some(w), WM_CLOSE, Default::default(), Default::default()) };
    }
    if mode == "read" {
        let l = native::Reader::new()?.read()?;
        for b in l.apps.iter().chain(&l.tray).chain(&l.widgets).chain(&l.other) {
            println!("{} | {} | {:?}", b.id, b.name.replace(['\r', '\n'], " "), b.rect);
        }
        return Ok(());
    }

    if mode == "windows" {
        window::list(&native::Reader::new()?.read()?.apps);
        return Ok(());
    }

    if mode == "place" {
        // taskbar-lab place MSTeams 0: brings the app to the left half, as if its icon had been pulled there
        let apps = native::Reader::new()?.read()?.apps;
        let (part, zone) = (args.get(1).cloned().unwrap_or_default(), args.get(2).and_then(|n| n.parse().ok()).unwrap_or(0usize));
        let Some(b) = apps.iter().find(|b| b.id.contains(&part)) else { return Ok(()) };
        let t = Instant::now();
        let (_, area) = window::screen_at(POINT { x: b.rect.left, y: b.rect.top });
        println!("{} in {} ms", window::land(&b.id, &apps, window::Zone::ALL[zone.min(5)], area), t.elapsed().as_millis());
        return Ok(());
    }

    if mode == "listen" {
        return listen::run(seconds);
    }

    if args.iter().any(|a| a.starts_with("crashes=")) {
        std::thread::sleep(Duration::from_millis(1200)); // the one before it is still going
    }
    if let Ok(w) = unsafe { FindWindowW(menu::CLASS, None) } {
        // it runs already. The user has just started this one, so only this one may bring a window to the front
        return unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            PostMessageW(Some(w), menu::WM_OPEN, Default::default(), Default::default())
        };
    }
    let crashes = named("crashes=").and_then(|n| n.parse().ok()).unwrap_or(0);
    log::watch(crashes);
    log!("start {} ({})", env!("CARGO_PKG_VERSION"), if crashes > 0 { "after a crash" } else { "asked for" });
    let kept = config::Config::load();
    let first = kept.is_none();
    let kept = kept.unwrap_or_else(config::Config::first);
    // after a crash it goes on with what was there
    let set = if crashes > 0 { config::Config::last() } else { None }.unwrap_or_else(|| kept.clone());
    light::look();
    panel::init(set.clone(), kept.clone());
    config::publish(set);
    let menu = menu::Menu::new()?;
    unsafe { SetConsoleCtrlHandler(Some(on_ctrl), true)? };
    sense::watch_settings();
    if first {
        // but for the island all is as Windows has it until something is chosen
        kept.save();
        panel::open();
    }
    snap::start();
    let r = session::keep(mode, seconds);
    panel::close();
    log!("end: {}", if QUIT.load(Relaxed) { "asked for" } else if r.is_err() { "too many errors" } else { "stopped" });
    drop(menu);
    // everything is given back; what the system does with its own at the end is not our concern
    std::process::exit(r.is_err() as i32);
}
