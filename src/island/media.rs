//! What is being played, asked of Windows on a thread of its own: a program that does not answer must not hold up the bar. Windows tells when
//! something changes, so nothing is looked up in between. Nothing of it is written down or sent anywhere.
use super::life::Track;
use crate::{bar::here, image::Image, sense};
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager, GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::{Com::*, SystemInformation::GetSystemTimeAsFileTime, WinRT::CreateStreamOverRandomAccessStream};
use windows::core::*;

const ART: u32 = 144; // pixels: enough for the card at the usual scalings

#[derive(Clone, Copy, PartialEq)]
pub enum Ask {
    Session, // another program plays
    Track,
    State, // it was held, or goes on, or stands somewhere else
    Back,
    Toggle,
    Next,
    End,
}

pub struct Media {
    ask: Sender<Ask>,
    pub news: Receiver<Option<Track>>,
}

impl Media {
    pub fn new() -> Self {
        let ((ask, asked), (tell, news)) = (channel(), channel());
        let (own, thread) = (ask.clone(), here().thread.load(Relaxed));
        std::thread::spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            if let Err(e) = watch(asked, own, |t| tell.send(t).map(|_| sense::wake_up(thread)).is_ok()) {
                log!("ERROR nothing is known of what is played: {e}");
            }
        });
        Self { ask, news }
    }

    pub fn ask(&self, a: Ask) {
        let _ = self.ask.send(a);
    }
}

impl Drop for Media {
    fn drop(&mut self) {
        self.ask(Ask::End);
    }
}

/// One that is listened to. The handlers go with it: some programs keep a session for days.
struct Heard {
    s: Session,
    tokens: [i64; 3],
}

impl Heard {
    fn new(s: Session, to: &Sender<Ask>) -> Result<Self> {
        let say = |a: Ask| { let to = to.clone(); move || { let _ = to.send(a); Ok(()) } };
        let (track, state, place) = (say(Ask::Track), say(Ask::State), say(Ask::State));
        let tokens = [
            s.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| track()))?,
            s.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| state()))?,
            s.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| place()))?,
        ];
        Ok(Self { s, tokens })
    }
}

impl Drop for Heard {
    fn drop(&mut self) {
        let [a, b, c] = self.tokens;
        let _ = self.s.RemoveMediaPropertiesChanged(a);
        let _ = self.s.RemovePlaybackInfoChanged(b);
        let _ = self.s.RemoveTimelinePropertiesChanged(c);
    }
}

fn watch(asked: Receiver<Ask>, own: Sender<Ask>, tell: impl Fn(Option<Track>) -> bool) -> Result<()> {
    let all = Manager::RequestAsync()?.join()?;
    let to = own.clone();
    let token = all.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| { let _ = to.send(Ask::Session); Ok(()) }))?;
    let (mut heard, mut last): (Option<Heard>, Option<Track>) = (None, None);
    let _ = own.send(Ask::Session);
    while let Ok(first) = asked.recv() {
        // several come at once with every new track
        let asks: Vec<Ask> = std::iter::once(first).chain(asked.try_iter()).collect();
        if asks.contains(&Ask::End) {
            break;
        }
        if asks.contains(&Ask::Session) {
            heard = all.GetCurrentSession().ok().and_then(|s| Heard::new(s, &own).ok());
        }
        if let Some(Heard { s, .. }) = &heard {
            for a in &asks {
                // what comes of it is told by the program itself
                let _ = match a {
                    Ask::Back => s.TrySkipPreviousAsync(),
                    Ask::Toggle => s.TryTogglePlayPauseAsync(),
                    Ask::Next => s.TrySkipNextAsync(),
                    _ => continue,
                };
            }
        }
        let known = last.take().filter(|_| asks.iter().all(|a| !matches!(a, Ask::Session | Ask::Track)));
        let now = heard.as_ref().and_then(|h| read(&h.s, known).ok()).filter(|t| !t.title.is_empty());
        last = now.clone();
        if !tell(now) {
            break;
        }
    }
    drop(heard);
    all.RemoveCurrentSessionChanged(token)
}

/// `known`: its name and picture, when only the rest can have changed.
fn read(s: &Session, known: Option<Track>) -> Result<Track> {
    let mut t = match known {
        Some(t) => t,
        None => {
            let p = s.TryGetMediaPropertiesAsync()?.join()?;
            let art = p.Thumbnail().and_then(|r| r.OpenReadAsync()?.join()).and_then(|r| picture(&unsafe { CreateStreamOverRandomAccessStream::<_, IStream>(&r) }?));
            Track { title: p.Title()?.to_string(), artist: p.Artist()?.to_string(), art: art.ok(), ..Default::default() }
        }
    };
    let info = s.GetPlaybackInfo()?;
    let status = info.PlaybackStatus()?;
    if matches!(status, Status::Closed | Status::Stopped) {
        return Ok(Track::default());
    }
    t.playing = status == Status::Playing;
    let c = info.Controls()?;
    let on = |r: Result<bool>| r.unwrap_or(false);
    t.can = [on(c.IsPreviousEnabled()), on(c.IsPlayPauseToggleEnabled()) || on(c.IsPauseEnabled()) || on(c.IsPlayEnabled()), on(c.IsNextEnabled())];
    t.time = place(s, t.playing).ok();
    Ok(t)
}

/// Where it is now: programs tell that only now and then, and when it was.
fn place(s: &Session, playing: bool) -> Result<(f32, f32, Instant)> {
    let t = s.GetTimelineProperties()?;
    let seconds = |v: i64| v as f32 / 1e7;
    let start = t.StartTime()?.Duration;
    let f = unsafe { GetSystemTimeAsFileTime() };
    let since = ((f.dwHighDateTime as i64) << 32 | f.dwLowDateTime as i64) - t.LastUpdatedTime()?.UniversalTime;
    // some never say when: that would be centuries ago
    let since = if playing && (0..864_000_000_000).contains(&since) { since } else { 0 };
    Ok((seconds(t.Position()?.Duration - start + since), seconds(t.EndTime()?.Duration - start), Instant::now()))
}

/// The middle of a picture as a square.
fn picture(from: &IStream) -> Result<Image> {
    unsafe {
        let w: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let frame = w.CreateDecoderFromStream(from, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut x, mut y) = (0, 0);
        frame.GetSize(&mut x, &mut y)?;
        let n = x.min(y).max(1);
        let cut = w.CreateBitmapClipper()?;
        cut.Initialize(&frame, &WICRect { X: ((x - n.min(x)) / 2) as i32, Y: ((y - n.min(y)) / 2) as i32, Width: n as i32, Height: n as i32 })?;
        let small = w.CreateBitmapScaler()?;
        small.Initialize(&cut, ART, ART, WICBitmapInterpolationModeFant)?;
        let out = w.CreateFormatConverter()?;
        out.Initialize(&small, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0., WICBitmapPaletteTypeCustom)?;
        let mut px = vec![0u8; (ART * ART * 4) as usize];
        out.CopyPixels(std::ptr::null(), ART * 4, &mut px)?;
        Ok(Image { size: ART as usize, px })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Shell::SHCreateMemStream;

    #[test]
    fn a_wide_picture_becomes_a_square_of_its_middle() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // a bitmap of 4 by 2: red at both ends, blue in the middle
        let mut b = vec![b'B', b'M', 78, 0, 0, 0, 0, 0, 0, 0, 54, 0, 0, 0, 40, 0, 0, 0, 4, 0, 0, 0, 2, 0, 0, 0, 1, 0, 24, 0];
        b.resize(54, 0);
        (0..2).for_each(|_| b.extend([0, 0, 255, 255, 0, 0, 255, 0, 0, 0, 0, 255]));
        let i = picture(&unsafe { SHCreateMemStream(Some(&b)) }.unwrap()).unwrap();
        assert!(i.size == ART as usize && i.px.chunks_exact(4).all(|p| p == [255, 0, 0, 255]));
        assert!(picture(&unsafe { SHCreateMemStream(Some(b"no picture")) }.unwrap()).is_err());
    }
}
