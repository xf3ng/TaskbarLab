//! "taskbar-lab listen": prints what Windows tells about the taskbar and when its picture changes, to see which changes
//! come with a notification.
use crate::{frame, native};
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::System::{Com::*, SystemInformation::GetTickCount, Variant::VARIANT};
use windows::Win32::UI::{Accessibility::*, WindowsAndMessaging::*};
use windows::core::*;

static LAST: AtomicU32 = AtomicU32::new(0);
fn say(s: String) {
    use std::io::Write;
    LAST.store(unsafe { GetTickCount() }, Relaxed);
    let _ = writeln!(std::io::stdout(), "{} {s}", unsafe { GetTickCount() } % 1_000_000);
}

#[implement(IUIAutomationStructureChangedEventHandler, IUIAutomationPropertyChangedEventHandler)]
struct Ear;
fn who(e: Ref<IUIAutomationElement>) -> String {
    e.as_ref().map_or("?".into(), |e| unsafe { format!("{:.24} \"{:.30}\"", e.CurrentAutomationId().unwrap_or_default().to_string(), e.CurrentName().unwrap_or_default().to_string()) })
}
impl IUIAutomationStructureChangedEventHandler_Impl for Ear_Impl {
    fn HandleStructureChangedEvent(&self, e: Ref<IUIAutomationElement>, kind: StructureChangeType, _: *const SAFEARRAY) -> Result<()> {
        say(format!("  uia structure {} {}", kind.0, who(e)));
        Ok(())
    }
}
impl IUIAutomationPropertyChangedEventHandler_Impl for Ear_Impl {
    fn HandlePropertyChangedEvent(&self, e: Ref<IUIAutomationElement>, p: UIA_PROPERTY_ID, v: &VARIANT) -> Result<()> {
        // the caller owns it, but the library frees it once more on the way back
        unsafe { std::ptr::write((&raw const *v).cast_mut(), VARIANT::default()) };
        say(format!("  uia property {} {}", p.0, who(e)));
        Ok(())
    }
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(h, &mut class) } as usize;
    say(format!("  winevent {event:x} {} object {object} child {child}", String::from_utf16_lossy(&class[..n])));
}

pub fn run(seconds: u64) -> Result<()> {
    unsafe {
        let bar = native::hwnd().ok_or_else(|| Error::new(E_FAIL, "no taskbar"))?;
        std::thread::spawn(|| {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let go = || -> Result<()> {
                let bar = native::hwnd().unwrap();
                let uia: IUIAutomation = CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)?;
                let e = uia.ElementFromHandle(bar)?;
                let ear: IUIAutomationStructureChangedEventHandler = Ear.into();
                uia.AddStructureChangedEventHandler(&e, TreeScope_Subtree, None, &ear)?;
                let ear: IUIAutomationPropertyChangedEventHandler = Ear.into();
                uia.AddPropertyChangedEventHandlerNativeArray(&e, TreeScope_Subtree, None, &ear, &[UIA_NamePropertyId, UIA_BoundingRectanglePropertyId, UIA_ToggleToggleStatePropertyId, UIA_ItemStatusPropertyId, UIA_IsOffscreenPropertyId, UIA_SelectionItemIsSelectedPropertyId])?;
                say("uia handlers are there".into());
                loop {
                    std::thread::sleep(Duration::from_secs(60));
                }
            };
            if let Err(e) = go() {
                say(format!("uia: {e}"));
            }
        });
        let mut pid = 0;
        let tid = GetWindowThreadProcessId(bar, Some(&mut pid));
        SetWinEventHook(EVENT_MIN, EVENT_MAX, None, Some(on_event), pid, tid, WINEVENT_OUTOFCONTEXT);
        let end = native::Reader::new()?.read()?.tray.first().map_or(i32::MAX, |b| b.rect.left);
        let (began, mut seen, mut looked) = (Instant::now(), 0, Instant::now());
        while began.elapsed().as_secs() < seconds {
            let mut m = MSG::default();
            while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&m);
            }
            if looked.elapsed() > Duration::from_millis(60) {
                looked = Instant::now();
                if let Some(h) = frame::native(native::bar_rect()).map(|p| p.hash_in(&[RECT { left: 0, top: 0, right: end, bottom: 9999 }])) {
                    if h != seen {
                        let t = GetTickCount();
                        let last = LAST.load(Relaxed);
                        say(format!("PICTURE changed, {} ms after the last notification", t.wrapping_sub(last)));
                        LAST.store(last, Relaxed);
                        seen = h;
                    }
                }
            }
            std::thread::sleep(Duration::from_millis(4));
        }
    }
    Ok(())
}
