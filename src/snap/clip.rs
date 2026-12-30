//! Pictures to and from the clipboard, and into a file.
use super::parts::Shot;
use crate::settings::words::T;
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::{Gdi::*, Imaging::*};
use windows::Win32::System::{Com::*, DataExchange::*, Memory::*, Ole::*, SystemInformation::GetLocalTime};
use windows::Win32::UI::Shell::{Common::COMDLG_FILTERSPEC, *};
use windows::core::*;

/// More than any screen has: whatever claims to be larger is not even tried.
const MOST: u64 = 120_000_000;

fn png_format() -> u32 {
    unsafe { RegisterClipboardFormatW(w!("PNG")) }
}

pub fn has() -> bool {
    [png_format(), CF_BITMAP.0 as u32].into_iter().any(|f| unsafe { IsClipboardFormatAvailable(f) }.is_ok())
}

fn wic() -> Result<IWICImagingFactory> {
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

pub fn png(s: &Shot) -> Result<Vec<u8>> {
    let px: Vec<u8> = s.px.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect();
    unsafe {
        let (w, to) = (wic()?, SHCreateMemStream(None).ok_or_else(Error::from_thread)?);
        let e = w.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
        e.Initialize(&to, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        e.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(Error::from_thread)?;
        frame.Initialize(None)?;
        frame.SetSize(s.w as u32, s.h as u32)?;
        let mut kind = GUID_WICPixelFormat24bppBGR;
        frame.SetPixelFormat(&mut kind)?;
        frame.WritePixels(s.h as u32, s.w as u32 * 3, &px)?;
        frame.Commit()?;
        e.Commit()?;
        let mut n = 0;
        to.Seek(0, STREAM_SEEK_END, Some(&mut n))?;
        to.Seek(0, STREAM_SEEK_SET, None)?;
        let mut out = vec![0u8; n as usize];
        to.Read(out.as_mut_ptr() as _, n as u32, None).ok()?;
        Ok(out)
    }
}

/// What can be seen through becomes white.
pub fn unpng(data: &[u8]) -> Result<Shot> {
    unsafe {
        let from = SHCreateMemStream(Some(data)).ok_or_else(Error::from_thread)?;
        let w = wic()?;
        let frame = w.CreateDecoderFromStream(&from, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut x, mut y) = (0, 0);
        frame.GetSize(&mut x, &mut y)?;
        if x == 0 || y == 0 || x as u64 * y as u64 > MOST {
            return Err(E_INVALIDARG.into());
        }
        let out = w.CreateFormatConverter()?;
        out.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        let mut px = vec![0u8; x as usize * y as usize * 4];
        out.CopyPixels(std::ptr::null(), x * 4, &mut px)?;
        px.chunks_exact_mut(4).for_each(|p| { let rest = 255 - p[3]; (0..3).for_each(|c| p[c] = p[c].saturating_add(rest)); p[3] = 255 });
        Ok(Shot { w: x as i32, h: y as i32, px })
    }
}

/// As every program knows it: without anything that can be seen through, the last row first.
fn dib(s: &Shot) -> Vec<u8> {
    let row = (s.w as usize * 3).next_multiple_of(4);
    let h = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: s.w, biHeight: s.h, biPlanes: 1, biBitCount: 24, biSizeImage: (row * s.h as usize) as u32, ..Default::default() };
    let mut out = unsafe { std::slice::from_raw_parts(&h as *const _ as *const u8, size_of_val(&h)) }.to_vec();
    out.reserve(row * s.h as usize);
    for line in s.px.chunks_exact(s.w as usize * 4).rev() {
        let end = out.len() + row;
        out.extend(line.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]));
        out.resize(end, 0);
    }
    out
}

/// The clipboard while it is ours. Another program may have it for a moment.
struct Open;
impl Open {
    fn new(owner: HWND) -> Result<Self> {
        let mut last = Ok(());
        for _ in 0..12 {
            last = unsafe { OpenClipboard(Some(owner)) };
            if last.is_ok() {
                return Ok(Self);
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        last.map(|_| Self)
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn put(format: u32, data: &[u8]) -> Result<()> {
    unsafe {
        let m = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
        let p = GlobalLock(m) as *mut u8;
        if p.is_null() {
            return Err(Error::from_thread());
        }
        std::ptr::copy_nonoverlapping(data.as_ptr(), p, data.len());
        let _ = GlobalUnlock(m);
        SetClipboardData(format, Some(HANDLE(m.0)))?; // from now on it belongs to Windows
        Ok(())
    }
}

/// `owner`: a window that stays.
pub fn copy(s: &Shot, owner: HWND) -> Result<()> {
    let (png, dib) = (png(s)?, dib(s)); // before the clipboard is held
    let _open = Open::new(owner)?;
    unsafe { EmptyClipboard()? };
    put(CF_DIB.0 as u32, &dib)?;
    put(png_format(), &png)
}

/// Words, for whoever has some. `owner`: a window of this thread.
pub fn text(s: &str, owner: HWND) -> Result<()> {
    let all: Vec<u8> = s.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
    let _open = Open::new(owner)?;
    unsafe { EmptyClipboard()? };
    put(CF_UNICODETEXT.0 as u32, &all)
}

/// The words on the clipboard.
pub fn words() -> Option<String> {
    let _open = Open::new(HWND::default()).ok()?;
    unsafe {
        let m = HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).ok()?.0);
        let p = GlobalLock(m) as *const u16;
        if p.is_null() {
            return None;
        }
        let all = std::slice::from_raw_parts(p, GlobalSize(m) / 2);
        let s = String::from_utf16_lossy(all.split(|c| *c == 0).next().unwrap_or_default());
        let _ = GlobalUnlock(m);
        Some(s)
    }
}

/// The picture on the clipboard.
pub fn paste() -> Option<Shot> {
    let _open = Open::new(HWND::default()).ok()?;
    unsafe {
        if let Ok(h) = GetClipboardData(png_format()) {
            let m = HGLOBAL(h.0);
            let p = GlobalLock(m) as *const u8;
            if !p.is_null() {
                let s = unpng(std::slice::from_raw_parts(p, GlobalSize(m)));
                let _ = GlobalUnlock(m);
                if s.is_ok() {
                    return s.ok();
                }
            }
        }
        let bmp = HBITMAP(GetClipboardData(CF_BITMAP.0 as u32).ok()?.0);
        let mut b = BITMAP::default();
        GetObjectW(bmp.into(), size_of::<BITMAP>() as i32, Some(&mut b as *mut _ as _));
        if b.bmWidth <= 0 || b.bmHeight <= 0 || b.bmWidth as u64 * b.bmHeight as u64 > MOST {
            return None;
        }
        let mut px = vec![0u8; b.bmWidth as usize * b.bmHeight as usize * 4];
        let mut i = BITMAPINFO::default();
        i.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: b.bmWidth, biHeight: -b.bmHeight, biPlanes: 1, biBitCount: 32, ..Default::default() };
        let dc = GetDC(None);
        let n = GetDIBits(dc, bmp, 0, b.bmHeight as u32, Some(px.as_mut_ptr() as _), &mut i, DIB_RGB_COLORS);
        ReleaseDC(None, dc);
        px.chunks_exact_mut(4).for_each(|p| p[3] = 255);
        (n == b.bmHeight).then_some(Shot { w: b.bmWidth, h: b.bmHeight, px })
    }
}

/// Asks for a name. False = the user has thought better of it. No borrow of anything may be held: windows go on meanwhile.
pub fn save(s: &Shot, over: HWND) -> Result<bool> {
    unsafe {
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?;
        let t = GetLocalTime();
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("PNG"), pszSpec: w!("*.png") }])?;
        d.SetDefaultExtension(w!("png"))?;
        d.SetFileName(&HSTRING::from(format!("{} {}-{:02}-{:02} {:02}{:02}{:02}", T("截图", "截圖", "Screenshot").say(), t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)))?;
        if let Ok(f) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None) {
            let _ = d.SetDefaultFolder(&f); // only until the user has chosen another one
        }
        if let Err(e) = d.Show(Some(over)) {
            return if e.code() == HRESULT::from_win32(ERROR_CANCELLED.0) { Ok(false) } else { Err(e) };
        }
        let name = d.GetResult()?.GetDisplayName(SIGDN_FILESYSPATH)?;
        let path = name.to_hstring();
        CoTaskMemFree(Some(name.0 as _));
        std::fs::write(std::path::PathBuf::from(path.to_os_string()), png(s)?).map_err(|e| Error::new(E_FAIL, e.to_string()))?;
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shot() -> Shot {
        Shot { w: 5, h: 3, px: (0..15).flat_map(|i| [i * 16, 255 - i * 9, i, 255]).collect() }
    }

    #[test]
    fn a_picture_comes_back_from_a_file_as_it_was() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let (s, back) = (shot(), unpng(&png(&shot()).unwrap()).unwrap());
        assert!((back.w, back.h) == (s.w, s.h) && back.px == s.px);
        assert!(unpng(b"no picture").is_err());
    }

    #[test]
    fn the_rows_for_the_clipboard_are_padded_and_upside_down() {
        let (s, d) = (shot(), dib(&shot()));
        assert_eq!(d.len(), 40 + 16 * 3);
        assert_eq!((&d[40..43], &d[72..75], d[55]), (&s.px[40..43], &s.px[..3], 0));
    }

    /// It has a clipboard of its own, so that of the user is left alone. The whole process moves there: to be run by itself.
    #[test]
    #[ignore]
    fn it_goes_over_the_clipboard_and_comes_back() {
        use windows::Win32::System::StationsAndDesktops::*;
        #[link(name = "user32")]
        unsafe extern "system" {
            fn CreateWindowStationW(name: PCWSTR, flags: u32, access: u32, security: *const u8) -> HWINSTA;
            fn CreateDesktopW(name: PCWSTR, device: *const u8, mode: *const u8, flags: u32, access: u32, security: *const u8) -> HDESK;
        }
        use windows::Win32::UI::WindowsAndMessaging::*;
        unsafe {
            let station = CreateWindowStationW(PCWSTR::null(), 0, 0x37F, std::ptr::null());
            SetProcessWindowStation(station).unwrap();
            let desk = CreateDesktopW(w!("own"), std::ptr::null(), std::ptr::null(), 0, 0x1FF, std::ptr::null());
            SetThreadDesktop(desk).unwrap();
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); // only now: it makes a window, and that would hold the old one
            let h = CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), None, WINDOW_STYLE(0), 0, 0, 0, 0, None, None, None, None).unwrap();
            // the user's own is that of WinSta0. This one may be shared with another program that has no name for its own, and not be empty
            let mut name = [0u16; 64];
            GetUserObjectInformationW(HANDLE(GetProcessWindowStation().unwrap().0), UOI_NAME, Some(name.as_mut_ptr() as _), 128, None).unwrap();
            let name = String::from_utf16_lossy(&name);
            assert!(name.starts_with("Service-") && !name.contains("WinSta0"), "it is not the clipboard of the user: {name}");
            let open = Open::new(h).unwrap();
            EmptyClipboard().unwrap();
            drop(open);
            assert!(!has() && paste().is_none());
            copy(&shot(), h).unwrap();
            assert!(has() && paste().unwrap().px == shot().px);
            // from a program that only knows bitmaps
            let open = Open::new(h).unwrap();
            EmptyClipboard().unwrap();
            put(CF_DIB.0 as u32, &dib(&shot())).unwrap();
            drop(open);
            assert!(paste().unwrap().px == shot().px);
            text("10.0.0.7", h).unwrap();
            assert!(!has() && paste().is_none(), "the picture is gone");
            let _open = Open::new(h).unwrap();
            let m = HGLOBAL(GetClipboardData(CF_UNICODETEXT.0 as u32).unwrap().0);
            assert_eq!(PCWSTR(GlobalLock(m) as _).to_string().unwrap(), "10.0.0.7");
            let _ = GlobalUnlock(m);
        }
    }
}
