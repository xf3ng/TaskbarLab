//! The row of buttons: in which order they stand, and where they end up when some come or go.
//!
//! While Windows slides them, what is read is on its way: they overtake each other, and what comes in is only there in part. Then nothing
//! but which buttons there are can be trusted. Their order, places and sizes are worked out here from what was known before, and what is read
//! counts again when they stand side by side.
use crate::native::{Button, Layout, union};
use crate::search;
use windows::Win32::Foundation::RECT;

pub fn ids(l: &Layout) -> Vec<&str> {
    l.apps.iter().map(|b| b.id.as_str()).collect()
}

/// Whether both have the same buttons, in whatever order.
pub fn alike(a: &Layout, b: &Layout) -> bool {
    let sorted = |l| { let mut i = ids(l); i.sort(); i };
    sorted(a) == sorted(b)
}

/// Whether they stand at the same places, but for what rounding does.
pub fn near(a: &Layout, b: &Layout) -> bool {
    let near = |a: &RECT, b: &RECT| [a.left - b.left, a.top - b.top, a.right - b.right, a.bottom - b.bottom].iter().all(|d| d.abs() <= 3);
    a.apps.iter().zip(&b.apps).all(|(a, b)| near(&a.rect, &b.rect))
}

/// Whether the widgets and the tray are where they were.
pub fn sides(a: &Layout, b: &Layout) -> bool {
    let near = |a: &[Button], b: &[Button]| a.len() == b.len() && a.iter().zip(b).all(|(a, b)| (a.rect.left - b.rect.left).abs().max((a.rect.right - b.rect.right).abs()) <= 3);
    near(&a.widgets, &b.widgets) && near(&a.tray, &b.tray)
}

/// How wide the app buttons are compared with the usual 44, never more than 1: buttons with labels are longer.
pub fn narrow(l: &Layout, unit: f32) -> f32 {
    let wide = l.bar.right - l.bar.left > l.bar.bottom - l.bar.top;
    let mut w: Vec<i32> = l.apps.iter().filter(|b| b.id.starts_with("Appid: ")).map(|b| if wide { b.rect.right - b.rect.left } else { b.rect.bottom - b.rect.top }).collect();
    w.sort();
    w.get(w.len() / 2).map_or(1., |w| (*w as f32 / (44. * unit)).clamp(0.5, 1.))
}

/// The buttons stand side by side. While they slide, some are reported at their old place and some at the new one.
pub fn in_line(b: &[Button]) -> bool {
    b.windows(2).all(|w| (w[1].rect.left - w[0].rect.right).abs().min((w[1].rect.top - w[0].rect.bottom).abs()) <= 3)
}

/// How far the last button stays away from the tray on a full bar.
const ROOM: f32 = 58.;

fn ends(r: &RECT, wide: bool) -> (i32, i32) {
    if wide { (r.left, r.right) } else { (r.top, r.bottom) }
}

fn lies(l: &Layout) -> bool {
    l.bar.right - l.bar.left >= l.bar.bottom - l.bar.top
}

/// How much of the row a button takes, and how much of that is free on both sides of it.
fn room(b: &Button, wide: bool, unit: f32) -> (i32, i32) {
    let ((a, z), free) = (ends(&b.rect, wide), if wide { search::beside(b, unit) } else { 0 });
    (z - a + 2 * free, free)
}

/// Where the row of `l` begins, that was `old` before: at the same place, or around the middle of the bar as long as that leaves some room to
/// the tray. When it does not, Windows pushes the whole row back from there.
fn start(l: &Layout, old: &Layout, unit: f32) -> Option<i32> {
    let wide = lies(l);
    let ((a, b), (from, to)) = (ends(&union(&old.apps)?, wide), ends(&l.bar, wide));
    let total: i32 = l.apps.iter().map(|b| room(b, wide, unit).0).sum();
    let limit = |l: &Layout| union(&l.tray).map_or(to, |t| ends(&t, wide).0 - (ROOM * unit) as i32);
    let middle = |total: i32| (from + to - total) / 2;
    let centered = ((a + b) - (from + to)).abs() <= 8;
    let pushed = a < middle(b - a) && (b - limit(old)).abs() as f32 <= 5. * unit;
    Some(if centered || pushed { middle(total).min(limit(l) - total) } else { a })
}

/// The final places of a row that has just gained or lost buttons, worked out ahead of the system's own animation. `old`: as it was before.
/// `unit`: pixels to a logical one.
pub fn arranged(mut l: Layout, old: &Layout, unit: f32) -> Layout {
    let (wide, Some(start)) = (lies(&l), start(&l, old, unit)) else { return l };
    if in_line(&l.apps) {
        return placed(l, old, unit); // nothing is on its way: this is their order
    }
    // on their way they overtake each other: those that were there keep their order, and a new one is at its final place from the first
    let place = |id: &str| old.apps.iter().position(|o| o.id == id);
    let (mut row, new): (Vec<_>, Vec<_>) = std::mem::take(&mut l.apps).into_iter().partition(|b| place(&b.id).is_some());
    row.sort_by_key(|b| place(&b.id));
    for b in new {
        let at = |k: usize| start + row[..k].iter().map(|b| room(b, wide, unit).0).sum::<i32>() + room(&b, wide, unit).1;
        let k = (0..=row.len()).min_by_key(|k| (at(*k) - ends(&b.rect, wide).0).abs()).unwrap_or(0);
        row.insert(k, b);
    }
    l.apps = row;
    placed(l, old, unit)
}

/// The same for a row that is in order already: side by side.
pub fn placed(mut l: Layout, old: &Layout, unit: f32) -> Layout {
    let (wide, Some(mut at)) = (lies(&l), start(&l, old, unit)) else { return l };
    // what comes in slides over the edge of the bar, and only what is on it already is told: it will be like the others
    let like = old.apps.iter().find(|o| room(o, wide, unit).1 == 0).map(|o| o.rect);
    for b in &mut l.apps {
        let (n, free) = room(b, wide, unit);
        if free > 0 {
            b.rect = search::upright(b.rect, l.bar, unit);
        } else if let Some(o) = like {
            if wide { (b.rect.top, b.rect.bottom) = (o.top, o.bottom) } else { (b.rect.left, b.rect.right) = (o.left, o.right) }
        }
        let (a, z) = (at + free, at + n - free);
        if wide { (b.rect.left, b.rect.right) = (a, z) } else { (b.rect.top, b.rect.bottom) = (a, z) }
        at += n;
    }
    l
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::set_units;

    #[test]
    fn a_row_is_worked_out_as_windows_puts_it() {
        // 150 %: `n` buttons of 66 from `start`, a tray that begins at 2097
        let row = |start: i32, n: i32| {
            let b = |id: String, left, right| Button { id, name: String::new(), rect: RECT { left, top: 1368, right, bottom: 1440 } };
            Layout { bar: RECT { left: 0, top: 1368, right: 2560, bottom: 1440 }, apps: (0..n).map(|k| b(format!("Appid: {k}"), start + k * 66, start + (k + 1) * 66)).collect(), tray: vec![b("NotifyItemIcon".into(), 2097, 2560)], ..Default::default() }
        };
        let start = |old: Layout, n: i32| arranged(row(0, n), &old, 1.5).apps[0].rect.left;
        assert_eq!((start(row(950, 10), 11), start(row(950, 10), 9)), (917, 983), "there is room: around the middle");
        // 22 of them are in the middle and end at 2006; one more has no room to the right, and is pushed to the left by all its width
        assert_eq!(start(row(554, 22), 23), 2010 - 23 * 66);
        assert_eq!((start(row(492, 23), 24), start(row(492, 23), 22)), (2010 - 24 * 66, 554), "and back");
        assert_eq!(start(row(12, 10), 11), 12, "from the start of the bar");
    }

    #[test]
    fn an_order_that_was_thought_wrong_is_put_right() {
        crate::bar::enter("an order".into());
        let row = |ids: [&str; 4]| Layout { bar: RECT { left: 0, top: 1368, right: 2560, bottom: 1440 }, apps: ids.iter().enumerate().map(|(k, id)| Button { id: format!("Appid: {id}"), name: String::new(), rect: RECT { left: 1148 + k as i32 * 66, top: 1368, right: 1214 + k as i32 * 66, bottom: 1440 } }).collect(), ..Default::default() };
        // a new one was put before the last, or one was dragged: what is read then counts
        let (is, thought) = (row(["a", "b", "c", "new"]), row(["a", "b", "new", "c"]));
        assert_eq!(ids(&arranged(is.clone(), &thought, 1.5)), ids(&is));
    }

    /// As it was recorded when the search box was switched on, 150 %.
    #[test]
    fn buttons_that_overtake_each_other_keep_their_order() {
        crate::bar::enter("a row".into());
        set_units(1.5, 1.5);
        let b = |id: &str, left, long, top, bottom| Button { id: id.into(), name: String::new(), rect: RECT { left, top, right: left + long, bottom } };
        let row = |apps| Layout { bar: RECT { left: 0, top: 1368, right: 2560, bottom: 1440 }, apps, ..Default::default() };
        let names = ["Appid: a", "Appid: b", "Appid: c", "Appid: d", "Appid: e"];
        let mut before = vec![b("StartButton", 1081, 68, 1368, 1440)];
        before.extend(names.iter().enumerate().map(|(k, n)| b(n, 1149 + 66 * k as i32, 66, 1368, 1440)));
        // some are at their new place already, others still at the old one, and the box is on its way up
        let mut now = vec![b("StartButton", 913, 68, 1368, 1440), b("SearchButton", 984, 330, 1425, 1440)];
        now.extend([(4, 1413), (2, 1449), (0, 1317), (3, 1347), (1, 1383)].map(|(k, x)| b(names[k], x, 66, 1368, 1440)));
        now.sort_by_key(|b| b.rect.left);
        let l = arranged(row(now), &row(before.clone()), 1.5);
        assert_eq!(l.apps.iter().map(|b| (b.id.as_str(), b.rect.left)).collect::<Vec<_>>(), [("StartButton", 913), ("SearchButton", 984), ("Appid: a", 1317), ("Appid: b", 1383), ("Appid: c", 1449), ("Appid: d", 1515), ("Appid: e", 1581)]);
        assert_eq!((l.apps[1].rect.top, l.apps[1].rect.bottom), (1380, 1428));
        let mut off = l.apps.clone();
        off.remove(1);
        assert_eq!(arranged(row(off), &l, 1.5).apps, before, "and back");
        // the button of Task View, half of it on the bar
        let mut more = before.clone();
        more.insert(1, b("TaskViewButton", 1116, 66, 1404, 1440));
        let l = arranged(row(more), &row(before.clone()), 1.5);
        assert_eq!((l.apps[1].id.as_str(), l.apps[1].rect), ("TaskViewButton", RECT { left: 1116, top: 1368, right: 1182, bottom: 1440 }));
    }
}
