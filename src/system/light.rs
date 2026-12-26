//! Light or dark, the accent colour, and whether anything may move or be seen through, as set in Windows.
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::Win32::System::Registry::*;
use windows::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
use windows::core::*;

fn set(name: PCWSTR) -> bool {
    let (mut v, mut n) = (0u32, 4u32);
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) };
    r.is_ok() && v == 1
}

/// Whether programs (not the taskbar) use light colours.
pub fn apps() -> bool {
    set(w!("AppsUseLightTheme"))
}

/// Whether the taskbar does.
pub fn bar() -> bool {
    set(w!("SystemUsesLightTheme"))
}

static STILL: AtomicBool = AtomicBool::new(false);
static SOLID: AtomicBool = AtomicBool::new(false);

/// Looks at the two switches for effects again: they are asked for with every picture.
pub fn look() {
    let mut on = BOOL::from(true);
    let told = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some(&mut on as *mut _ as _), Default::default()) };
    STILL.store(told.is_ok() && !on.as_bool(), Relaxed);
    SOLID.store(!set(w!("EnableTransparency")), Relaxed);
}

/// Windows is to show no animations: what moves is there at once, what comes or goes only fades, and nothing swings or falls.
pub fn still() -> bool {
    STILL.load(Relaxed)
}

/// Windows is to show nothing that can be seen through.
pub fn solid() -> bool {
    SOLID.load(Relaxed)
}

/// The time for one step of what goes from one place to another: without animations so much that it is there.
pub fn pace(dt: f32) -> f32 {
    if still() { 1. } else { dt }
}

/// The accent colour of Windows as the taskbar shows it: itself on a light one, two steps lighter on a dark one.
pub fn accent(light: bool) -> [f32; 3] {
    let (mut v, mut n) = ([0u8; 32], 32u32); // eight colours from light to dark, each red, green, blue and nothing
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"), w!("AccentPalette"), RRF_RT_REG_BINARY, None, Some(v.as_mut_ptr() as _), Some(&mut n)) };
    let k = if light { 12 } else { 4 };
    if r.is_ok() && n == 32 { [v[k], v[k + 1], v[k + 2]].map(f32::from) } else if light { [0., 120., 212.] } else { [76., 194., 255.] }
}
