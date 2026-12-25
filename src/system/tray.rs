//! The tray: where its icons are, and what is shown there. The widgets are read in the same way (`items/widgets.rs`).
use crate::frame::{Picture, dpi};
use crate::native::{self, Button, union};
use crate::state::Side;
use windows::Win32::Foundation::RECT;

/// Puts them in the order in which they stand. After an icon was dragged in the tray it can be told to reach to the end of the bar: none
/// goes further than to the next one.
pub(super) fn apart(b: &mut [Button], wide: bool) {
    b.sort_by_key(|b| if wide { b.rect.left } else { b.rect.top });
    for i in 1..b.len() {
        let next = b[i].rect;
        let r = &mut b[i - 1].rect;
        if wide && next.left > r.left { r.right = r.right.min(next.left) } else if !wide && next.top > r.top { r.bottom = r.bottom.min(next.top) }
    }
}

impl Picture {
    /// Takes what these buttons show off the bar. Signs and text of one colour are kept apart: on glass they need another one.
    pub fn side(&self, buttons: &[Button], bar: RECT, bg: [u8; 3], light: bool, scale: f32) -> Option<Side> {
        let wide = self.w > self.h;
        let long = |r: RECT| if wide { r.right - r.left } else { r.bottom - r.top };
        let all = union(buttons)?;
        let rect = RECT { left: (all.left - bar.left).max(0), top: (all.top - bar.top).max(0), right: (all.right - bar.left).min(self.w), bottom: (all.bottom - bar.top).min(self.h) };
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        if w < 1 || h < 1 {
            return None;
        }
        let (mut color, mut ink) = (vec![0u8; (w * h * 4) as usize], vec![0u8; (w * h) as usize]);
        // the corners of the bar are cut off in the picture, and nothing is shown as far out
        // farther at the side away from the edge of the screen, where the taskbar itself can be cut
        let (rim, free) = ((5. * scale) as i32, (8. * scale) as i32);
        let (rim, end) = if native::edge().1 { (rim, free) } else { (free, rim) };
        // the narrow one at the very end shows nothing
        for b in buttons.iter().filter(|b| long(b.rect) as f32 > 14. * dpi()) {
            let r = RECT { left: b.rect.left - bar.left, top: b.rect.top - bar.top, right: b.rect.right - bar.left, bottom: b.rect.bottom - bar.top };
            // the icon of a program is its own affair: nothing of it is changed
            if b.id == "NotifyItemIcon" {
                self.whole(r, &mut color, rect);
                continue;
            }
            let own = self.around(r);
            let r = if wide { RECT { top: r.top.max(rim), bottom: r.bottom.min(self.h - end), ..r } } else { RECT { left: r.left.max(rim), right: r.right.min(self.w - end), ..r } };
            self.pick(r, own, bg, light, |_, _| true, rect, &mut color, &mut ink);
        }
        Some(Side { rect, color, ink })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::set_units;

    #[test]
    fn an_icon_in_the_tray_ends_where_the_next_begins() {
        let b = |left, right| Button { id: "NotifyItemIcon".into(), name: String::new(), rect: RECT { left, top: 0, right, bottom: 72 } };
        let mut row = [b(57, 760), b(201, 249), b(105, 153), b(153, 201)];
        apart(&mut row, true);
        assert_eq!(row.map(|b| (b.rect.left, b.rect.right)), [(57, 105), (105, 153), (153, 201), (201, 249)]);
    }

    #[test]
    fn text_comes_off_the_bar_as_ink_and_an_icon_in_its_colours() {
        crate::bar::enter("a side".into());
        set_units(1., 1.);
        let bar = RECT { left: 0, top: 0, right: 200, bottom: 48 };
        let b = |a, z| Button { id: "SystemTrayIcon".into(), name: String::new(), rect: RECT { left: a, top: 0, right: z, bottom: 48 } };
        // an orange icon at 20..40, text at 60..64, the second button highlighted with text at 130..134
        let px = (0..48).flat_map(|y| (0..200).flat_map(move |x| {
            let row = (16..32).contains(&y);
            if row && (20..40).contains(&x) { [20, 140, 250, 255] } else if row && ((60..64).contains(&x) || (130..134).contains(&x)) { [26, 26, 26, 255] } else if x >= 100 { [240, 240, 240, 255] } else { [217, 217, 217, 255] }
        })).collect();
        let s = Picture { px, w: 200, h: 48 }.side(&[b(0, 100), b(100, 200)], bar, [217; 3], true, 1.).unwrap();
        let at = |x: usize| (24 * 200 + x, s.ink[24 * 200 + x], s.color[(24 * 200 + x) * 4 + 3]);
        assert_eq!((at(30).1, &s.color[at(30).0 * 4..at(30).0 * 4 + 4]), (0, &[20, 140, 250, 255][..]));
        assert!(at(61).1 > 240 && at(61).2 == 0 && at(131).1 > 240 && at(131).2 == 0);
        assert!([5, 50, 80, 105, 160, 195].iter().all(|x| (at(*x).1, at(*x).2) == (0, 0)), "neither the bar nor a highlight");
    }
}
