//! What the user can change. settings.ini next to the program keeps what is to be there at every start; whatever else is changed lasts
//! until the program ends.
use super::{keys::Keys, words::{LANG_KEYS, T}};
use crate::{hue, light};
use crate::theme::{FLAKES, Fall, PETALS, THEMES, Theme};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
use windows::core::w;

/// What may fall over the taskbar.
pub const FALLS: [T; 3] = [T("关", "關", "Off"), T("雪花", "雪花", "Snow"), T("花瓣", "花瓣", "Petals")];
const FALL_KEYS: [&str; 3] = ["none", "snow", "petals"];

/// What the taskbar is made of: what Windows makes it of, milky glass, or clear glass that bends the wallpaper.
pub const GLASS: [T; 3] = [T("原生", "原生", "Native"), T("奶玻璃", "奶玻璃", "Frosted"), T("液态玻璃", "液態玻璃", "Liquid")];
const GLASS_KEYS: [usize; 3] = [0, 2, 1]; // in the file clear glass is still 1, as it was before they changed places
pub const MILK: usize = 1;

/// How many layouts and materials there are to choose from, the first ones of `PLANS` and `GLASS`. The focus layout and liquid glass are put
/// away: they work as they did, but nobody is offered them. Who had chosen one gets what is nearest, the split layout and frosted glass.
pub const LAYOUTS: usize = 2;
pub const GLASSES: usize = 2;

/// How the state of an app is told: as Windows does it, or the one in front merges with its window.
pub const MARKS: [T; 2] = [T("原生", "原生", "Native"), T("融合", "融合", "Merged")];
const MARK_KEYS: [&str; 2] = ["native", "merged"];
pub const NATIVE: usize = 0;

/// Where the keys are in the file, and what they are until somebody says otherwise: F1, F3 and F8, which few programs miss.
pub const KEYED: usize = 3;
const KEY_KEYS: [&str; KEYED] = ["shot", "pin", "card"];
const KEYS: [Keys; KEYED] = [Keys { mods: 0, vk: 0x70 }, Keys { mods: 0, vk: 0x72 }, Keys { mods: 0, vk: 0x77 }];
pub const MERGED: usize = 1;

#[derive(Clone, PartialEq, Debug)]
pub struct Config {
    // the taskbar
    pub layout: usize, // the place in PLANS
    pub glass: usize, // its material, the place in GLASS
    pub color: usize, // of the glass, the place in `hue::KEYS`
    // the icons
    pub depth: bool,  // 2.5D instead of flat
    pub mark: usize,  // what tells their state, the place in MARKS
    pub pull: bool,   // one that is pulled out brings its window to a place on the screen
    pub tiles: bool,  // the dots at the end of the row open six tiles
    pub island: bool, // a small piece beside them says what is played and how the time goes
    // both
    pub theme: usize, // 0 = none, else the place in THEMES plus one
    pub falling: usize, // the place in FALLS
    pub lang: usize, // the place in LANG_KEYS
    pub keys: [Keys; KEYED], // for a picture of the screen, for pinning the copied one, and for the card of the island
}

/// All as Windows has it: whatever is different is for the user to say.
impl Default for Config {
    fn default() -> Self {
        Self { depth: false, layout: 0, glass: 0, color: 0, mark: NATIVE, pull: false, tiles: false, island: false, theme: 0, falling: 0, lang: 0, keys: KEYS }
    }
}

impl Config {
    /// What the very first start begins with: the taskbar as Windows has it, and the island, where all of that can be changed. A file that says
    /// nothing about the island is from somebody who has never switched it on, and nothing comes by itself there.
    pub fn first() -> Self {
        Self { island: true, ..Self::default() }
    }
}

fn dir() -> PathBuf {
    std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())).unwrap_or_default()
}

impl Config {
    pub fn theme(&self) -> Option<&'static Theme> {
        THEMES.get(self.theme.wrapping_sub(1))
    }

    pub fn fall(&self) -> Option<&'static Fall> {
        match self.falling {
            1 => Some(&FLAKES),
            2 => Some(&PETALS),
            _ => None,
        }
    }

    /// What of it can be shown: Windows may be set to have nothing that is seen through, or nothing that moves by itself.
    fn allowed(&self, solid: bool, still: bool) -> Self {
        Self { glass: if solid { 0 } else { self.glass }, falling: if still { 0 } else { self.falling }, ..self.clone() }
    }

    /// The same as Windows is set now.
    pub fn shown(&self) -> Self {
        self.allowed(light::solid(), light::still())
    }

    /// What is to be there at a start. None = this is the first one.
    pub fn load() -> Option<Self> {
        std::fs::read_to_string(dir().join("settings.ini")).ok().map(|t| Self::read(&t))
    }

    /// What was there when the program ended by accident.
    pub fn last() -> Option<Self> {
        std::fs::read_to_string(dir().join("session.ini")).ok().map(|t| Self::read(&t))
    }

    /// What is not understood keeps its default: the file may be from another version.
    fn read(text: &str) -> Self {
        let mut c = Self::default();
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (on, n) = (v.trim() == "1", v.trim().parse::<f32>().ok().filter(|n| n.is_finite()).unwrap_or(1.));
            match k.trim() {
                "depth" => c.depth = on,
                "trim" => c.layout = (n.max(0.) as usize).min(LAYOUTS - 1),
                "glass" => c.glass = GLASS_KEYS[(n.max(0.) as usize).min(GLASS.len() - 1)].min(GLASSES - 1),
                "color" => c.color = hue::KEYS.iter().position(|k| *k == v.trim()).unwrap_or(0),
                // there were lamps once, which came close to those of Windows
                "mark" => c.mark = if matches!(v.trim(), "native" | "win11" | "lamps" | "1") { NATIVE } else { MERGED },
                "pull" => c.pull = on,
                "tiles" => c.tiles = on,
                "island" => c.island = on,
                "theme" => c.theme = THEMES.iter().position(|t| t.key == v.trim()).map_or(0, |i| i + 1),
                // it was a number once, and 1 went with the theme
                "falling" => c.falling = match v.trim() { "2" => 1, "3" => 2, v => FALL_KEYS.iter().position(|k| *k == v).unwrap_or(0) },
                "lang" => c.lang = LANG_KEYS.iter().position(|k| *k == v.trim()).unwrap_or(0),
                k => if let Some(i) = KEY_KEYS.iter().position(|n| *n == k) { c.keys[i] = Keys::read(v).unwrap_or(KEYS[i]) },
            }
        }
        // a file from before the third ones: what was chosen for something else stays that
        if c.keys[..2].contains(&c.keys[2]) {
            c.keys[2] = Keys::NONE;
        }
        c
    }

    fn text(&self) -> String {
        let b = |v: bool| v as u8;
        format!("depth={}\ntrim={}\nglass={}\ncolor={}\nmark={}\npull={}\ntiles={}\nisland={}\ntheme={}\nfalling={}\nlang={}\n{}={}\n{}={}\n{}={}\n", b(self.depth), self.layout, GLASS_KEYS[self.glass], hue::KEYS[self.color], MARK_KEYS[self.mark], b(self.pull), b(self.tiles), b(self.island), self.theme().map_or("none", |t| t.key), FALL_KEYS[self.falling], LANG_KEYS[self.lang], KEY_KEYS[0], self.keys[0].write(), KEY_KEYS[1], self.keys[1].write(), KEY_KEYS[2], self.keys[2].write())
    }

    /// From now on it starts like this.
    pub fn save(&self) {
        self.write("settings.ini");
    }

    /// Only for a start after a crash.
    pub fn note(&self) {
        self.write("session.ini");
    }

    fn write(&self, file: &str) {
        if let Err(e) = std::fs::write(dir().join(file), self.text()) {
            log!("ERROR the settings are not saved: {e}");
        }
    }
}

static NOW: std::sync::Mutex<Option<Config>> = std::sync::Mutex::new(None);
static COUNT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Hands the settings to the threads of all taskbars.
pub fn publish(c: Config) {
    *NOW.lock().unwrap() = Some(c);
    COUNT.fetch_add(1, std::sync::atomic::Ordering::Release);
}

/// The settings, when they are newer than `seen`.
pub fn newer(seen: &mut u64) -> Option<Config> {
    let n = COUNT.load(std::sync::atomic::Ordering::Acquire);
    (std::mem::replace(seen, n) != n).then(|| NOW.lock().unwrap().clone()).flatten()
}

const RUN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "TaskbarLab";

fn reg(args: &[&str]) -> Option<String> {
    let o = Command::new("reg").args(args).creation_flags(0x0800_0000).output().ok()?; // no console window
    o.status.success().then(|| String::from_utf8_lossy(&o.stdout).into_owned())
}

/// Whether this very program starts with Windows, and not one that was moved or deleted since.
pub fn autostart() -> bool {
    let mut v = [0u16; 1024];
    let mut n = size_of_val(&v) as u32;
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"), w!("TaskbarLab"), RRF_RT_REG_SZ, None, Some(v.as_mut_ptr() as _), Some(&mut n)) };
    let told = String::from_utf16_lossy(&v[..(n as usize / 2).min(v.len())]).to_lowercase();
    r.is_ok() && std::env::current_exe().is_ok_and(|e| told.contains(&e.display().to_string().to_lowercase()))
}

/// A program started by a packaged app writes to a private copy of the registry that Windows never reads at sign-in.
pub fn sandboxed() -> bool {
    use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
    let mut n = 0;
    unsafe { GetCurrentPackageFullName(&mut n, None) }.0 == 122 // the buffer is too small: there is a name
}

/// Switches the start of this very program with Windows on or off. It stays where it is.
pub fn set_autostart(on: bool) -> Result<(), String> {
    if !on {
        reg(&["delete", RUN, "/v", NAME, "/f"]);
        return Ok(());
    }
    if sandboxed() {
        return Err(T("请从资源管理器双击启动程序，再打开这一项", "請從檔案總管按兩下啟動程式，再開啟這一項", "Start the program from File Explorer first").say().into());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    reg(&["add", RUN, "/v", NAME, "/t", "REG_SZ", "/d", &format!("\"{}\" both 0", exe.display()), "/f"]).map(|_| ()).ok_or(T("无法写入开机启动项", "無法寫入開機啟動項目", "Cannot write the startup entry").say().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switches_of_windows_for_effects_come_first_and_the_choice_is_kept() {
        let c = Config { layout: 2, glass: MILK, falling: 1, theme: 1, ..Config::default() };
        assert_eq!(c.allowed(false, false), c);
        assert_eq!(c.allowed(true, false), Config { glass: 0, ..c.clone() });
        assert_eq!(c.allowed(false, true), Config { falling: 0, ..c.clone() });
        assert_eq!((c.glass, c.falling), (MILK, 1));
    }

    #[test]
    fn settings_come_back_as_they_were_written() {
        let c = Config { depth: true, layout: 1, glass: MILK, color: 4, mark: MERGED, pull: true, tiles: true, island: true, theme: 1, falling: 2, lang: 2, keys: [Keys::read("Ctrl+Alt+S").unwrap(), Keys::NONE, Keys::read("F9").unwrap()] };
        assert_eq!(Config::read(&c.text()), c);
        assert_eq!(Config::read(&Config::default().text()), Config::default());
        assert_eq!((Config::read(""), Config::default().glass, Config::default().mark), (Config::default(), 0, NATIVE), "as Windows has it");
    }

    #[test]
    fn only_the_very_first_start_brings_the_island() {
        assert!(Config::first() == Config { island: true, ..Config::default() } && Config::read(&Config::first().text()).island);
        assert!(!Config::read("depth=1").island && !Config::read("island=0").island);
    }

    #[test]
    fn who_had_chosen_what_is_put_away_gets_what_is_nearest() {
        assert_eq!(["trim=0", "trim=1", "trim=2", "trim=9"].map(|t| Config::read(t).layout), [0, 1, 1, 1]);
        assert_eq!(["glass=0", "glass=1", "glass=2", "glass=9"].map(|t| Config::read(t).glass), [0, MILK, MILK, MILK]);
    }

    #[test]
    fn an_old_or_broken_file_does_no_harm() {
        assert_eq!(["mark=0", "mark=1", "mark=2", "mark=win11", "mark=lamps", "mark=tabs", "mark=what"].map(|t| Config::read(t).mark), [MERGED, NATIVE, MERGED, NATIVE, NATIVE, MERGED, MERGED]);
        let c = Config::read("genie=1\nothers=1\nbounce=0.75\ncap=1\nspeed=nan\nfalling=99\ntheme=nothing\nnonsense\n=\n");
        assert_eq!((c.falling, c.theme), (0, 0));
        assert_eq!(Config::read("shot=S\npin=Ctrl+=").keys.map(Keys::text), ["F1", "Ctrl+=", "F8"], "one without Ctrl would stop all typing");
        assert_eq!(["shot=F8", "card=none", "shot=F8\ncard=F1"].map(|t| Config::read(t).keys[2].text()), ["", "", "F1"], "the same cannot mean both");
        assert_eq!(["falling=0", "falling=1", "falling=2", "falling=3"].map(|t| Config::read(t).falling), [0, 0, 1, 2]);
    }
}
