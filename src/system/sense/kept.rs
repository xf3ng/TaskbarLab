//! What Windows only writes down: which of its buttons it shows, its colours, and the wallpaper. Whoever waits for one of these places to change
//! costs nothing meanwhile.
use super::{Cue, now, ring};
use crate::{bar::{self, here}, shown::{self, Shown}};
use std::sync::atomic::Ordering::Relaxed;
use std::time::Duration;
use windows::Win32::UI::WindowsAndMessaging::{PostThreadMessageW, WM_NULL};
use windows::core::*;

/// Something was changed in the settings of Windows: light or dark, colours, or what is on the taskbar.
pub fn settings_changed() {
    here().theme.store(true, Relaxed);
    here().papers.store(now(), Relaxed);
    here().long.store(now(), Relaxed);
    ring(&[Cue::Row, Cue::Colors]);
}

/// What has changed there.
#[derive(Clone, Copy, PartialEq)]
enum Kept {
    Row,
    Accent,
    Paper, // the wallpaper
}

/// Tells of every change where Windows keeps the settings of the taskbar, its accent colour and the wallpaper.
pub fn watch_settings() {
    use windows::Win32::System::Registry::*;
    for (path, kept) in [(shown::TASK_VIEW, Kept::Row), (shown::SEARCH, Kept::Row), (w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent"), Kept::Accent), (w!(r"Control Panel\Desktop"), Kept::Paper), (w!(r"Control Panel\Colors"), Kept::Paper), (w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Wallpapers"), Kept::Paper)] {
        let (path, search) = (path.0 as usize, path == shown::SEARCH);
        std::thread::spawn(move || unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(path as _), None, KEY_NOTIFY, &mut key).is_err() {
                return log!("ERROR the settings of the taskbar cannot be watched");
            }
            let mut last = Shown::read();
            while RegNotifyChangeKeyValue(key, false, REG_NOTIFY_CHANGE_LAST_SET, None, false).is_ok() {
                // much else is kept beside the search box
                if std::mem::replace(&mut last, Shown::read()) == last && search {
                    continue;
                }
                for b in bar::all() {
                    match kept {
                        Kept::Accent => {
                            b.theme.store(true, Relaxed);
                            let _ = PostThreadMessageW(b.thread.load(Relaxed), WM_NULL, Default::default(), Default::default());
                        }
                        Kept::Row => {
                            b.long.store(now(), Relaxed);
                            b.bell.ring(&[Cue::Row]);
                        }
                        Kept::Paper => another_paper(b),
                    }
                }
            }
        });
    }
    std::thread::spawn(watch_papers);
}

fn another_paper(b: &bar::Bar) {
    b.papers.store(now(), Relaxed);
    b.bell.ring(&[Cue::Colors]);
}

/// Tells of every change where Windows keeps the pictures of the desktop. Spotlight and slide shows tell nobody of another one, but it is put there
/// first; a plain colour is only in the registry.
fn watch_papers() {
    use windows::Win32::{Storage::FileSystem::*, Foundation::WAIT_OBJECT_0, System::Threading::{INFINITE, WaitForSingleObject}};
    let Some(home) = std::env::var_os("APPDATA") else { return };
    let path = HSTRING::from(std::path::Path::new(&home).join(r"Microsoft\Windows\Themes").as_os_str());
    unsafe {
        let Ok(h) = FindFirstChangeNotificationW(&path, true, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE) else {
            return log!("ERROR the pictures of the desktop cannot be watched");
        };
        while WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0 {
            bar::all().iter().for_each(|b| another_paper(b));
            std::thread::sleep(Duration::from_millis(200)); // it is written in many steps
            if FindNextChangeNotification(h).is_err() {
                return;
            }
        }
    }
}
