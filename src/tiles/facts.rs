//! What the tiles say and do. Nothing is looked up while they are not shown, nothing is sent anywhere, and nothing is changed.
use crate::settings::words::T;
use std::collections::HashMap;
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::{Com::*, DataExchange::*, Diagnostics::ToolHelp::*, Memory::*, Ole::CF_UNICODETEXT, ProcessStatus::*, Threading::*};
use windows::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
use windows::core::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Address,
    Disk,
    Memory,
    AppData,
    Temp,
    Startup,
}

pub const ALL: [Kind; 6] = [Kind::Address, Kind::Disk, Kind::Memory, Kind::AppData, Kind::Temp, Kind::Startup];

/// What was found out the last time.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Facts {
    pub address: Option<String>, // of this computer in its network
    pub free: Option<u64>,       // on the disk of Windows, bytes
    pub hungry: Option<(String, u64)>, // the program that takes the most memory, and how much
    pub known: bool,
}

impl Facts {
    /// Takes a few hundredths of a second: not for the thread that draws.
    pub fn read() -> Self {
        Self { address: address(), free: free(), hungry: hungry(), known: true }
    }
}

impl Kind {
    /// In the font of Windows for signs.
    pub fn sign(self) -> char {
        match self {
            Kind::Address => '\u{E968}',
            Kind::Disk => '\u{EDA2}',
            Kind::Memory => '\u{EEA1}',
            Kind::AppData => '\u{E8B7}',
            Kind::Temp => '\u{EA99}',
            Kind::Startup => '\u{E945}',
        }
    }

    /// The large line and the small one.
    pub fn says(self, f: &Facts) -> (String, String) {
        let one = |t: T| t.say().to_string();
        let open = || one(T("打开文件夹", "開啟資料夾", "Open folder"));
        let wait = || String::from("…");
        match self {
            Kind::Address => (f.address.clone().unwrap_or_else(|| if f.known { one(T("没有连网", "沒有連線", "Not connected")) } else { wait() }), one(T("本机 IP", "本機 IP", "IP address"))),
            Kind::Disk => (f.free.map_or_else(wait, |n| T("剩 {}", "剩 {}", "{} free").say().replace("{}", &size(n))), format!("{} {}", drive().trim_end_matches(':'), T("盘", "槽", "drive").say())),
            Kind::Memory => {
                let what = one(T("最占内存", "最占記憶體", "Most memory"));
                f.hungry.as_ref().map_or_else(|| (wait(), what.clone()), |(name, n)| (name.clone(), format!("{what} {}", size(*n))))
            }
            Kind::AppData => ("AppData".into(), open()),
            Kind::Temp => (one(T("临时文件", "暫存檔", "Temp files")), open()),
            Kind::Startup => (one(T("启动项", "啟動應用程式", "Startup apps")), one(T("打开设置", "開啟設定", "Open settings"))),
        }
    }

    /// Does what it is for. True = the text was copied, else something opens.
    pub fn act(self, f: &Facts) -> bool {
        let home = |name: &str| std::env::var(name).unwrap_or_default();
        match self {
            Kind::Address => return f.address.as_ref().is_some_and(|a| copy(a).is_ok()),
            Kind::Disk => open(format!("{}\\", drive())),
            Kind::Memory => open("taskmgr.exe".into()),
            // the folder that holds both, Roaming and Local
            Kind::AppData => open(format!("{}\\AppData", home("USERPROFILE"))),
            Kind::Temp => open(home("TEMP")),
            Kind::Startup => open("ms-settings:startupapps".into()),
        }
        false
    }
}

/// Whatever has to be started for it can take a while.
fn open(what: String) {
    std::thread::spawn(move || unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        ShellExecuteW(None, w!("open"), &HSTRING::from(what), None, None, SW_SHOWNORMAL);
    });
}

fn copy(text: &str) -> Result<()> {
    unsafe {
        OpenClipboard(None)?;
        let done = (|| {
            EmptyClipboard()?;
            let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
            let m = GlobalAlloc(GMEM_MOVEABLE, t.len() * 2)?;
            let p = GlobalLock(m) as *mut u16;
            if p.is_null() {
                return Err(Error::from_thread());
            }
            std::ptr::copy_nonoverlapping(t.as_ptr(), p, t.len());
            let _ = GlobalUnlock(m);
            SetClipboardData(CF_UNICODETEXT.0 as u32, Some(HANDLE(m.0)))?; // from now on it belongs to Windows
            Ok(())
        })();
        let _ = CloseClipboard();
        done
    }
}

fn drive() -> String {
    std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())
}

/// The address the way out would be taken from. Nothing is sent: that is only how Windows is asked for it.
pub fn address() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    let a = s.local_addr().ok()?.ip();
    (!a.is_unspecified() && !a.is_loopback()).then(|| a.to_string())
}

fn free() -> Option<u64> {
    let mut n = 0u64;
    unsafe { GetDiskFreeSpaceExW(&HSTRING::from(format!("{}\\", drive())), Some(&mut n), None, None) }.ok()?;
    Some(n)
}

/// As Windows writes it: 86 GB, 3.1 GB, 640 MB.
fn size(n: u64) -> String {
    let (gb, mb) = (n as f64 / (1u64 << 30) as f64, n as f64 / (1u64 << 20) as f64);
    if gb >= 10. { format!("{gb:.0} GB") } else if gb >= 1. { format!("{gb:.1} GB") } else { format!("{mb:.0} MB") }
}

/// All processes of one program count together. Those of Windows itself do not let themselves be asked.
fn hungry() -> Option<(String, u64)> {
    let mut all: HashMap<String, u64> = HashMap::new();
    unsafe {
        let s = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(s, &mut e).is_ok();
        while more {
            if let Ok(p) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, e.th32ProcessID) {
                let mut m = PROCESS_MEMORY_COUNTERS_EX2 { cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32, ..Default::default() };
                let (mut path, mut n) = ([0u16; 1024], 1024u32);
                let told = GetProcessMemoryInfo(p, &mut m as *mut _ as _, m.cb).is_ok();
                if told && QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n).is_ok() {
                    // what is its own, as Task Manager counts it
                    *all.entry(String::from_utf16_lossy(&path[..n as usize])).or_default() += m.PrivateWorkingSetSize as u64;
                }
                let _ = CloseHandle(p);
            }
            more = Process32NextW(s, &mut e).is_ok();
        }
        let _ = CloseHandle(s);
    }
    let (path, n) = all.into_iter().max_by_key(|a| a.1).filter(|a| a.1 > 0)?;
    Some((called(&path).unwrap_or_else(|| stem(&path)), n))
}

/// "C:\a\chrome.exe" is chrome.
fn stem(path: &str) -> String {
    let name = path.rsplit('\\').next().unwrap_or(path);
    name.strip_suffix(".exe").or(name.strip_suffix(".EXE")).unwrap_or(name).into()
}

/// The name a program gives itself.
fn called(path: &str) -> Option<String> {
    let path = HSTRING::from(path);
    unsafe {
        let n = GetFileVersionInfoSizeW(&path, None);
        if n == 0 {
            return None;
        }
        let mut all = vec![0u8; n as usize];
        GetFileVersionInfoW(&path, None, n, all.as_mut_ptr() as _).ok()?;
        let ask = |what: &HSTRING| {
            let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
            (VerQueryValueW(all.as_ptr() as _, what, &mut p, &mut n).as_bool() && n > 0 && !p.is_null()).then_some((p as *const u16, n as usize))
        };
        let (lang, words) = ask(h!("\\VarFileInfo\\Translation"))?;
        if words < 4 {
            return None;
        }
        let what = HSTRING::from(format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", *lang, *lang.add(1)));
        let (text, n) = ask(&what)?;
        let name = String::from_utf16_lossy(std::slice::from_raw_parts(text, n));
        let name = name.trim_end_matches('\0').trim();
        (!name.is_empty()).then(|| name.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_written_as_windows_does() {
        assert_eq!([92_341_796_864, 3_328_599_654, 671_088_640].map(size), ["86 GB", "3.1 GB", "640 MB"]);
    }

    #[test]
    fn every_tile_says_something_before_and_after() {
        assert_eq!(stem("C:\\a b\\chrome.exe"), "chrome");
        let f = Facts::read();
        assert!(f.known && f.free.is_some_and(|n| n > 0) && f.hungry.as_ref().is_some_and(|h| h.1 > 1 << 20 && !h.0.is_empty()));
        for k in ALL {
            for f in [&Facts::default(), &f] {
                let (large, small) = k.says(f);
                assert!(!large.is_empty() && !small.is_empty() && !large.contains("{}"), "{k:?}");
            }
        }
    }
}
