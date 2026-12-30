//! The program's own icon in the notification area and its menu.
use super::words::T;
use crate::{bar, icon, panel, snap::{self, Order}};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

pub const CLASS: PCWSTR = w!("taskbar_lab_tray");
const WM_ICON: u32 = WM_APP + 1;
pub const WM_OPEN: u32 = WM_APP + 2; // a second start asks the first one for its settings
static RESTARTED: AtomicU32 = AtomicU32::new(0);

pub fn hicon(n: usize) -> Result<HICON> {
    let i = icon::logo(n);
    unsafe {
        let mut bi = BITMAPINFO::default();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: n as i32, biHeight: -(n as i32), biPlanes: 1, biBitCount: 32, ..Default::default() };
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &bi, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let out = std::slice::from_raw_parts_mut(bits as *mut u8, n * n * 4);
        for (o, p) in out.chunks_exact_mut(4).zip(i.px.chunks_exact(4)) {
            // icons want colours that are not multiplied by their alpha
            let a = p[3].max(1) as u32;
            (0..3).for_each(|c| o[c] = (p[c] as u32 * 255 / a).min(255) as u8);
            o[3] = p[3];
        }
        let mask = CreateBitmap(n as i32, n as i32, 1, 1, None);
        let icon = CreateIconIndirect(&ICONINFO { fIcon: true.into(), hbmMask: mask, hbmColor: color, ..Default::default() });
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        icon
    }
}

fn data(h: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() }
}

fn add(h: HWND) {
    let mut d = data(h);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_ICON;
    d.hIcon = hicon(unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16) as usize * 2).unwrap_or_default();
    for (t, c) in d.szTip.iter_mut().zip(concat!("TaskbarLab ", env!("CARGO_PKG_VERSION")).encode_utf16()) {
        *t = c;
    }
    let _ = unsafe { Shell_NotifyIconW(NIM_ADD, &d) };
}

fn menu(h: HWND) {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let c = panel::config();
        let add = |flags, id, t: T| _ = AppendMenuW(m, flags, id, &HSTRING::from(t.say()));
        let keyed = |id, t: T, keys: String| _ = AppendMenuW(m, MF_STRING, id, &HSTRING::from(if keys.is_empty() { t.say().into() } else { format!("{}\t{keys}", t.say()) }));
        let tick = |on: bool| if on { MF_STRING | MF_CHECKED } else { MF_STRING };
        add(MF_STRING, 1, T("设置", "設定", "Settings"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        add(tick(c.depth), 2, T("立体图标", "立體圖示", "3D icons"));
        add(tick(c.layout > 0), 3, T("分段布局", "分段佈局", "Split layout"));
        add(tick(c.island), 10, T("功能岛", "功能島", "Island"));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        keyed(11, T("截图", "截圖", "Screenshot"), snap::keys(Order::Shot));
        keyed(12, T("贴图", "貼圖", "Pin the copied picture"), snap::keys(Order::Paste));
        let pins = snap::now();
        if pins.pins > 0 {
            add(MF_STRING, 13, if pins.hidden { T("显示贴图", "顯示貼圖", "Show pinned pictures") } else { T("收起贴图", "收起貼圖", "Hide pinned pictures") });
        }
        if c.tiles {
            add(MF_STRING, 8, T("快捷方块", "快捷方塊", "Quick tiles"));
        }
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, None);
        add(MF_STRING, 9, T("任务管理器", "工作管理員", "Task Manager"));
        add(MF_STRING, 5, T("Windows 任务栏设置", "Windows 工作列設定", "Windows taskbar settings"));
        add(MF_STRING, 7, T("打开日志", "開啟記錄檔", "Open log"));
        add(MF_STRING, 6, T("退出", "結束", "Quit"));
        let _ = SetMenuDefaultItem(m, 1, 0);
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(h); // else the menu stays when the user clicks elsewhere
        let pick = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, h, None);
        let _ = DestroyMenu(m);
        match pick.0 {
            1 => panel::open(),
            2 => panel::change(|c| c.depth = !c.depth),
            3 => panel::change(|c| c.layout = if c.layout > 0 { 0 } else { crate::taskbar::plan::SPLIT }),
            10 => panel::change(|c| c.island = !c.island),
            5 => _ = ShellExecuteW(None, w!("open"), w!("ms-settings:taskbar"), None, None, SW_SHOWNORMAL),
            6 => bar::quit(),
            11 => snap::ask(Order::Shot),
            12 => snap::ask(Order::Paste),
            13 => snap::ask(Order::Hide),
            8 => crate::tiles::toggle(),
            9 => _ = ShellExecuteW(None, w!("open"), w!("taskmgr.exe"), None, None, SW_SHOWNORMAL),
            7 => _ = ShellExecuteW(None, w!("open"), w!("notepad.exe"), &HSTRING::from(crate::log::path().as_os_str()), None, SW_SHOWNORMAL),
            _ => {}
        }
    }
}

/// The menu at the pointer, from somewhere else on this thread.
pub fn show() {
    if let Ok(h) = unsafe { FindWindowW(CLASS, None) } {
        menu(h);
    }
}

extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_ICON => match l.0 as u32 & 0xFFFF {
            WM_LBUTTONUP => panel::open(),
            WM_RBUTTONUP => menu(h),
            _ => {}
        },
        WM_OPEN => panel::open(),
        WM_CLOSE => bar::quit(), // "taskbar-lab stop"
        WM_SETTINGCHANGE => crate::sense::settings_changed(),
        _ if m == RESTARTED.load(Relaxed) && m != 0 => {
            // Explorer has started anew and our window went with the old taskbar: so do we
            add(h);
            bar::again();
        }
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

pub struct Menu(HWND);

impl Menu {
    pub fn new() -> Result<Self> {
        unsafe {
            let inst = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: CLASS, ..Default::default() });
            RESTARTED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
            let h = CreateWindowExW(WS_EX_TOOLWINDOW, CLASS, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(inst.into()), None)?;
            add(h);
            Ok(Self(h))
        }
    }
}

impl Drop for Menu {
    fn drop(&mut self) {
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data(self.0)) };
    }
}
