//! Reads the native taskbar through UI Automation and trims its empty parts with a window region.
use crate::bar::{self, here};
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
fn describe(path: &str) -> Option<String> {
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
                    "WidgetsButton" => out.widgets.push(b),
                    "SystemTrayIcon" | "NotifyItemIcon" => out.tray.push(b),
                    "StartButton" | "SearchButton" | "TaskViewButton" => out.apps.push(b),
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
        apart(&mut out.tray, out.bar.right - out.bar.left > out.bar.bottom - out.bar.top);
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

/// Puts them in the order in which they stand. After an icon was dragged in the tray it can be told to reach to the end of the bar: none
/// goes further than to the next one.
fn apart(b: &mut [Button], wide: bool) {
    b.sort_by_key(|b| if wide { b.rect.left } else { b.rect.top });
    for i in 1..b.len() {
        let next = b[i].rect;
        let r = &mut b[i - 1].rect;
        if wide && next.left > r.left { r.right = r.right.min(next.left) } else if !wide && next.top > r.top { r.bottom = r.bottom.min(next.top) }
    }
}

/// The buttons stand side by side. While they slide, some are reported at their old place and some at the new one.
pub fn in_line(b: &[Button]) -> bool {
    b.windows(2).all(|w| (w[1].rect.left - w[0].rect.right).abs().min((w[1].rect.top - w[0].rect.bottom).abs()) <= 3)
}

/// How far the last button stays away from the tray on a full bar.
const ROOM: f32 = 58.;

/// The final places of a row that has just gained or lost buttons, worked out ahead of the system's own animation:
/// side by side, from the same start as `old`, or around the middle of the bar as long as that leaves some room to the tray. When it does
/// not, Windows pushes the whole row back from there. `unit`: pixels to a logical one.
pub fn arranged(mut l: Layout, old: &Layout, unit: f32) -> Layout {
    let wide = l.bar.right - l.bar.left >= l.bar.bottom - l.bar.top;
    let ends = |r: &RECT| if wide { (r.left, r.right) } else { (r.top, r.bottom) };
    let (Some(was), (from, to)) = (union(&old.apps), ends(&l.bar)) else { return l };
    let (a, b) = ends(&was);
    let total: i32 = l.apps.iter().map(|b| { let (a, z) = ends(&b.rect); z - a }).sum();
    let limit = |l: &Layout| union(&l.tray).map_or(to, |t| ends(&t).0 - (ROOM * unit) as i32);
    let middle = |total: i32| (from + to - total) / 2;
    let centered = ((a + b) - (from + to)).abs() <= 8;
    let pushed = a < middle(b - a) && (b - limit(old)).abs() as f32 <= 5. * unit;
    let mut at = if centered || pushed { middle(total).min(limit(&l) - total) } else { a };
    for b in &mut l.apps {
        let (a, z) = ends(&b.rect);
        if wide { (b.rect.left, b.rect.right) = (at, at + z - a) } else { (b.rect.top, b.rect.bottom) = (at, at + z - a) }
        at += z - a;
    }
    l
}

fn region(parts: &[RECT], radius: i32) -> HRGN {
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for r in parts {
            // a region has no soft edges: it ends a pixel earlier, below the smooth edge the overlay draws where a piece rests
            let i = if radius > 0 && radius == here().round.load(Relaxed) { 1 } else { 0 };
            let one = CreateRoundRectRgn(r.left + i, r.top + i, r.right + 1 - i, r.bottom + 1 - i, (radius - i) * 2, (radius - i) * 2);
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        all
    }
}

/// What is left of the taskbar: `parts`, and while it is hidden the line that brings it back.
fn shape(parts: &[RECT], radius: i32) -> HRGN {
    let all = region(parts, radius);
    if here().away.load(Relaxed) {
        let (r, m) = (rest(bar_rect()), screen());
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let (x, y) = if w >= h { (0, if r.top <= m.top { h - LINE } else { 0 }) } else { (if r.left <= m.left { w - LINE } else { 0 }, 0) };
        unsafe {
            let line = if w >= h { CreateRectRgn(0, y, w, y + LINE) } else { CreateRectRgn(x, 0, x + LINE, h) };
            CombineRgn(Some(all), Some(all), Some(line), RGN_OR);
            let _ = DeleteObject(line.into());
        }
    }
    all
}

/// Cuts the taskbar down to `parts`. The system owns the region afterwards.
pub fn clip(parts: &[RECT], radius: i32) -> bool {
    hwnd().is_some_and(|b| unsafe { SetWindowRgn(b, Some(shape(parts, radius)), true) != 0 })
}

/// The same without waiting: Explorer has to agree, and that takes long while it is busy with a window that opens. Only
/// the latest shape counts. Gives it a number.
pub fn clip_soon(parts: Vec<RECT>, radius: i32) -> u64 {
    let b = here();
    let n = b.asked.fetch_add(1, Relaxed) + 1;
    b.worker.call_once(|| {
        bar::spawn(move || loop {
            let mut w = b.wanted.lock().unwrap();
            while w.is_none() {
                w = b.call.wait(w).unwrap();
            }
            let (n, parts, radius) = w.take().unwrap();
            let _busy = b.busy.lock();
            drop(w);
            clip(&parts, radius);
            b.done.store(n, Relaxed);
        });
    });
    *b.wanted.lock().unwrap() = Some((n, parts, radius));
    b.call.notify_one();
    n
}

/// The number of the shape the taskbar has now.
pub fn clipped_to() -> u64 {
    here().done.load(Relaxed)
}

/// Makes a taskbar invisible, or lets it be seen again. It keeps its place, its clicks and its picture (`frame`); only the screen
/// does not show it.
fn see_through(b: HWND, on: bool) -> bool {
    unsafe {
        let style = GetWindowLongW(b, GWL_EXSTYLE);
        let layer = WS_EX_LAYERED.0 as i32;
        if on {
            SetWindowLongW(b, GWL_EXSTYLE, style | layer);
            // without a trace of it the clicks would go through as well
            SetLayeredWindowAttributes(b, COLORREF(0), 1, LWA_ALPHA).is_ok()
        } else {
            if style & layer != 0 {
                let _ = SetLayeredWindowAttributes(b, COLORREF(0), 255, LWA_ALPHA);
                SetWindowLongW(b, GWL_EXSTYLE, style & !layer);
            }
            true
        }
    }
}

/// While ours shows everything the system's own taskbar is not to be seen: Windows puts it above ours for Task View, Start and more,
/// and whichever is on top then makes no difference. Explorer may take that back, so it is looked after.
pub fn veil(on: bool) {
    let b = here();
    let was = b.veiled.load(Relaxed);
    if !on && !was {
        return;
    }
    let Some(h) = hwnd() else { return };
    if on && was && unsafe { GetWindowLongW(h, GWL_EXSTYLE) } & WS_EX_LAYERED.0 as i32 != 0 {
        return;
    }
    b.veiled.store(on, Relaxed);
    if !see_through(h, on) {
        log!("ERROR the taskbar cannot be made invisible");
    }
    if !on {
        // its colours can be seen again
        b.still.store(crate::sense::now() + 40, Relaxed);
        crate::sense::ring(&[crate::sense::Cue::Colors]);
    }
}

/// Whether the taskbar still has the shape `clip` gave it: Explorer sets a region of its own.
pub fn clipped(parts: &[RECT], radius: i32) -> bool {
    let Some(bar) = hwnd() else { return false };
    unsafe {
        let (want, now) = (shape(parts, radius), CreateRectRgn(0, 0, 0, 0));
        let same = GetWindowRgn(bar, now) != RGN_ERROR && EqualRgn(want, now).as_bool();
        let _ = DeleteObject(want.into());
        let _ = DeleteObject(now.into());
        same
    }
}

/// Gives the taskbar its full shape back: Windows 11 itself keeps a region the size of the whole bar on it.
pub fn restore() -> bool {
    // nothing that was asked for before may come after it. A crash does not wait
    if let Ok(mut w) = here().wanted.try_lock() {
        *w = None;
    }
    for _ in 0..40 {
        if here().busy.try_lock().is_ok() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    hwnd().is_some_and(whole)
}

/// The same for every taskbar there is, without waiting for anything.
pub fn restore_all() -> bool {
    let main = unsafe { FindWindowW(w!("Shell_TrayWnd"), None) }.is_ok_and(whole);
    others().into_iter().fold(main, |ok, o| whole(o.0) && ok)
}

fn whole(b: HWND) -> bool {
    see_through(b, false);
    unsafe {
        let mut r = RECT::default();
        GetWindowRect(b, &mut r).is_ok() && SetWindowRgn(b, Some(CreateRectRgn(0, 0, r.right - r.left, r.bottom - r.top)), true) != 0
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

/// How wide the app buttons are compared with the usual 44, never more than 1: buttons with labels are longer.
pub fn narrow(l: &Layout, unit: f32) -> f32 {
    let wide = l.bar.right - l.bar.left > l.bar.bottom - l.bar.top;
    let mut w: Vec<i32> = l.apps.iter().filter(|b| b.id.starts_with("Appid: ")).map(|b| if wide { b.rect.right - b.rect.left } else { b.rect.bottom - b.rect.top }).collect();
    w.sort();
    w.get(w.len() / 2).map_or(1., |w| (*w as f32 / (44. * unit)).clamp(0.5, 1.))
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
        if f.is_invalid() || matches!(String::from_utf16_lossy(&class[..n]).as_str(), "ForegroundStaging" | "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow" | "XamlExplorerHostIslandWindow") {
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

/// What is left of a taskbar that has hidden itself. The line keeps its whole length then: touching it anywhere brings the
/// taskbar back.
const LINE: i32 = 2;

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
    fn an_icon_in_the_tray_ends_where_the_next_begins() {
        let b = |left, right| Button { id: "NotifyItemIcon".into(), name: String::new(), rect: RECT { left, top: 0, right, bottom: 72 } };
        let mut row = [b(57, 760), b(201, 249), b(105, 153), b(153, 201)];
        apart(&mut row, true);
        assert_eq!(row.map(|b| (b.rect.left, b.rect.right)), [(57, 105), (105, 153), (153, 201), (201, 249)]);
    }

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

    #[test]
    fn a_row_is_worked_out_as_windows_puts_it() {
        // 150 %: `n` buttons of 66 from `start`, a tray that begins at 2097
        let row = |start: i32, n: i32| {
            let b = |left, right| Button { id: "Appid: x".into(), name: String::new(), rect: RECT { left, top: 1368, right, bottom: 1440 } };
            Layout { bar: RECT { left: 0, top: 1368, right: 2560, bottom: 1440 }, apps: (0..n).map(|k| b(start + k * 66, start + (k + 1) * 66)).collect(), tray: vec![b(2097, 2560)], ..Default::default() }
        };
        let start = |old: Layout, n: i32| arranged(row(0, n), &old, 1.5).apps[0].rect.left;
        assert_eq!((start(row(950, 10), 11), start(row(950, 10), 9)), (917, 983), "there is room: around the middle");
        // 22 of them are in the middle and end at 2006; one more has no room to the right, and is pushed to the left by all its width
        assert_eq!(start(row(554, 22), 23), 2010 - 23 * 66);
        assert_eq!((start(row(492, 23), 24), start(row(492, 23), 22)), (2010 - 24 * 66, 554), "and back");
        assert_eq!(start(row(12, 10), 11), 12, "from the start of the bar");
    }
}
