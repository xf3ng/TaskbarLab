//! Which of its own buttons Windows is set to show: Task View and the search box. That is told at the very moment it is switched, before
//! anything moves, and need not be found out from the taskbar. What really stands there counts in the end: a rule of the company can hide them
//! all the same.
use crate::native::{Button, Layout};
use crate::{frame, items::{SEARCH as BOX, TASK_VIEW as VIEW}, row};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::Win32::Foundation::RECT;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::core::{PCWSTR, w};

/// Where it is kept.
pub const TASK_VIEW: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");
pub const SEARCH: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Search");

/// Whether the search is an icon with its name, as it was read the last time.
static NAMED: AtomicBool = AtomicBool::new(false);
pub fn named() -> bool {
    NAMED.load(Relaxed)
}

/// 0 = it is hidden. The search box can also be an icon (1), the box (2), or an icon with its name (3).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Shown {
    pub task_view: u32,
    pub search: u32,
}

impl Shown {
    pub fn read() -> Self {
        let get = |path: PCWSTR, name: PCWSTR| {
            let (mut v, mut n) = (1u32, 4u32);
            let _ = unsafe { RegGetValueW(HKEY_CURRENT_USER, path, name, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) };
            v
        };
        let now = Self { task_view: get(TASK_VIEW, w!("ShowTaskViewButton")), search: get(SEARCH, w!("SearchboxTaskbarMode")) };
        NAMED.store(now.search == 3, Relaxed);
        now
    }

    fn both(self) -> [(&'static str, u32); 2] {
        [(BOX, self.search), (VIEW, self.task_view)]
    }
}

/// The buttons as they were when they were last there, for each way in which they can be shown.
#[derive(Default)]
pub struct Known(HashMap<(&'static str, u32), Button>);

impl Known {
    pub fn learn(&mut self, l: &Layout, now: Shown) {
        for (id, how) in now.both() {
            if let Some(b) = l.apps.iter().find(|b| b.id == id && how > 0) {
                self.0.insert((id, how), b.clone());
            }
        }
    }

    /// The row after the switch from `was` to `now`, at its final places. None = it cannot be told ahead, or nothing changes. `all`: this
    /// taskbar has every button there is.
    pub fn switched(&self, l: &Layout, was: Shown, now: Shown, all: bool, unit: f32) -> Option<Layout> {
        let (mut apps, mut other) = (l.apps.clone(), false);
        for ((id, a), (_, b)) in was.both().into_iter().zip(now.both()).filter(|(a, b)| a.1 != b.1) {
            let at = apps.iter().position(|b| b.id == id);
            other = true;
            if b == 0 {
                apps.remove(at?);
                continue;
            }
            let new = self.0.get(&(id, b)).cloned().or_else(|| {
                // that of Task View is like every icon
                let n = (44. * frame::app()).round() as i32;
                (id == VIEW && all).then(|| Button { id: id.into(), name: String::new(), rect: RECT { left: 0, top: 0, right: n, bottom: n } })
            })?;
            match at {
                Some(i) => apps[i] = new,
                None if a == 0 => {
                    // first Start, then the search box, then Task View
                    let i = apps.iter().take_while(|b| b.id == "StartButton" || id == VIEW && b.id == BOX).count();
                    apps.insert(i, new);
                }
                None => return None,
            }
        }
        (other && row::in_line(&l.apps)).then(|| row::placed(Layout { apps, ..l.clone() }, l, unit))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_switch_is_followed_before_windows_does_it() {
        crate::bar::enter("a switch".into());
        frame::set_units(1.5, 1.5);
        let b = |id: &str, left, long, top, bottom| Button { id: id.into(), name: String::new(), rect: RECT { left, top, right: left + long, bottom } };
        // as they were recorded, 150 %: with both, and without Task View
        let row = |start: i32, task: bool| {
            let mut apps = vec![b("StartButton", start, 68, 1368, 1440), b("SearchButton", start + 71, 330, 1380, 1428)];
            let mut at = start + 404;
            for id in ["TaskViewButton"].into_iter().filter(|_| task).map(String::from).chain((0..13).map(|k| format!("Appid: {k}"))) {
                apps.push(b(&id, at, 66, 1368, 1440));
                at += 66;
            }
            Layout { bar: RECT { left: 0, top: 1368, right: 2560, bottom: 1440 }, apps, ..Default::default() }
        };
        let (with, without) = (row(616, true), row(649, false));
        let set = |task_view, search| Shown { task_view, search };
        let mut known = Known::default();
        assert_eq!(known.switched(&with, set(1, 2), set(0, 2), true, 1.5).unwrap(), without);
        assert_eq!(known.switched(&without, set(0, 2), set(1, 2), true, 1.5).unwrap(), with, "also when it was never seen");
        assert!(known.switched(&with, set(1, 2), set(1, 2), true, 1.5).is_none());
        // how long the box is has to be seen once
        let none = known.switched(&with, set(1, 2), set(1, 0), true, 1.5).unwrap();
        assert_eq!((none.apps[0].rect.left, none.apps[1].id.as_str(), none.apps[1].rect.left), (784, "TaskViewButton", 852));
        assert!(known.switched(&none, set(1, 0), set(1, 2), true, 1.5).is_none());
        known.learn(&with, set(1, 2));
        assert_eq!(known.switched(&none, set(1, 0), set(1, 2), true, 1.5).unwrap(), with);
    }
}
