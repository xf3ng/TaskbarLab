//! The native taskbar: its window, its buttons through UI Automation, and where it stands.
use crate::{bar::here, items, tray};
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

#[derive(Clone, Debug, PartialEq)]
pub struct Button {
    pub id: String, // "StartButton", "Appid: Chrome", "SystemTrayIcon", ...
    pub name: String,
    pub rect: RECT,
}

/// What is on the taskbar, split into the parts that stay visible.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Layout {
    pub bar: RECT,
    pub apps: Vec<Button>,
    pub tray: Vec<Button>,
    pub widgets: Vec<Button>,
    pub other: Vec<Button>, // not known: only listed
}

pub fn hwnd() -> Option<HWND> {
    let Some(name) = &here().screen else { return unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok() } };
    let h = HWND(here().hwnd.load(Relaxed) as _);
    if !h.is_invalid() && unsafe { IsWindow(Some(h)) }.as_bool() {
        return Some(h);
    }
    let h = others().into_iter().find(|o| o.1 == *name)?.0;
    here().hwnd.store(h.0 as isize, Relaxed);
    Some(h)
}

/// Looks for the taskbar again, it may stand on another screen now.
pub fn forget() {
    here().hwnd.store(0, Relaxed);
}

/// The taskbars of all screens but the main one, with the names of the screens.
pub fn others() -> Vec<(HWND, String)> {
    let (mut out, mut last) = (vec![], None);
    while let Ok(h) = unsafe { FindWindowExW(None, last, w!("Shell_SecondaryTrayWnd"), None) } {
        last = Some(h);
        let mut m = MONITORINFOEXW::default();
        m.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if unsafe { IsWindowVisible(h).as_bool() && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m as *mut _ as _).as_bool() } {
            out.push((h, String::from_utf16_lossy(&m.szDevice).trim_end_matches('\0').to_string()));
        }
    }
    out
}

fn monitor() -> HMONITOR {
    unsafe {
        let Some(name) = &here().screen else { return MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
        let is = |h: HMONITOR| {
            let mut m = MONITORINFOEXW::default();
            m.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            GetMonitorInfoW(h, &mut m as *mut _ as _).as_bool() && String::from_utf16_lossy(&m.szDevice).trim_end_matches('\0') == name
        };
        let last = HMONITOR(here().monitor.load(Relaxed) as _);
        if is(last) {
            return last;
        }
        unsafe extern "system" fn each(h: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
            unsafe { (*(all.0 as *mut Vec<HMONITOR>)).push(h) };
            true.into()
        }
        let mut all: Vec<HMONITOR> = vec![];
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize));
        let h = all.into_iter().find(|h| is(*h)).unwrap_or_default();
        here().monitor.store(h.0 as isize, Relaxed);
        h
    }
}

/// Which button a window belongs to: by the id it gives itself, its package, its program file or the name of the program.
pub fn button_of<'a>(h: HWND, apps: impl Iterator<Item = &'a Button> + Clone) -> Option<String> {
    use windows::Win32::Storage::{EnhancedStorage::PKEY_AppUserModel_ID, Packaging::Appx::GetApplicationUserModelId};
    use windows::Win32::System::Threading::*;
    use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
    let by = |id: &str| (!id.is_empty()).then(|| apps.clone().find(|b| b.id.strip_prefix("Appid: ").is_some_and(|i| i.eq_ignore_ascii_case(id))).map(|b| b.id.clone())).flatten();
    unsafe {
        // folders: Explorer does not say it of itself
        let mut class = [0u16; 32];
        let n = GetClassNameW(h, &mut class) as usize;
        if String::from_utf16_lossy(&class[..n]) == "CabinetWClass" {
            return by("Microsoft.Windows.Explorer");
        }
        let own = SHGetPropertyStoreForWindow::<IPropertyStore>(h).and_then(|s| s.GetValue(&PKEY_AppUserModel_ID)).map(|v| v.to_string()).unwrap_or_default();
        if let Some(b) = by(&own) {
            return Some(b);
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut id, mut n) = ([0u16; 260], 260u32);
        let package = GetApplicationUserModelId(p, &mut n, Some(PWSTR(id.as_mut_ptr()))).is_ok().then(|| String::from_utf16_lossy(&id[..n.saturating_sub(1) as usize]));
        let (mut path, mut n) = ([0u16; 1024], 1024u32);
        let path = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut n).is_ok().then(|| String::from_utf16_lossy(&path[..n as usize])).unwrap_or_default();
        let _ = CloseHandle(p);
        if let Some(b) = package.and_then(|p| by(&p)).or_else(|| by(&path)) {
            return Some(b);
        }
        // "{folder}\Tencent\Weixin\Weixin.exe": the folder is given by a number
        let low = path.to_lowercase();
        let end = |b: &&Button| b.id.split_once("}\\").is_some_and(|(_, e)| low.ends_with(&format!("\\{}", e.to_lowercase())));
        if let Some(b) = apps.clone().find(end) {
            return Some(b.id.clone());
        }
        let name = describe(&path)?;
        let mut same = apps.filter(|b| b.name.starts_with(&name) || b.name.contains(&format!("- {name} -")));
        same.next().filter(|_| same.next().is_none()).map(|b| b.id.clone())
    }
}

/// What a program file calls itself.
pub fn describe(path: &str) -> Option<String> {
    use windows::Win32::Storage::FileSystem::*;
    let path = HSTRING::from(path);
    unsafe {
        let n = GetFileVersionInfoSizeW(&path, None);
        if n == 0 {
            return None;
        }
        let mut data = vec![0u8; n as usize];
        GetFileVersionInfoW(&path, None, n, data.as_mut_ptr() as _).ok()?;
        let (mut at, mut len) = (std::ptr::null_mut(), 0);
        if !VerQueryValueW(data.as_ptr() as _, w!("\\VarFileInfo\\Translation"), &mut at, &mut len).as_bool() || len < 4 {
            return None;
        }
        let lang = std::slice::from_raw_parts(at as *const u16, 2);
        let key = HSTRING::from(format!("\\StringFileInfo\\{:04x}{:04x}\\FileDescription", lang[0], lang[1]));
        if !VerQueryValueW(data.as_ptr() as _, &key, &mut at, &mut len).as_bool() || len < 3 {
            return None;
        }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(at as *const u16, len as usize)).trim_end_matches('\0').trim().to_string()).filter(|s| s.chars().count() > 1)
    }
}

pub fn union<'a>(b: impl IntoIterator<Item = &'a Button>) -> Option<RECT> {
    b.into_iter().map(|b| b.rect).reduce(|a, r| RECT { left: a.left.min(r.left), top: a.top.min(r.top), right: a.right.max(r.right), bottom: a.bottom.max(r.bottom) })
}

pub struct Reader {
    uia: IUIAutomation,
    cache: IUIAutomationCacheRequest,
    buttons: IUIAutomationCondition,
}

impl Reader {
    pub fn new() -> Result<Self> {
        unsafe {
            let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
            let cache = uia.CreateCacheRequest()?;
            for p in [UIA_AutomationIdPropertyId, UIA_NamePropertyId, UIA_BoundingRectanglePropertyId, UIA_ControlTypePropertyId] {
                cache.AddProperty(p)?;
            }
            let buttons = uia.CreateTrueCondition()?;
            Ok(Self { uia, cache, buttons })
        }
    }

    /// The icons in the tray of the main screen, and its taskbar.
    pub fn main_tray(&self) -> Result<(HWND, RECT, Vec<Button>)> {
        let mut r = RECT::default();
        unsafe {
            let bar = FindWindowW(w!("Shell_TrayWnd"), None)?;
            GetWindowRect(bar, &mut r)?;
            Ok((bar, r, self.icons(bar)?))
        }
    }

    /// The icons of programs in the tray, or in the window for the hidden ones.
    pub fn icons(&self, h: HWND) -> Result<Vec<Button>> {
        unsafe {
            let only = self.uia.CreatePropertyCondition(UIA_AutomationIdPropertyId, &"NotifyItemIcon".into())?;
            let all = self.uia.ElementFromHandle(h)?.FindAllBuildCache(TreeScope_Descendants, &only, &self.cache)?;
            let icons = (0..all.Length()?).map(|i| {
                let e = all.GetElement(i)?;
                Ok(Button { id: e.CachedAutomationId()?.to_string(), name: e.CachedName()?.to_string(), rect: e.CachedBoundingRectangle()? })
            });
            icons.collect()
        }
    }

    pub fn read(&self) -> Result<Layout> {
        let bar = hwnd().ok_or_else(|| Error::new(E_FAIL, "no taskbar"))?;
        let mut out = Layout::default();
        unsafe {
            GetWindowRect(bar, &mut out.bar)?;
            let all = self.uia.ElementFromHandle(bar)?.FindAllBuildCache(TreeScope_Descendants, &self.buttons, &self.cache)?;
            for i in 0..all.Length()? {
                let e = all.GetElement(i)?;
                if e.CachedControlType()? != UIA_ButtonControlTypeId {
                    continue;
                }
                let b = Button { id: e.CachedAutomationId()?.to_string(), name: e.CachedName()?.to_string(), rect: e.CachedBoundingRectangle()? };
                if b.rect.right <= b.rect.left {
                    continue;
                }
                match b.id.as_str() {
                    items::WIDGETS => out.widgets.push(b),
                    "SystemTrayIcon" | "NotifyItemIcon" => out.tray.push(b),
                    "StartButton" | items::SEARCH | items::TASK_VIEW => out.apps.push(b),
                    id if id.starts_with("Appid: ") => out.apps.push(b),
                    _ => out.other.push(b),
                }
            }
        }
        // what stands right next to the apps belongs to them, like the button for those that do not fit
        if let Some(u) = union(&out.apps) {
            let wide = out.bar.right - out.bar.left > out.bar.bottom - out.bar.top;
            let ends = |r: &RECT| if wide { (r.left, r.right) } else { (r.top, r.bottom) };
            let ((a, z), near) = (ends(&u), if wide { out.bar.bottom - out.bar.top } else { out.bar.right - out.bar.left });
            let (close, far) = std::mem::take(&mut out.other).into_iter().partition(|b| { let (p, q) = ends(&b.rect); p >= a - near && q <= z + near });
            out.other = far;
            out.apps.extend::<Vec<Button>>(close);
            out.apps.sort_by_key(|b| ends(&b.rect).0);
        }
        tray::apart(&mut out.tray, out.bar.right - out.bar.left > out.bar.bottom - out.bar.top);
        trim_start(&mut out.apps, out.bar.right - out.bar.left > out.bar.bottom - out.bar.top);
        // while its own menu is open the taskbar can report no buttons at all: that is never a layout to follow
        if !out.apps.iter().any(|b| b.id == "StartButton") || (out.tray.is_empty() && here().screen.is_none()) {
            return Err(Error::new(E_ABORT, "the taskbar is busy"));
        }
        // a taskbar that hides itself reports nonsense on its way
        if bar_rect() != out.bar || !at_rest() {
            return Err(Error::new(E_ABORT, "the taskbar is hidden or moving"));
        }
        Ok(out)
    }
}

/// At the very end of the bar the start button reaches out to the edge of the screen, and its icon is not in its middle any
/// more. What counts is a button as wide as the others, around the icon.
fn trim_start(apps: &mut [Button], wide: bool) {
    let long = |b: &Button| if wide { b.rect.right - b.rect.left } else { b.rect.bottom - b.rect.top };
    let Some(usual) = apps.iter().filter(|b| b.id != "StartButton").map(long).min() else { return };
    for b in apps.iter_mut().filter(|b| b.id == "StartButton" && usual > 0) {
        if long(b) > usual + 4 {
            if wide { b.rect.left = b.rect.right - usual } else { b.rect.top = b.rect.bottom - usual }
        }
    }
}

pub fn bar_rect() -> RECT {
    let mut r = RECT::default();
    if let Some(b) = hwnd() {
        let _ = unsafe { GetWindowRect(b, &mut r) };
    }
    r
}

/// Pixels per logical pixel of the taskbar: 48 of them are its usual height.
pub fn unit(bar: RECT, dpi: f32) -> f32 {
    let (w, h) = (bar.right - bar.left, bar.bottom - bar.top);
    if w > h && h > 0 { h as f32 / 48. } else { dpi }
}

/// On a taskbar of any screen.
pub fn on_bar(p: POINT) -> bool {
    let r = bar_rect();
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

/// A program covers the whole monitor: the taskbar is behind it, and so should we be.
pub fn full_screen() -> bool {
    // maximized windows fill the screen when the taskbar hides itself, and it comes up over them
    if hides() && !away(bar_rect()) {
        return false;
    }
    unsafe {
        let f = GetForegroundWindow();
        let mut class = [0u16; 64];
        let n = GetClassNameW(f, &mut class) as usize;
        if f.is_invalid() || matches!(String::from_utf16_lossy(&class[..n]).as_str(), "ForegroundStaging" | "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow" | "taskbar_lab_shot" | "taskbar_lab_pin") {
            return false;
        }
        let (mut r, mut m) = (RECT::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
        let mon = monitor();
        MonitorFromWindow(f, MONITOR_DEFAULTTONEAREST) == mon
            && GetWindowRect(f, &mut r).is_ok()
            && GetMonitorInfoW(mon, &mut m).as_bool()
            && GetWindowLongW(f, GWL_STYLE) as u32 & WS_CAPTION.0 != WS_CAPTION.0
            && r.left <= m.rcMonitor.left && r.top <= m.rcMonitor.top && r.right >= m.rcMonitor.right && r.bottom >= m.rcMonitor.bottom
    }
}

/// Whether what is in front is a part of Windows itself and no window with a button.
pub fn of_the_shell() -> bool {
    matches!(front_class().as_str(), "XamlExplorerHostIslandWindow" | "ForegroundStaging" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow" | "TopLevelWindowForOverflowXamlIsland" | "Progman" | "WorkerW" | "")
}

/// Whether the taskbar itself is in front: something on it was clicked that is no app, like Task View.
pub fn itself() -> bool {
    matches!(front_class().as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

/// Whether the button of the mouse is down.
pub fn held() -> bool {
    unsafe { GetAsyncKeyState(VK_LBUTTON.0 as i32) < 0 }
}

/// Whether it is held on the taskbar: something there may be on its way to another place.
pub fn gripped() -> bool {
    let mut p = POINT::default();
    held() && unsafe { GetCursorPos(&mut p) }.is_ok() && on_bar(p)
}

/// What kind of window is in front.
pub fn front_class() -> String {
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(GetForegroundWindow(), &mut class) } as usize;
    String::from_utf16_lossy(&class[..n])
}

/// The monitor the taskbar is on.
pub fn screen() -> RECT {
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(monitor(), &mut m) };
    m.rcMonitor
}

/// Which edge of the screen the taskbar is at: whether it stands at a side, and whether at the left or the top one.
pub fn edge() -> (bool, bool) {
    let (r, m) = (rest(bar_rect()), screen());
    let side = r.right - r.left < r.bottom - r.top;
    (side, if side { r.left <= m.left } else { r.top <= m.top })
}

/// Where a taskbar now at `r` stands when it is out. It hides across the edge of the screen it is on.
pub fn rest(r: RECT) -> RECT {
    let m = screen();
    let dx = (m.left - r.left).max(0) - (r.right - m.right).max(0);
    let dy = (m.top - r.top).max(0) - (r.bottom - m.bottom).max(0);
    RECT { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy }
}

pub fn at_rest() -> bool {
    let r = bar_rect();
    r == rest(r)
}

/// Whether so little of it is left that it counts as hidden.
pub fn away(r: RECT) -> bool {
    let out = rest(r);
    (r.left - out.left).abs().max((r.top - out.top).abs()) > (r.right - r.left).min(r.bottom - r.top) * 7 / 8
}

/// Whether Windows hides the taskbar when it is not used: no room is kept for it then.
fn hides() -> bool {
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(monitor(), &mut m) };
    let (r, w) = (rest(bar_rect()), m.rcWork);
    let (x, y) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
    x >= w.left && x < w.right && y >= w.top && y < w.bottom
}

/// The lock screen or an elevation prompt is shown: the desktop cannot be seen.
pub fn locked() -> bool {
    use windows::Win32::System::StationsAndDesktops::*;
    unsafe {
        match OpenInputDesktop(DESKTOP_CONTROL_FLAGS(0), false, DESKTOP_READOBJECTS) {
            Ok(d) => {
                let _ = CloseDesktop(d);
                false
            }
            Err(_) => true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_button_at_the_edge_counts_as_wide_as_the_others() {
        let b = |id: &str, left, right| Button { id: id.into(), name: String::new(), rect: RECT { left, top: 0, right, bottom: 72 } };
        let mut row = [b("StartButton", 0, 83), b("TaskViewButton", 82, 148), b("Appid: x", 148, 214)];
        trim_start(&mut row, true);
        assert_eq!((row[0].rect.left, row[0].rect.right, row[1].rect.left), (17, 83, 82));
        let mut middle = [b("StartButton", 751, 819), b("Appid: x", 819, 885)];
        trim_start(&mut middle, true);
        assert_eq!(middle[0].rect.left, 751, "as it is in the middle of the bar");
    }

}
