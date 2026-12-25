//! The settings window. Every change works at once and lasts until the program ends; what is to be there at the next start is said for
//! every row on its own.
use super::{menu, words::{self, LANGS, T, wide}};
use crate::{bar, config::{self, Config, FALLS, GLASS, MARKS}, light, theme::THEMES};
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Direct2D::{Common::*, *}, DirectWrite::*, Dwm::*, Gdi::*};
use windows::Win32::System::{Com::{CLSCTX_INPROC_SERVER, CoCreateInstance}, LibraryLoader::GetModuleHandleW};
use windows::Win32::UI::HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem};
use windows::Win32::UI::{Input::KeyboardAndMouse::*, Shell::{ITaskbarList, TaskbarList}};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::*;

enum Kind {
    Toggle(fn(&mut Config) -> &mut bool),
    Autostart,
    Choice(fn(&mut Config) -> &mut usize, fn() -> Vec<T>),
    Pair(fn(&mut Config) -> &mut bool, [T; 2]), // the same for off and on
    Buttons,
}
// only text that is never changed
unsafe impl Sync for Kind {}
impl Kind {
    /// The names to choose from and how wide each is, for the kinds that have some.
    fn names(&self) -> Option<(f32, Vec<&'static str>)> {
        let names: Vec<_> = match self {
            Kind::Choice(_, names) => names(),
            Kind::Pair(_, names) => names.to_vec(),
            _ => return None,
        }.into_iter().map(T::say).collect();
        // none is narrower than the others, so that the piece can slide
        Some((names.iter().map(|n| wide(n, 14.) + 16.).fold(64., f32::max).ceil(), names))
    }
    /// Takes the choice of `from` over.
    fn copy(&self, from: &mut Config, to: &mut Config) {
        match self {
            Kind::Toggle(get) | Kind::Pair(get, _) => *get(to) = *get(from),
            Kind::Choice(get, _) => *get(to) = *get(from),
            _ => {}
        }
    }
    fn chosen(&self, c: &mut Config) -> usize {
        match self {
            Kind::Choice(get, ..) => *get(c),
            Kind::Pair(get, ..) | Kind::Toggle(get) => *get(c) as usize,
            _ => 0,
        }
    }
}
struct Row {
    card: usize, // those of one card stand together
    label: T,
    hint: T,
    kind: Kind,
}

const fn row(card: usize, label: T, hint: T, kind: Kind) -> Row {
    Row { card, label, hint, kind }
}

/// One below the other.
static ROWS: [Row; 10] = [
    row(START, T("开机启动", "開機啟動", "Start with Windows"), T("登录 Windows 后自动运行", "登入 Windows 後自動執行", "Runs when you sign in"), Kind::Autostart),
    row(START, T("语言", "語言", "Language"), T("Language", "Language", "语言 / 語言"), Kind::Choice(|c| &mut c.lang, || LANGS.to_vec())),
    row(BAR, T("布局", "佈局", "Layout"), T("分段后只留有内容的部分", "分段後只留有內容的部分", "Split keeps only what is used"), Kind::Pair(|c| &mut c.trim, [T("原生", "原生", "Native"), T("分段", "分段", "Split")])),
    row(BAR, T("材质", "材質", "Material"), T("玻璃透出背后的壁纸", "玻璃透出背後的桌布", "Glass shows the wallpaper"), Kind::Choice(|c| &mut c.glass, || GLASS.to_vec())),
    row(BAR, T("应用状态", "應用狀態", "App state"), T("运行中和当前窗口的样子", "執行中和目前視窗的樣子", "How running apps are marked"), Kind::Choice(|c| &mut c.mark, || MARKS.to_vec())),
    row(BAR, T("节日主题", "節日主題", "Festive theme"), T("给任务栏换上节日的样子", "為工作列換上節日的樣子", "Dresses the taskbar up"), Kind::Choice(|c| &mut c.theme, || std::iter::once(T("无", "無", "None")).chain(THEMES.iter().map(|t| t.name)).collect())),
    row(BAR, T("飘落效果", "飄落效果", "Falling"), T("从任务栏上飘过", "從工作列上飄過", "Drifts over the taskbar"), Kind::Choice(|c| &mut c.falling, || FALLS.to_vec())),
    row(ICONS, T("图标样式", "圖示樣式", "Icons"), T("立体图标有厚度，会倾斜", "立體圖示有厚度，會傾斜", "3D icons are thick and tilt"), Kind::Pair(|c| &mut c.depth, [T("原生", "原生", "Native"), T("立体", "立體", "3D")])),
    row(ICONS, T("拖出落位", "拖出定位", "Drag to snap"), T("图标拖到屏幕一边或一角", "圖示拖到螢幕一邊或一角", "Pull an icon to a side or corner"), Kind::Toggle(|c| &mut c.pull)),
    row(BUTTONS, T("", "", ""), T("", "", ""), Kind::Buttons),
];
const START: usize = 0;
const BAR: usize = 1;
const ICONS: usize = 2;
const BUTTONS: usize = 3;
/// What the whole window can do: from the left to the right.
const DEEDS: [T; 4] = [T("全部设为默认", "全部設為預設", "Save all"), T("恢复默认", "恢復預設", "Restore"), T("全部原生", "全部原生", "All native"), T("退出程序", "結束程式", "Quit")];
const PIN: usize = usize::MAX; // in place of a choice: it is to be there at every start
const TOP: f32 = 10.;
const SIDE: f32 = 24.;
const GAP: f32 = 14.;
const LINE: f32 = 58.;

/// How wide a card is: English takes more room.
fn span() -> f32 {
    if words::english() { 480. } else { 428. }
}

fn width() -> f32 {
    2. * SIDE + span()
}

#[derive(Default)]
struct State {
    config: Option<Config>,
    kept: Config, // as it is at every start
    changed: bool,
    hwnd: Option<HWND>,
    screen: isize, // the one it was on when its button came there
    target: Option<ID2D1HwndRenderTarget>,
    auto: bool,
    error: String,
    hot: Option<(usize, usize)>,
    focus: Option<(usize, usize)>, // shown once the keyboard is used
    slide: [(f32, f32); ROWS.len()], // the two ends of the blue piece of every row, on their way to the choice
}
thread_local! { static S: RefCell<State> = RefCell::default(); }

pub fn init(c: Config, kept: Config) {
    words::speak(kept.lang);
    S.with_borrow_mut(|s| (s.config, s.kept) = (Some(c), kept));
}

/// Whether a row can be kept for the next start on its own.
fn pins(i: usize) -> bool {
    ROWS[i].card != START && ROWS[i].card != BUTTONS
}

/// Whether it is already what the next start brings.
fn kept(i: usize) -> bool {
    S.with_borrow_mut(|s| { let mut c = s.config.clone().unwrap_or_default(); ROWS[i].kind.chosen(&mut c) == ROWS[i].kind.chosen(&mut s.kept) })
}

/// Keeps the choice of this row, or of all, for the next start.
fn keep(row: Option<usize>) {
    S.with_borrow_mut(|s| {
        let mut c = s.config.clone().unwrap_or_default();
        for r in ROWS.iter().enumerate().filter(|(i, _)| row.is_none_or(|r| r == *i)) {
            r.1.kind.copy(&mut c, &mut s.kept);
        }
        s.kept.save();
    });
    redraw();
}

/// The words behind the name of a row that say so, or offer it.
fn pin(i: usize, (left, top): (f32, f32)) -> (D2D_RECT_F, &'static str) {
    let t = if kept(i) { T("默认", "預設", "default") } else { T("设为默认", "設為預設", "Keep") }.say();
    let l = left + 16. + wide(ROWS[i].label.say(), 14.) + 10.;
    (D2D_RECT_F { left: l, top: top + 8., right: l + wide(t, 12.) + 4., bottom: top + 31. }, t)
}
pub fn config() -> Config {
    S.with_borrow(|s| s.config.clone().unwrap_or_default())
}
pub fn change(f: impl FnOnce(&mut Config)) {
    S.with_borrow_mut(|s| {
        f(s.config.get_or_insert_default());
        s.changed = true;
    });
    redraw();
}
/// The settings if they changed since the last call.
pub fn take() -> Option<Config> {
    S.with_borrow_mut(|s| std::mem::take(&mut s.changed).then(|| s.config.clone()).flatten())
}
/// Where the blue piece of a row belongs.
fn goal(r: &Row, c: &mut Config, auto: bool) -> f32 {
    match &r.kind {
        Kind::Toggle(get) => *get(c) as u8 as f32,
        Kind::Autostart => auto as u8 as f32,
        k => k.chosen(c) as f32,
    }
}

/// Moves the blue pieces on: the end in front hurries, the other one follows, so a piece is drawn out like a drop on its way.
/// False when all are where they belong.
fn slide(dt: f32) -> bool {
    S.with_borrow_mut(|s| {
        let (mut c, auto, mut busy) = (s.config.clone().unwrap_or_default(), s.auto, false);
        for (at, r) in s.slide.iter_mut().zip(&ROWS) {
            let to = goal(r, &mut c, auto);
            let go = |v: f32, to: f32, quick: f32| if (to - v).abs() < 0.01 { to } else { v + (to - v) * (1. - (-quick * dt).exp()) };
            let right = at.0 + at.1 < 2. * to + 1.;
            let (left, right) = if right { (13., 30.) } else { (30., 13.) };
            *at = (go(at.0, to, left), go(at.1, to + 1., right));
            busy |= *at != (to, to + 1.);
        }
        busy
    })
}

/// One step of what moves in the window, with every picture of the taskbar. A timer of its own would keep the thread both share
/// busy, and the taskbar would wait. True while something moves.
pub fn step(dt: f32) -> bool {
    if S.with_borrow(|s| s.hwnd.is_none()) {
        return false;
    }
    let before = S.with_borrow(|s| s.slide);
    let busy = slide(dt);
    if before != S.with_borrow(|s| s.slide) {
        redraw();
    }
    busy
}

fn redraw() {
    if let Some(h) = S.with_borrow(|s| s.hwnd) {
        let _ = unsafe { InvalidateRect(Some(h), None, false) };
    }
}

/// Whether a card begins with this row.
fn first(i: usize) -> bool {
    i == 0 || ROWS[i - 1].card != ROWS[i].card
}

/// The upper left corner of every row and the height of everything, in logical pixels.
fn tops() -> ([(f32, f32); ROWS.len()], f32) {
    let (mut y, mut out) = (TOP, [(0., 0.); ROWS.len()]);
    for i in 0..ROWS.len() {
        y += if first(i) { GAP } else { 0. };
        out[i] = (SIDE, y);
        y += LINE;
    }
    (out, y + 20.)
}

fn button((left, top): (f32, f32), k: usize) -> D2D_RECT_F {
    let w = (span() - 24.) / 4.;
    let l = left + k as f32 * (w + 8.);
    D2D_RECT_F { left: l, top: top + 9., right: l + w, bottom: top + 49. }
}

/// One of `all` choices, each `w` wide.
fn choice((left, top): (f32, f32), w: f32, all: usize, k: usize) -> D2D_RECT_F {
    let l = left + span() - 16. - w * (all - k) as f32;
    D2D_RECT_F { left: l, top: top + 13., right: l + w, bottom: top + 45. }
}

/// Pixels per unit of the layout: the display scaling, or less when the window had to be made smaller to fit.
fn zoom(h: HWND) -> f32 {
    let mut r = RECT::default();
    let _ = unsafe { GetClientRect(h, &mut r) };
    (r.bottom as f32 / tops().1).max(0.3)
}

/// Closes the window and gives back what it was painted with. Direct2D ends the program with an error when that is left to
/// the very end.
pub fn close() {
    if let Some(h) = S.with_borrow(|s| s.hwnd) {
        let _ = unsafe { DestroyWindow(h) };
    }
    S.with_borrow_mut(|s| s.target = None);
}

fn title() -> HSTRING {
    HSTRING::from(format!("{} {}", T("TaskbarLab 设置", "TaskbarLab 設定", "TaskbarLab Settings").say(), env!("CARGO_PKG_VERSION")))
}

/// Another language: other words need another width. The right edge stays.
fn reword(h: HWND) {
    let mut r = RECT::default();
    unsafe {
        let _ = SetWindowTextW(h, &title());
        let _ = GetWindowRect(h, &mut r);
        let mut inside = RECT::default();
        let _ = GetClientRect(h, &mut inside);
        let w = (width() * zoom(h)).round() as i32 + (r.right - r.left) - (inside.right - inside.left);
        let _ = SetWindowPos(h, None, r.right - w, r.top, w, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

pub fn open() {
    if let Some(h) = S.with_borrow(|s| s.hwnd) {
        unsafe {
            let _ = ShowWindow(h, SW_RESTORE);
            let _ = SetForegroundWindow(h);
        }
        return;
    }
    let made = || -> Result<HWND> {
        unsafe {
            let inst = GetModuleHandleW(None)?;
            let class = w!("taskbar_lab_settings");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: inst.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
            let dpi = GetDpiForSystem();
            let mut area = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut area as *mut _ as _), Default::default())?;
            let k = (dpi as f32 / 96.).min((area.bottom - area.top - 70) as f32 / tops().1).min((area.right - area.left - 40) as f32 / width());
            let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
            let mut r = RECT { left: 0, top: 0, right: (width() * k) as i32, bottom: (tops().1 * k) as i32 };
            AdjustWindowRectExForDpi(&mut r, style, false, WINDOW_EX_STYLE(0), dpi)?;
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            // where the tray is: lower right, but for a taskbar at the top or the left
            let (side, near) = crate::native::edge();
            let x = if side && near { area.left + 24 } else { area.right - w - 24 };
            let y = if !side && near { area.top + 24 } else { (area.bottom - h - 24).max(area.top) };
            let hwnd = CreateWindowExW(WINDOW_EX_STYLE(0), class, &title(), style, x, y, w, h, None, None, Some(inst.into()), None)?;
            for (n, kind) in [(16usize, ICON_SMALL), (32, ICON_BIG)] {
                if let Ok(i) = menu::hicon(n * 2) {
                    SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(i.0 as isize)));
                }
            }
            Ok(hwnd)
        }
    };
    match made() {
        Ok(h) => {
            let auto = config::autostart();
            S.with_borrow_mut(|s| (s.hwnd, s.auto, s.focus) = (Some(h), auto, None));
            slide(f32::INFINITY);
            let dark = i32::from(!light::apps());
            unsafe {
                let _ = DwmSetWindowAttribute(h, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
                // not seen before it is painted: a window without anything in it is black
                let on = BOOL::from(true);
                let _ = DwmSetWindowAttribute(h, DWMWA_CLOAK, &on as *const _ as _, 4);
                let _ = ShowWindow(h, SW_SHOW);
                let _ = UpdateWindow(h);
                let _ = DwmFlush();
                let off = BOOL::from(false);
                let _ = DwmSetWindowAttribute(h, DWMWA_CLOAK, &off as *const _ as _, 4);
                let _ = SetForegroundWindow(h);
            }
        }
        Err(e) => eprintln!("settings window: {e}"),
    }
}

fn press(i: usize, k: usize) {
    if k == PIN {
        return keep(Some(i));
    }
    match &ROWS[i].kind {
        Kind::Toggle(get) => change(|c| *get(c) = !*get(c)),
        Kind::Autostart => {
            let on = !S.with_borrow(|s| s.auto);
            let r = config::set_autostart(on);
            S.with_borrow_mut(|s| {
                s.auto = if r.is_ok() { on } else { !on };
                s.error = r.err().unwrap_or_default();
            });
            redraw();
        }
        Kind::Buttons if k == 0 => keep(None),
        // the language is no look
        Kind::Buttons if k < 3 => {
            let to = if k == 1 { S.with_borrow(|s| s.kept.clone()) } else { Config::default() };
            change(|c| *c = Config { lang: c.lang, ..to });
        }
        Kind::Buttons => bar::quit(),
        Kind::Choice(get, ..) => {
            change(|c| *get(c) = k);
            if ROWS[i].card == START {
                // that is kept at once: nobody wants to say it twice
                keep(Some(i));
                words::speak(k);
                if let Some(h) = S.with_borrow(|s| s.hwnd) {
                    reword(h);
                }
            }
        }
        Kind::Pair(get, ..) => change(|c| *get(c) = k == 1),
    }
}

fn hit(x: f32, y: f32) -> Option<(usize, usize)> {
    let within = |r: D2D_RECT_F| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
    let t = tops().0;
    let i = (0..ROWS.len()).find(|i| x >= t[*i].0 && x < t[*i].0 + span() && y >= t[*i].1 && y < t[*i].1 + LINE)?;
    if pins(i) && within(pin(i, t[i]).0) && !kept(i) {
        return Some((i, PIN));
    }
    if let (Kind::Pair(get, _), Some((w, _))) = (&ROWS[i].kind, ROWS[i].kind.names()) {
        // of two there is only one to change to, wherever the click lands
        let (a, b) = (choice(t[i], w, 2, 0), choice(t[i], w, 2, 1));
        return within(D2D_RECT_F { right: b.right, ..a }).then(|| (i, !*get(&mut config()) as usize));
    }
    if let Some((w, names)) = ROWS[i].kind.names() {
        return (0..names.len()).find(|k| within(choice(t[i], w, names.len(), *k))).map(|k| (i, k));
    }
    match &ROWS[i].kind {
        Kind::Buttons => (0..DEEDS.len()).find(|k| within(button(t[i], *k))).map(|k| (i, k)),
        _ => Some((i, 0)),
    }
}

fn key(code: u16) -> bool {
    let all: Vec<(usize, usize)> = (0..ROWS.len()).flat_map(|i| (0..if matches!(ROWS[i].kind, Kind::Buttons) { DEEDS.len() } else { 1 }).map(move |k| (i, k))).collect();
    let at = S.with_borrow(|s| s.focus).and_then(|f| all.iter().position(|a| *a == f));
    let go = |n: usize| S.with_borrow_mut(|s| s.focus = Some(all[n % all.len()]));
    let back = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    match VIRTUAL_KEY(code) {
        VK_TAB if back => go(at.map_or(all.len() - 1, |a| a + all.len() - 1)),
        VK_UP => go(at.map_or(all.len() - 1, |a| a + all.len() - 1)),
        VK_TAB | VK_DOWN => go(at.map_or(0, |a| a + 1)),
        VK_SPACE | VK_RETURN => if let Some(a) = at {
            let kind = &ROWS[all[a].0].kind;
            let next = kind.names().map_or(all[a].1, |(_, names)| (kind.chosen(&mut config()) + 1) % names.len());
            press(all[a].0, next)
        },
        VK_LEFT | VK_RIGHT => {
            if let Some((i, _)) = at.map(|a| all[a]) {
                if let Some((_, names)) = ROWS[i].kind.names() {
                    let now = ROWS[i].kind.chosen(&mut config());
                    press(i, if code == VK_LEFT.0 { now.saturating_sub(1) } else { (now + 1).min(names.len() - 1) });
                }
            }
        }
        // the same as a click on the words behind its name
        VK_D => if let Some((i, _)) = at.map(|a| all[a]).filter(|a| pins(a.0)) {
            press(i, PIN)
        },
        _ => return false,
    }
    redraw();
    true
}

fn paint(h: HWND) -> Result<()> {
    unsafe {
        let k = zoom(h);
        let rt = match S.with_borrow(|s| s.target.clone()) {
            Some(t) => t,
            None => {
                let f: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
                let mut r = RECT::default();
                GetClientRect(h, &mut r)?;
                let t = f.CreateHwndRenderTarget(
                    &D2D1_RENDER_TARGET_PROPERTIES { dpiX: 96. * k, dpiY: 96. * k, ..Default::default() },
                    &D2D1_HWND_RENDER_TARGET_PROPERTIES { hwnd: h, pixelSize: D2D_SIZE_U { width: r.right as u32, height: r.bottom as u32 }, presentOptions: D2D1_PRESENT_OPTIONS_IMMEDIATELY },
                )?;
                S.with_borrow_mut(|s| s.target = Some(t.clone()));
                t
            }
        };
        let dw: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let (font, locale) = words::font();
        let format = |size: f32| dw.CreateTextFormat(font, None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, locale);
        let (body, small) = (format(14.)?, format(12.)?);
        let light = light::apps();
        let ink = |l: u32, d: u32| { let v = if light { l } else { d }; rt.CreateSolidColorBrush(&D2D1_COLOR_F { r: (v >> 16 & 255) as f32 / 255., g: (v >> 8 & 255) as f32 / 255., b: (v & 255) as f32 / 255., a: 1. }, None) };
        let (text, dim, card, line) = (ink(0x1b1c1f, 0xf3f4f6)?, ink(0x5f636b, 0xa9aeb8)?, ink(0xffffff, 0x2c2f35)?, ink(0xe6e8ec, 0x3c4048)?);
        let (blue, off, knob, side, red) = (ink(0x0067c0, 0x4cc2ff)?, ink(0x868b94, 0x8d929c)?, ink(0xffffff, 0x16181c)?, ink(0xc3c9d2, 0x17191d)?, ink(0xb3261e, 0xff9d94)?);
        let hover = ink(0xf4f6f9, 0x343840)?;
        let say = |s: &str, f: &IDWriteTextFormat, r: D2D_RECT_F, b: &ID2D1SolidColorBrush| {
            let _ = f.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_LEADING);
            let _ = f.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
            rt.DrawText(&s.encode_utf16().collect::<Vec<_>>(), f, &r, b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
        };
        let fill = |r: D2D_RECT_F, rad: f32, b: &ID2D1SolidColorBrush| rt.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: rad, radiusY: rad }, b);
        let rect = |l: f32, t: f32, r: f32, b: f32| D2D_RECT_F { left: l, top: t, right: r, bottom: b };

        rt.BeginDraw();
        rt.Clear(Some(&if light { D2D1_COLOR_F { r: 0.953, g: 0.957, b: 0.965, a: 1. } } else { D2D1_COLOR_F { r: 0.125, g: 0.133, b: 0.149, a: 1. } }));
        let (error, hot, focus, slides) = S.with_borrow(|s| (s.error.clone(), s.hot, s.focus, s.slide));
        let t = tops().0;
        for i in 0..ROWS.len() {
            let r = &ROWS[i];
            let (x, y) = t[i];
            let far = x + span();
            if !first(i) {
                rt.DrawLine(windows_numerics::Vector2 { X: x + 16., Y: y }, windows_numerics::Vector2 { X: far - 16., Y: y }, &line, 1., None);
            } else if r.card != BUTTONS {
                // the whole card, with the same thickness as the icons
                let n = ROWS.iter().filter(|n| n.card == r.card).count();
                fill(rect(x, y + 3., far, y + n as f32 * LINE + 3.), 10., &side);
                fill(rect(x, y, far, y + n as f32 * LINE), 10., &card);
            }
            let hint = if matches!(r.kind, Kind::Autostart) && !error.is_empty() { &error } else { r.hint.say() };
            let end = match r.kind.names() {
                Some((w, names)) => choice((x, y), w, names.len(), 0).left - 8.,
                None => far - 70.,
            };
            if !hint.is_empty() {
                say(r.label.say(), &body, rect(x + 16., y + 8., end, y + 31.), &text);
                say(hint, &small, rect(x + 16., y + 29., end, y + 50.), if hint == error { &red } else { &dim });
            }
            if pins(i) {
                let (at, t) = pin(i, (x, y));
                say(t, &small, at, if kept(i) { &off } else { &blue });
                if hot == Some((i, PIN)) {
                    rt.DrawLine(windows_numerics::Vector2 { X: at.left, Y: at.bottom - 3. }, windows_numerics::Vector2 { X: at.right - 4., Y: at.bottom - 3. }, &blue, 1., None);
                }
            }
            let mut ring = None;
            let (from, to) = slides[i];
            if matches!(r.kind, Kind::Toggle(_) | Kind::Autostart) {
                let (l, m) = (far - 16. - 42., y + LINE / 2.);
                fill(rect(l, m - 11., l + 42., m + 11.), 11., if from + to > 2. { &blue } else { &off });
                fill(rect(l + 4. + 20. * from, m - 7., l - 2. + 20. * to, m + 7.), 7., &knob);
                ring = Some(rect(l - 4., m - 15., l + 46., m + 15.));
            }
            match &r.kind {
                Kind::Choice(..) | Kind::Pair(..) => {
                    let (w, names) = r.kind.names().unwrap_or_default();
                    let place = |k: usize| choice((x, y), w, names.len(), k);
                    let (a, b) = (place(0), place(names.len() - 1));
                    fill(D2D_RECT_F { right: b.right, ..a }, 8., &line);
                    if let Some(r) = hot.filter(|h| h.0 == i && h.1 != PIN).map(|h| place(h.1)) {
                        fill(rect(r.left + 3., r.top + 3., r.right - 3., r.bottom - 3.), 6., &hover);
                    }
                    let _ = body.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                    let _ = body.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                    let write = |b: &ID2D1SolidColorBrush| {
                        for (k, name) in names.iter().enumerate() {
                            rt.DrawText(&name.encode_utf16().collect::<Vec<_>>(), &body, &place(k), b, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                        }
                    };
                    write(&text);
                    // the same once more, seen only where the blue piece is
                    let piece = rect(a.left + w * from + 3., a.top + 3., a.left + w * to - 3., a.bottom - 3.);
                    fill(piece, 6., &blue);
                    rt.PushAxisAlignedClip(&piece, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                    write(&knob);
                    rt.PopAxisAlignedClip();
                    ring = Some(rect(a.left - 4., a.top - 4., b.right + 4., b.bottom + 4.));
                }
                Kind::Buttons => {
                    for (k, name) in DEEDS.iter().map(|d| d.say()).enumerate() {
                        let b = button((x, y), k);
                        fill(D2D_RECT_F { top: b.top + 3., bottom: b.bottom + 3., ..b }, 8., &side);
                        fill(b, 8., if hot == Some((i, k)) { &hover } else { &card });
                        let _ = body.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                        let _ = body.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                        rt.DrawText(&name.encode_utf16().collect::<Vec<_>>(), &body, &b, if k == DEEDS.len() - 1 { &red } else { &text }, D2D1_DRAW_TEXT_OPTIONS_NONE, DWRITE_MEASURING_MODE_NATURAL);
                        if focus == Some((i, k)) {
                            ring = Some(rect(b.left - 3., b.top - 3., b.right + 3., b.bottom + 5.));
                        }
                    }
                }
                _ => {}
            }
            if let (Some(r), true) = (ring, focus.is_some_and(|f| f.0 == i)) {
                rt.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r, radiusX: 8., radiusY: 8. }, &text, 2., None);
            }
        }
        rt.EndDraw(None, None)
    }
}

/// Gives the window a new button. After it was dragged to another screen Windows leaves the old one on the taskbar it came from.
fn anew(h: HWND) -> Result<()> {
    unsafe {
        let list: ITaskbarList = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER)?;
        list.HrInit()?;
        list.DeleteTab(h)?;
        list.AddTab(h)?;
        list.ActivateTab(h)
    }
}

extern "system" fn wndproc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let at = || {
        let k = zoom(h);
        ((l.0 & 0xFFFF) as i16 as f32 / k, (l.0 >> 16 & 0xFFFF) as i16 as f32 / k)
    };
    match m {
        WM_PAINT => {
            if let Err(e) = paint(h) {
                eprintln!("settings: {e}");
                S.with_borrow_mut(|s| s.target = None);
            }
            let _ = unsafe { ValidateRect(Some(h), None) };
        }
        WM_ERASEBKGND => return LRESULT(1),
        WM_LBUTTONDOWN => {
            let (x, y) = at();
            S.with_borrow_mut(|s| s.focus = None);
            if let Some((i, k)) = hit(x, y) {
                press(i, k);
            }
        }
        WM_MOUSEMOVE => {
            let (x, y) = at();
            let hot = hit(x, y);
            if S.with_borrow_mut(|s| std::mem::replace(&mut s.hot, hot) != hot) {
                redraw();
            }
        }
        WM_KEYDOWN if w.0 as u16 == VK_ESCAPE.0 => _ = unsafe { DestroyWindow(h) },
        WM_KEYDOWN if key(w.0 as u16) => {}
        // another scaling: Windows tells how big it is to be on that screen
        WM_DPICHANGED => unsafe {
            let r = &*(l.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        },
        WM_SIZE => {
            S.with_borrow_mut(|s| s.target = None);
            redraw();
        }
        WM_ENTERSIZEMOVE => S.with_borrow_mut(|s| s.screen = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }.0 as isize),
        WM_EXITSIZEMOVE => {
            let now = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) }.0 as isize;
            if S.with_borrow_mut(|s| std::mem::replace(&mut s.screen, now)) != now {
                if let Err(e) = anew(h) {
                    log!("ERROR the button of the settings stays where it was: {e}");
                }
            }
        }
        WM_DESTROY => S.with_borrow_mut(|s| (s.hwnd, s.target, s.error) = (None, None, String::new())),
        _ => return unsafe { DefWindowProcW(h, m, w, l) },
    }
    LRESULT(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn of_two_a_click_anywhere_takes_the_other() {
        let i = ROWS.iter().position(|r| matches!(r.kind, Kind::Pair(..))).unwrap();
        let (x, y) = tops().0[i];
        let (y, left, right) = (y + LINE / 2., x + span() - 16. - 64. * 1.5, x + span() - 16. - 32.);
        for x in [left, right, left, left] {
            let was = ROWS[i].kind.chosen(&mut config());
            let (row, k) = hit(x, y).unwrap();
            press(row, k);
            assert_eq!(ROWS[i].kind.chosen(&mut config()), 1 - was);
        }
    }

    #[test]
    fn every_choice_can_be_clicked_and_fits_beside_its_name_in_every_language() {
        for lang in 1..LANGS.len() {
            words::speak(lang);
            for (i, r) in ROWS.iter().enumerate() {
                let Some((w, names)) = r.kind.names() else { continue };
                let (label, first) = (r.label.say(), choice((0., 0.), w, names.len(), 0).left);
                // with the longest there can be behind it
                assert!(first > 16. + wide(label, 14.) + 10. + if pins(i) { 52. } else { 0. }, "{label} {first}");
                assert!(16. + wide(r.hint.say(), 12.) < first, "{}", r.hint.say());
                for k in 0..names.len() {
                    let c = choice(tops().0[i], w, names.len(), k);
                    assert_eq!(hit((c.left + c.right) / 2., (c.top + c.bottom) / 2.).map(|h| h.0), Some(i));
                }
            }
            assert!(DEEDS.iter().all(|d| wide(d.say(), 14.) < (span() - 24.) / 4.));
        }
    }

    #[test]
    fn a_change_is_only_kept_when_that_is_said() {
        words::speak(1);
        let i = ROWS.iter().position(|r| r.label.0 == "材质").unwrap();
        change(|c| c.glass = 0);
        assert!(kept(i));
        change(|c| c.glass = 2);
        assert!(!kept(i));
        let at = pin(i, tops().0[i]).0;
        assert_eq!(hit(at.left + 3., at.top + 9.), Some((i, PIN)));
        ROWS[i].kind.copy(&mut config(), &mut S.with_borrow(|s| s.kept.clone()));
        S.with_borrow_mut(|s| s.kept.glass = 2);
        assert!(kept(i) && hit(at.left + 3., at.top + 9.) != Some((i, PIN)));
    }

    #[test]
    fn the_blue_piece_arrives_and_a_new_click_turns_it() {
        slide(f32::INFINITY);
        change(|c| c.falling = 2);
        slide(0.03);
        change(|c| c.falling = 0);
        let steps = (0..200).take_while(|_| slide(0.007)).count();
        assert!(steps < 120, "{steps}");
        let i = ROWS.iter().position(|r| r.label.0 == "飘落效果").unwrap();
        assert_eq!(S.with_borrow(|s| s.slide[i]), (0., 1.));
    }
}
