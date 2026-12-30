//! The shadow that windows throw on the desktop beside the pieces of the bar. Where a layout takes a frame away the desktop itself is shown
//! in its place, and that knows nothing of them: it would be a light box among what is dark.
use crate::{bar::here, desktop::Behind, frame, native};
use std::sync::atomic::Ordering::Relaxed;
use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::*;

/// How much darker every row is, 0..1, from the upper or left edge of the bar. Nothing in it = no shadow.
pub type Shade = Vec<f32>;
/// Beside the widgets, and beside the tray.
pub type Shades = [Shade; 2];

const WIDE: i32 = 3; // so many lines are looked at: there is no room for more between the box and what stands beside it

/// Whether the two are the same to the eye.
pub fn near(a: &Shades, b: &Shades) -> bool {
    a.iter().zip(b).all(|(a, b)| (0..a.len().max(b.len())).all(|i| (a.get(i).unwrap_or(&0.) - b.get(i).unwrap_or(&0.)).abs() < 0.012))
}

/// As it is on the screen now, beside the places in `Bar::beside`.
pub fn read(desk: &Behind) -> Shades {
    let bar = native::bar_rect();
    let (w, h) = (bar.right - bar.left, bar.bottom - bar.top);
    let near = native::edge().1;
    here().beside.each_ref().map(|at| {
        let at = at.load(Relaxed);
        if at <= 0 || at + WIDE > w.max(h) || desk.size() != (w, h) {
            return vec![];
        }
        let r = if w > h { RECT { left: at, top: 0, right: at + WIDE, bottom: h } } else { RECT { left: 0, top: at, right: w, bottom: at + WIDE } };
        let p = frame::paint(r.right - r.left, r.bottom - r.top, |dc| unsafe {
            let s = GetDC(None);
            let ok = BitBlt(dc, 0, 0, r.right - r.left, r.bottom - r.top, Some(s), bar.left + r.left, bar.top + r.top, SRCCOPY).is_ok();
            ReleaseDC(None, s);
            ok
        });
        let Some(p) = p else { return vec![] };
        let rows = (0..w.min(h)).map(|i| std::array::from_fn(|k| {
            let (x, y) = if w > h { (k as i32, i) } else { (i, k as i32) };
            (p.at(x, y), desk.pixel(r.left + x, r.top + y))
        })).collect::<Vec<_>>();
        shade(&rows, near)
    })
}

/// How much darker what is seen is than the desktop, row by row. `far`: the windows are at the last row.
fn shade(rows: &[[([u8; 3], [u8; 3]); WIDE as usize]], far: bool) -> Shade {
    let grey = |c: [u8; 3]| 0.11 * c[0] as f32 + 0.59 * c[1] as f32 + 0.3 * c[2] as f32;
    let one = |(seen, desk): ([u8; 3], [u8; 3])| -> Option<f32> {
        let k = grey(seen) / grey(desk).max(1.);
        // a shadow leaves the colour what it is. Anything else is a thing that lies there
        (grey(desk) >= 24. && (0..3).all(|c| (seen[c] as f32 - desk[c] as f32 * k).abs() < 16.)).then_some(1. - k)
    };
    let found: Vec<Option<f32>> = rows.iter().map(|r| {
        let mut all: Vec<f32> = r.iter().filter_map(|p| one(*p)).collect();
        all.sort_by(f32::total_cmp);
        all.get(all.len() / 2).copied()
    }).collect();
    if found.iter().flatten().count() * 3 < rows.len() * 2 {
        return vec![];
    }
    // it only gets weaker away from the windows: so a snowflake that falls by leaves no trace
    let n = rows.len();
    let place = |i: usize| if far { i } else { n - 1 - i };
    let mut out = vec![0f32; n];
    let mut most = 0f32;
    for i in 0..n {
        let mut around: Vec<f32> = (i.saturating_sub(2)..(i + 3).min(n)).filter_map(|j| found[place(j)]).collect();
        around.sort_by(f32::total_cmp);
        most = most.max(around.get(around.len() / 2).copied().unwrap_or(0.).clamp(0., 0.6));
        out[place(i)] = most;
    }
    // that much is only the trembling of the colours
    if most < 0.02 { vec![] } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DESK: [u8; 3] = [224, 203, 181];
    fn seen(dark: impl Fn(usize) -> f32) -> Vec<[([u8; 3], [u8; 3]); 3]> {
        (0..72).map(|i| [(DESK.map(|v| (v as f32 * (1. - dark(i))) as u8), DESK); 3]).collect()
    }

    #[test]
    fn a_shadow_is_found_at_either_edge_and_nothing_else_is_taken_for_one() {
        let dark = |i: usize| 0.25 * (1. - i as f32 / 72.);
        let mut rows = seen(dark);
        rows[40] = [([255; 3], DESK); 3]; // a snowflake
        let s = shade(&rows, false);
        assert!(s.iter().enumerate().all(|(i, v)| (v - dark(i)).abs() < 0.02), "{s:?}");
        rows.reverse();
        assert!(shade(&rows, true).iter().rev().zip(&s).all(|(a, b)| (a - b).abs() < 1e-6));
        assert!(shade(&seen(|_| 0.), false).is_empty(), "no window");
        assert!(shade(&(0..72).map(|_| [([30, 40, 200], DESK); 3]).collect::<Vec<_>>(), false).is_empty(), "a red window behind the bar");
        assert!(shade(&(0..72).map(|_| [([4; 3], [5; 3]); 3]).collect::<Vec<_>>(), false).is_empty(), "nothing can be told on black");
    }

    #[test]
    fn a_trembling_is_no_other_shadow() {
        assert!(near(&[vec![], vec![0.1, 0.1]], &[vec![0.005; 4], vec![0.105, 0.1]]) && !near(&[vec![], vec![]], &[vec![0.2], vec![]]));
    }
}
