//! Light or dark, and the accent colour, as set in Windows.
use windows::Win32::System::Registry::*;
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

/// The accent colour of Windows as the taskbar shows it: itself on a light one, two steps lighter on a dark one.
pub fn accent(light: bool) -> [f32; 3] {
    let (mut v, mut n) = ([0u8; 32], 32u32); // eight colours from light to dark, each red, green, blue and nothing
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"), w!("AccentPalette"), RRF_RT_REG_BINARY, None, Some(v.as_mut_ptr() as _), Some(&mut n)) };
    let k = if light { 12 } else { 4 };
    if r.is_ok() && n == 32 { [v[k], v[k + 1], v[k + 2]].map(f32::from) } else if light { [0., 120., 212.] } else { [76., 194., 255.] }
}
