//! What everything on the screen is made with, and what all of it goes by.
use crate::{config::{Config, NATIVE}, image::Image, skin::Skin, state::Side, taskbar::plan};
use windows::Graphics::DirectX::{DirectXAlphaMode, DirectXPixelFormat};
use windows::UI::{Color, Composition::*};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Direct3D::*, Direct3D11::*, Dwm::{DWMWA_EXCLUDED_FROM_PEEK, DwmSetWindowAttribute}};
use windows::System::DispatcherQueueController;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::Win32::System::{LibraryLoader::GetModuleHandleW, Threading::GetCurrentThreadId, WinRT::{*, Composition::*}};
use windows::Win32::UI::WindowsAndMessaging::*;
use std::mem::ManuallyDrop;
use windows::core::*;
use windows_numerics::Vector2;

/// The taskbar as it is now. Both halves, the bar and its icons, go by this and need not know each other.
#[derive(Clone, Default)]
pub struct Look {
    pub config: Config,
    pub scale: f32,
    pub light: bool,
    pub labels: bool, // buttons with text: the system's own row stays
    pub at: RECT,     // where it was last
    pub paper: bool,  // the windows of programs are light
    pub glass: bool,  // the material is there, clear or milky. How things look on it: `skin()`
    pub low: bool,    // what is seen of the bar is lower than the bar, with round corners
    pub holes: bool,  // the system's own row has lost icons
    pub lit: bool,    // lamps and signs have to be told from something light
}

impl Look {
    pub fn skin(&self) -> Skin {
        Skin::of(self)
    }

    pub fn wide(&self) -> bool {
        self.at.right - self.at.left > self.at.bottom - self.at.top
    }

    /// Whether the system's own icons are to be seen. Glass covers them, a theme needs something to
    /// sit on, a mark that is not that of Windows goes with ours, pieces are lower than the marks of Windows need, and where some icons are missing
    /// ours take their place.
    pub fn bare(&self) -> bool {
        self.labels || !plan::now().parts && !self.config.depth && self.config.theme().is_none() && !self.glass && !self.holes && self.config.mark == NATIVE
    }

    /// The same place in the coordinates of the taskbar.
    pub fn local(&self, r: RECT) -> RECT {
        RECT { left: r.left - self.at.left, top: r.top - self.at.top, right: r.right - self.at.left, bottom: r.bottom - self.at.top }
    }
}

thread_local! { static QUEUE: std::cell::RefCell<Option<ManuallyDrop<DispatcherQueueController>>> = const { std::cell::RefCell::new(None) }; } // one for as long as the thread runs, and it goes with it

/// A window nothing can be clicked in, only looked at: what is below it gets the clicks.
pub struct Sheet {
    pub hwnd: HWND,
    pub cv: Canvas,
    pub root: ContainerVisual,
    _target: DesktopWindowTarget,
}

unsafe extern "system" fn plain(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(h, m, w, l) }
}

impl Sheet {
    pub fn new(class: PCWSTR, proc: WNDPROC, owner: Option<HWND>) -> Result<Self> {
        Self::make(class, proc, owner, None, false)
    }

    /// Another one that shows what was made with the same canvas.
    pub fn with(cv: Canvas, class: PCWSTR) -> Result<Self> {
        Self::make(class, Some(plain), None, Some(cv), false)
    }

    /// The same for something that rises and sinks with another window.
    pub fn beside(cv: Canvas, class: PCWSTR, owner: Option<HWND>) -> Result<Self> {
        Self::make(class, Some(plain), owner, Some(cv), false)
    }

    /// One that is there for clicks and keys.
    pub fn live(cv: Canvas, class: PCWSTR, proc: WNDPROC, owner: Option<HWND>) -> Result<Self> {
        Self::make(class, proc, owner, Some(cv), true)
    }

    fn make(class: PCWSTR, proc: WNDPROC, owner: Option<HWND>, cv: Option<Canvas>, live: bool) -> Result<Self> {
        unsafe {
            if QUEUE.with_borrow(|q| q.is_none()) {
                let queue = CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })?;
                QUEUE.set(Some(ManuallyDrop::new(queue)));
            }
            let inst = GetModuleHandleW(None)?;
            RegisterClassW(&WNDCLASSW { lpfnWndProc: proc, hInstance: inst.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() });
            let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | if live { WINDOW_EX_STYLE(0) } else { WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_LAYERED };
            let hwnd = CreateWindowExW(ex, class, w!("taskbar-lab"), WS_POPUP, 0, 0, 1, 1, owner, None, Some(inst.into()), None)?;
            let _ = SetPropW(hwnd, w!("NonRudeHWND"), Some(HANDLE(1 as _))); // it is no full-screen program, however big
            // the pointer on the preview of a window makes all others clear, but not the taskbar
            let on = BOOL::from(true);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_EXCLUDED_FROM_PEEK, &on as *const _ as _, 4);
            let cv = match cv { Some(c) => c, None => Canvas::new(Compositor::new()?)? };
            let target = cv.c.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, true)?;
            let root = cv.c.CreateContainerVisual()?;
            target.SetRoot(&root)?;
            Ok(Self { hwnd, cv, root, _target: target })
        }
    }

    /// What belongs to another window goes just above that, the rest in front of everything.
    pub fn place(&self, r: RECT) -> Result<()> {
        let (next, flags) = match unsafe { GetWindow(self.hwnd, GW_OWNER) } {
            Ok(owner) if !owner.is_invalid() => just_above(self.hwnd, owner),
            _ => (HWND_TOPMOST, below_the_frozen()),
        };
        unsafe { SetWindowPos(self.hwnd, Some(next), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW | flags) }
    }

    pub fn above(&self, below: HWND) {
        above(self.hwnd, below);
    }
}

/// While the screen is frozen for a picture nothing of ours comes in front.
pub fn below_the_frozen() -> SET_WINDOW_POS_FLAGS {
    if crate::snap::busy() { SWP_NOZORDER } else { SET_WINDOW_POS_FLAGS(0) }
}

pub fn is_above(hwnd: HWND, below: HWND) -> bool {
    let mut h = hwnd;
    for _ in 0..500 {
        match unsafe { GetWindow(h, GW_HWNDNEXT) } {
            Ok(next) if next == below => return true,
            Ok(next) => h = next,
            Err(_) => break,
        }
    }
    false
}

/// Where `hwnd` belongs among the windows when it is to lie over `below`: right above it and no higher, or where it is if that will do. In
/// front of everything it would cover the menus that are open over the taskbar, and a frozen screen too.
pub fn just_above(hwnd: HWND, below: HWND) -> (HWND, SET_WINDOW_POS_FLAGS) {
    if is_above(hwnd, below) {
        return (HWND_TOP, SWP_NOZORDER);
    }
    if lifted(below) {
        return (HWND_TOPMOST, SET_WINDOW_POS_FLAGS(0));
    }
    (unsafe { GetWindow(below, GW_HWNDPREV) }.ok().filter(|h| !h.is_invalid()).unwrap_or(HWND_TOPMOST), SET_WINDOW_POS_FLAGS(0))
}

/// For Start and the like Windows takes the taskbar, and what belongs to it, to a layer above all other windows. Nothing tells the order there:
/// asked for its neighbours a window names some of the layer below. No menu is open over the taskbar then.
fn lifted(hwnd: HWND) -> bool {
    unsafe { GetTopWindow(None) }.is_ok_and(|top| top != hwnd && !is_above(top, hwnd))
}

/// Stays above `below`. Looking is free; moving a window that belongs to Explorer's can take a second while Explorer is
/// busy, and everything would stand still.
pub fn above(hwnd: HWND, below: HWND) {
    if is_above(hwnd, below) {
        return;
    }
    let still = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOSENDCHANGING;
    // all of them together: one by one they came to lie in the wrong order, and the island went and came for as long as Start was open
    if lifted(below) {
        let _ = unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, still) };
        return;
    }
    // what stands on it goes first, the island: it would be covered until its own turn comes, and was seen to flash with Start
    for h in owned(hwnd).into_iter().chain([hwnd]) {
        let (next, flags) = just_above(h, below);
        // without the last flag the taskbar came up as well, over every menu
        let _ = unsafe { SetWindowPos(h, Some(next), 0, 0, 0, 0, still | SWP_NOOWNERZORDER | flags) };
    }
}

/// The windows of this thread that belong to `hwnd`.
fn owned(hwnd: HWND) -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, to: LPARAM) -> BOOL {
        unsafe { (*(to.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumThreadWindows(GetCurrentThreadId(), Some(each), LPARAM(&mut all as *mut _ as isize));
        all.retain(|h| GetWindow(*h, GW_OWNER).is_ok_and(|o| o == hwnd));
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Small windows of our own, far away from what is on the screen.
    fn window(owner: Option<HWND>) -> HWND {
        unsafe { CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("STATIC"), w!(""), WS_POPUP | WS_VISIBLE, -31000, -31000, 1, 1, owner, None, None, None) }.unwrap()
    }

    #[test]
    fn what_lies_over_the_taskbar_stays_below_an_open_menu() {
        let bar = window(None);
        let ours = window(Some(bar));
        let menu = window(None);
        let order = || is_above(menu, ours) && is_above(ours, bar);
        assert!(order(), "at first");
        above(ours, bar);
        assert!(order(), "nothing to be done");
        // the taskbar has climbed over ours, and the menu was opened after that
        for h in [bar, menu] {
            unsafe { SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE) }.unwrap();
        }
        unsafe { SetWindowPos(ours, Some(bar), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER) }.unwrap();
        above(ours, bar);
        assert!(order(), "back over the taskbar and no higher");
        for h in [menu, ours, bar] {
            unsafe { DestroyWindow(h) }.unwrap();
        }
    }

    #[test]
    fn the_island_is_never_below_what_it_stands_on() {
        let bar = window(None);
        let ours = window(Some(bar));
        let island = window(Some(ours));
        // Windows has lifted the taskbar above both, as it does for Start
        for (h, below) in [(island, bar), (ours, island)] {
            unsafe { SetWindowPos(h, Some(below), 0, 0, 0, 0, SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE | SWP_NOOWNERZORDER) }.unwrap();
        }
        assert!(is_above(bar, island) && is_above(island, ours), "lifted");
        above(ours, bar);
        assert!(is_above(ours, bar), "ours is back");
        assert!(is_above(island, ours), "and the island with it");
        for h in [island, ours, bar] {
            unsafe { DestroyWindow(h) }.unwrap();
        }
    }
}

impl Drop for Sheet {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

#[derive(Clone)]
pub struct Canvas {
    pub c: Compositor,
    graphics: CompositionGraphicsDevice,
    context: ID3D11DeviceContext,
}

impl Canvas {
    pub fn new(c: Compositor) -> Result<Self> {
        let (device, context) = device()?;
        let graphics = unsafe { c.cast::<ICompositorInterop>()?.CreateGraphicsDevice(&device)? };
        let _ = unsafe { device.SetExceptionMode(0) }; // an error is to be told, not to end the program
        Ok(Self { c, graphics, context })
    }

    pub fn surface(&self, w: f32, h: f32) -> Result<CompositionDrawingSurface> {
        self.graphics.CreateDrawingSurface(windows::Foundation::Size { Width: w, Height: h }, DirectXPixelFormat::B8G8R8A8UIntNormalized, DirectXAlphaMode::Premultiplied)
    }

    /// Fills a surface with pixels.
    pub fn fill(&self, s: &CompositionDrawingSurface, w: i32, h: i32, px: &[u8]) -> Result<()> {
        let si: ICompositionDrawingSurfaceInterop = s.cast()?;
        unsafe {
            let mut at = POINT::default();
            let tex: ID3D11Texture2D = si.BeginDraw(None, &mut at)?;
            let (x, y) = (at.x as u32, at.y as u32);
            let area = D3D11_BOX { left: x, top: y, front: 0, right: x + w as u32, bottom: y + h as u32, back: 1 };
            self.context.UpdateSubresource(&tex, 0, Some(&area), px.as_ptr() as _, w as u32 * 4, 0);
            si.EndDraw()?;
            // without it the driver keeps every picture that was sent until something else is drawn
            self.context.Flush();
        }
        Ok(())
    }

    pub fn upload(&self, i: &Image) -> Result<CompositionSurfaceBrush> {
        let s = self.surface(i.size as f32, i.size as f32)?;
        self.fill(&s, i.size as i32, i.size as i32, &i.px)?;
        let b = self.c.CreateSurfaceBrushWithSurface(&s)?;
        b.SetStretch(CompositionStretch::Fill)?;
        Ok(b)
    }

    /// On top of all that is in `to`.
    pub fn sprite(&self, to: &ContainerVisual, b: &CompositionBrush, w: f32, h: f32) -> Result<SpriteVisual> {
        let v = self.c.CreateSpriteVisual()?;
        v.SetSize(Vector2 { X: w, Y: h })?;
        v.SetBrush(b)?;
        to.Children()?.InsertAtTop(&v)?;
        Ok(v)
    }

    /// A square picture that was uploaded, `n` pixels wide on the screen. Small ones share one big picture on the graphics card, and what
    /// lay beside this one before is still there: drawn smaller, a bit of that came in at the edge as a thin line. So the outermost, which
    /// is clear in all of them, is cut off.
    pub fn picture(&self, to: &ContainerVisual, b: &CompositionSurfaceBrush, n: f32) -> Result<SpriteVisual> {
        let (v, by) = (self.sprite(to, &b.cast()?, n, n)?, (n * 0.05).min(0.75));
        v.SetClip(&self.c.CreateInsetClipWithInsets(by, by, by, by)?)?;
        Ok(v)
    }

    /// A group on top of all that is in `to`.
    pub fn group(&self, to: &ContainerVisual) -> Result<ContainerVisual> {
        let v = self.c.CreateContainerVisual()?;
        to.Children()?.InsertAtTop(&v)?;
        Ok(v)
    }

    /// Cuts a visual to a shape that can be changed later.
    pub fn cut(&self, v: &SpriteVisual) -> Result<CompositionRoundedRectangleGeometry> {
        let shape = self.c.CreateRoundedRectangleGeometry()?;
        v.SetClip(&self.c.CreateGeometricClipWithGeometry(&shape)?)?;
        Ok(shape)
    }
}

/// What takes our pictures over to Windows. That is all it does: they are painted before, and moved, mixed and shown by the compositor, on the
/// graphics card in any case. So it is the one that Windows brings along, without the card: the driver of that alone took more memory
/// than the whole program. The card is only for a computer on which the other one does not start.
fn device() -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    device_of(D3D_DRIVER_TYPE_WARP).or_else(|_| device_of(D3D_DRIVER_TYPE_HARDWARE))
}

/// Composition uses it on threads of its own, so it has to take care of who is next; without that a driver gets mixed up now and then and ends
/// the program.
fn device_of(kind: D3D_DRIVER_TYPE) -> Result<(ID3D11Device, ID3D11DeviceContext)> {
    let (mut device, mut context) = (None, None);
    unsafe {
        D3D11CreateDevice(None, kind, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut device), None, Some(&mut context))?;
        let (device, context) = (device.unwrap(), context.unwrap());
        let _ = context.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
        Ok((device, context))
    }
}

pub fn color(a: u8, r: u8, g: u8, b: u8) -> Color {
    Color { A: a, R: r, G: g, B: b }
}

/// One step of something that goes from 0 to 1 or back, at the same pace all the way.
pub fn step(v: f32, to: f32, by: f32) -> f32 {
    if (to - v).abs() <= by { to } else { v + by * (to - v).signum() }
}

/// How fast everything goes that does not answer to the pointer. What does goes by the pace of that, see `icons/motion`.
pub const PACE: f32 = 1.6;

/// The same with a soft start and end.
pub fn soft(v: f32) -> f32 {
    v * v * (3. - 2. * v)
}

/// What was taken off the bar, with its signs and texts dark or white.
pub fn inked(s: &Side, dark: bool) -> Vec<u8> {
    let tone = if dark { 18 } else { 255u32 };
    let mut px = s.color.clone();
    for (p, ink) in px.chunks_exact_mut(4).zip(&s.ink) {
        // what is grey on the bar would be too faint here
        let ink = (255. * (*ink as f32 / 255.).powf(0.7)) as u32;
        for (c, p) in p.iter_mut().enumerate() {
            *p = (*p as u32 * (255 - ink) / 255 + if c == 3 { ink } else { tone * ink / 255 }).min(255) as u8;
        }
    }
    px
}

/// Where something begins and ends along the bar.
pub fn ends(r: &RECT, wide: bool) -> (i32, i32) {
    if wide { (r.left, r.right) } else { (r.top, r.bottom) }
}
