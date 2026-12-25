//! What the user reads, in every language there is: simplified and traditional Chinese, and English.
use std::cell::Cell;
use windows::Win32::Globalization::GetUserDefaultUILanguage;
use windows::core::{PCWSTR, w};

/// The same in all of them.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct T(pub &'static str, pub &'static str, pub &'static str);

/// The choices: as Windows has it, or one of them, each in its own words.
pub const LANGS: [T; 4] = [T("自动", "自動", "Auto"), T("简体", "简体", "简体"), T("繁體", "繁體", "繁體"), T("English", "English", "English")];
pub const LANG_KEYS: [&str; 4] = ["auto", "zh-Hans", "zh-Hant", "en"];

thread_local! { static NOW: Cell<usize> = const { Cell::new(0) }; } // all there is to read is shown by one thread

/// `choice`: the place in LANGS.
pub fn speak(choice: usize) {
    NOW.set(if choice > 0 { choice - 1 } else { of_windows(unsafe { GetUserDefaultUILanguage() }) });
}

fn of_windows(id: u16) -> usize {
    match (id & 0x3FF, id) {
        // Taiwan, Hong Kong, Macao, and traditional without a place
        (4, 0x0404 | 0x0C04 | 0x1404 | 0x7C04) => 1,
        (4, _) => 0,
        _ => 2,
    }
}

pub fn english() -> bool {
    NOW.get() == 2
}

/// The font of the language, and its name for DirectWrite.
pub fn font() -> (PCWSTR, PCWSTR) {
    [(w!("Microsoft YaHei UI"), w!("zh-cn")), (w!("Microsoft JhengHei UI"), w!("zh-tw")), (w!("Segoe UI"), w!("en-us"))][NOW.get()]
}

impl T {
    pub fn say(self) -> &'static str {
        [self.0, self.1, self.2][NOW.get()]
    }
}

/// About how wide a text is, for a font of this size.
pub fn wide(s: &str, size: f32) -> f32 {
    s.chars().map(|c| if (c as u32) < 0x2000 { 0.57 } else { 1. }).sum::<f32>() * size
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_speaks_as_windows_does_or_as_it_is_told() {
        assert_eq!([0x0804, 0x1004, 0x0404, 0x0C04, 0x0409, 0x0407].map(of_windows), [0, 0, 1, 1, 2, 2]);
        let t = T("设置", "設定", "Settings");
        assert_eq!([1, 2, 3].map(|c| { speak(c); t.say() }), ["设置", "設定", "Settings"]);
    }
}
