//! The last pictures that were taken, for the card of the island. They are only here, in memory, packed as in a file, and gone with the
//! program. Without an island nobody could see them, so then none is kept.
use super::{ISLAND, clip, parts::Shot, select::screens};
use crate::sense;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use windows::Win32::System::{Com::*, SystemInformation::GetLocalTime};

const MOST: usize = 6;
/// How large it is shown at most when the pointer is on it, and how large always, logical pixels.
pub const VIEW: (f32, f32) = (342., 220.);
pub const CELL: (f32, f32) = (45., 36.);

pub struct Kept {
    pub id: u64,
    pub when: (u16, u16), // hour and minute
    pub size: (i32, i32),
    pub view: Shot, // all of it
    pub cell: Shot, // its middle
    png: Vec<u8>,
}

static ALL: Mutex<Vec<Arc<Kept>>> = Mutex::new(vec![]); // the newest first
static NEXT: AtomicU64 = AtomicU64::new(1);
static FROM: AtomicU64 = AtomicU64::new(0); // what is older was thrown away, even if it is still being packed
static NEWS: AtomicU64 = AtomicU64::new(0); // counts the changes

pub fn news() -> u64 {
    NEWS.load(Relaxed)
}

pub fn all() -> Vec<Arc<Kept>> {
    ALL.lock().unwrap().clone()
}

pub fn wipe() {
    let mut all = ALL.lock().unwrap();
    FROM.store(NEXT.load(Relaxed), Relaxed);
    all.clear();
    NEWS.fetch_add(1, Relaxed);
}

/// As it was taken.
pub fn open(id: u64) -> Option<Shot> {
    let k = all().into_iter().find(|k| k.id == id)?;
    clip::unpng(&k.png).map_err(|e| log!("ERROR a kept picture is lost: {e}")).ok()
}

/// Packing takes a moment, so it is done on another thread.
pub fn keep(shot: Shot) {
    if !ISLAND.load(Relaxed) {
        return;
    }
    let (id, t) = (NEXT.fetch_add(1, Relaxed), unsafe { GetLocalTime() });
    let all = screens();
    // the island is on the main screen, which begins at 0, 0
    let scale = all.iter().find(|s| (s.0.left, s.0.top) == (0, 0)).or(all.first()).map_or(1., |s| s.1);
    let thread = crate::bar::here().thread.load(Relaxed);
    std::thread::spawn(move || {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        match pack(id, (t.wHour, t.wMinute), &shot, scale) {
            Ok(k) => add(k),
            Err(e) => log!("ERROR a picture is not kept: {e}"),
        }
        unsafe { CoUninitialize() };
        sense::wake_up(thread);
    });
}

fn pack(id: u64, when: (u16, u16), s: &Shot, scale: f32) -> windows::core::Result<Kept> {
    let all = [0, 0, s.w, s.h];
    let (w, h) = fit(s.w, s.h, (VIEW.0 * scale, VIEW.1 * scale));
    let cell = ((CELL.0 * scale).round() as i32, (CELL.1 * scale).round() as i32);
    Ok(Kept { id, when, size: (s.w, s.h), view: shrink(s, all, (w, h)), cell: shrink(s, middle(s.w, s.h, cell), cell), png: clip::png(s)? })
}

fn add(k: Kept) {
    let mut all = ALL.lock().unwrap();
    if k.id < FROM.load(Relaxed) {
        return;
    }
    // a small one can be ready before a large one that was taken earlier
    let at = all.partition_point(|a| a.id > k.id);
    all.insert(at, Arc::new(k));
    all.truncate(MOST);
    NEWS.fetch_add(1, Relaxed);
}

/// As large as there is room, but never larger than it is.
fn fit(w: i32, h: i32, room: (f32, f32)) -> (i32, i32) {
    let k = (room.0 / w as f32).min(room.1 / h as f32).min(1.);
    (((w as f32 * k).round() as i32).max(1), ((h as f32 * k).round() as i32).max(1))
}

/// The largest part around the middle with the shape of `to`: left, top, wide, high.
fn middle(w: i32, h: i32, to: (i32, i32)) -> [i32; 4] {
    let k = (w as f32 / to.0 as f32).min(h as f32 / to.1 as f32);
    let (a, b) = (((to.0 as f32 * k).round() as i32).clamp(1, w), ((to.1 as f32 * k).round() as i32).clamp(1, h));
    [(w - a) / 2, (h - b) / 2, a, b]
}

/// For each of `to` pixels the first of `from` it covers, and how much of that and the following ones. All of them together are 1.
fn shares(from: i32, to: i32) -> Vec<(usize, Vec<f32>)> {
    let k = from as f32 / to as f32;
    (0..to).map(|i| {
        let (a, b) = (i as f32 * k, ((i + 1) as f32 * k).min(from as f32));
        let first = (a as usize).min(from as usize - 1);
        let last = (b.ceil() as usize).clamp(first + 1, from as usize);
        let all: Vec<f32> = (first..last).map(|p| (b.min((p + 1) as f32) - a.max(p as f32)).max(1e-4)).collect();
        let sum: f32 = all.iter().sum();
        (first, all.into_iter().map(|v| v / sum).collect())
    }).collect()
}

/// A part of it with another size, each pixel the mean of all it covers: with fewer of them thin letters would be broken.
fn shrink(s: &Shot, [x, y, w, h]: [i32; 4], to: (i32, i32)) -> Shot {
    let (across, down) = (shares(w, to.0), shares(h, to.1));
    let n = to.0 as usize * 3;
    let row = |at: usize| -> Vec<f32> {
        let line = &s.px[((y as usize + at) * s.w as usize + x as usize) * 4..][..w as usize * 4];
        across.iter().flat_map(|(first, all)| {
            let mut sum = [0f32; 3];
            all.iter().zip(line[first * 4..].chunks_exact(4)).for_each(|(k, p)| (0..3).for_each(|c| sum[c] += p[c] as f32 * k));
            sum
        }).collect()
    };
    let mut px = Vec::with_capacity(to.0 as usize * to.1 as usize * 4);
    for (first, all) in &down {
        let mut sum = vec![0f32; n];
        for (i, k) in all.iter().enumerate() {
            sum.iter_mut().zip(row(first + i)).for_each(|(a, b)| *a += b * k);
        }
        px.extend(sum.chunks_exact(3).flat_map(|p| [p[0].round() as u8, p[1].round() as u8, p[2].round() as u8, 255]));
    }
    Shot { w: to.0, h: to.1, px }
}

#[cfg(test)]
pub fn sample(id: u64, w: i32, h: i32, scale: f32) -> Arc<Kept> {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    let hue = [[224, 143, 63], [77, 77, 239], [106, 234, 140], [90, 160, 60], [70, 115, 33], [105, 236, 149]][id as usize % 6];
    let px = (0..w * h).flat_map(|i| { let (x, y) = (i % w, i / w); let c: [u8; 3] = if (y / 14) % 2 == 1 && x > 20 && x < w * (3 + (y / 14 * 7) % 6) / 9 { [70; 3] } else if y < h / 5 { hue } else { [250; 3] }; [c[0], c[1], c[2], 255] }).collect();
    Arc::new(pack(id, (14, 32), &Shot { w, h, px }, scale).unwrap())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_smaller_one_has_the_colours_of_the_whole() {
        let px = (0..100 * 60).flat_map(|i| if i % 2 == 0 { [0, 0, 200, 255] } else { [0, 100, 0, 255] }).collect();
        let s = Shot { w: 100, h: 60, px };
        for to in [(50, 30), (33, 20), (7, 5), (1, 1), (100, 60), (130, 70)] {
            let p = shrink(&s, [0, 0, 100, 60], to);
            assert_eq!(p.px.len(), (to.0 * to.1 * 4) as usize);
            let mean = |c: usize| p.px.chunks_exact(4).map(|q| q[c] as f32).sum::<f32>() / (to.0 * to.1) as f32;
            assert!((mean(2) - 100.).abs() < 3. && (mean(1) - 50.).abs() < 3. && mean(0) == 0., "{to:?} {} {}", mean(1), mean(2));
        }
        assert!(shrink(&s, [0, 0, 100, 60], (100, 60)).px == s.px, "as it was");
    }

    #[test]
    fn nothing_is_cut_off_or_made_larger() {
        assert_eq!(fit(860, 420, VIEW), (342, 167));
        assert_eq!(fit(600, 880, VIEW), (150, 220));
        assert_eq!(fit(80, 30, VIEW), (80, 30));
        assert_eq!(fit(9000, 8, VIEW), (342, 1));
        for (w, h) in [(860, 420), (600, 880), (3, 900), (900, 3), (1, 1)] {
            let [x, y, a, b] = middle(w, h, (45, 36));
            assert!(x >= 0 && y >= 0 && a > 0 && b > 0 && x + a <= w && y + b <= h, "{w} {h}");
            shrink(&Shot { w, h, px: vec![9; (w * h * 4) as usize] }, [x, y, a, b], (45, 36));
        }
    }

    #[test]
    fn the_last_six_stay_in_their_order_until_they_are_thrown_away() {
        let one = |id| Arc::into_inner(sample(id, 40, 30, 1.)).unwrap();
        NEXT.store(20, Relaxed);
        [1, 2, 4, 3, 5, 6, 8, 7].into_iter().for_each(|i| add(one(i)));
        let ids = || all().iter().map(|k| k.id).collect::<Vec<_>>();
        assert_eq!(ids(), [8, 7, 6, 5, 4, 3]);
        let back = open(5).unwrap();
        assert!((back.w, back.h) == (40, 30) && open(1).is_none());
        let n = news();
        wipe();
        add(one(9)); // it was still being packed
        assert!(ids().is_empty() && news() > n);
        add(one(20));
        assert_eq!(ids(), [20]);
        wipe();
    }
}
