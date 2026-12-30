//! What a material offers to whatever stands on it. What is around the icons decides on shapes, a tab, a pill, a well, and asks here
//! which tones they have. None of them knows which material it is on, and a material knows none of them: each goes with each, and
//! another one of either kind changes nothing of the other.
use crate::{canvas::{Look, color}, config::MILK, taskbar::layout::INSET};
use windows::UI::Color;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Native, // as Windows makes it
    Clear,  // glass that bends the wallpaper
    Milk,   // glass that keeps only its colours
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Skin {
    kind: Kind,
    light: bool, // what lies on it is dark
    paper: bool, // the windows of programs are light
    frame: Option<[f32; 3]>, // the line a theme has around its pieces
    pub low: bool, // it is lower than the bar
}

/// How a tab is made. It begins as an edge of a window, light or dark, and turns into the bar on its way down, which shows through: so it
/// has the colour of the system, of the theme or of the wallpaper as the bar has it, and none of its own that would outdo the icon in it.
/// The only strong colour there is the mark.
pub struct Paper {
    pub from: [f32; 3], // red, green, blue, where it leaves the window
    pub to: [f32; 3],   // and at its foot
    pub cover: f32,     // how much of the bar it hides at the foot
    pub line: ([f32; 3], f32), // the line inside its edge, and how strong: that of the bar, which goes on around it
    pub wide: f32, // how wide that is
    pub edge: f32, // how far from the window it begins, where the line of the bar is
}

impl Skin {
    pub fn of(look: &Look) -> Self {
        let kind = if !look.glass { Kind::Native } else if look.config.glass == MILK { Kind::Milk } else { Kind::Clear };
        Self { kind, light: look.lit, paper: look.paper, frame: look.config.theme().map(|t| t.frame), low: look.low }
    }

    /// Whether every thing on it has to be told from the bit of wallpaper right behind it.
    pub fn local(&self) -> bool {
        self.kind == Kind::Clear
    }

    /// How high something may be that stands on it, across the bar.
    pub fn room(&self) -> f32 {
        if self.low { 34. } else { 40. }
    }

    /// How far from the middle of the bar the mark of an app is. On what is lower it is half way between the icon and the edge.
    pub fn foot(&self) -> f32 {
        if self.low { 16. } else { 18.6 }
    }

    /// How strong the highlight of a button is, as a share of that of Windows.
    pub fn calm(&self) -> f32 {
        if self.kind == Kind::Native { 1. } else { 0.5 }
    }

    /// What lies over a button beside the apps while the pointer is there.
    pub fn hover(&self) -> Color {
        match (self.kind, self.light) {
            (Kind::Milk, true) => color(18, 0, 0, 0),
            (Kind::Milk, false) => color(26, 255, 255, 255),
            _ => color(46, 255, 255, 255),
        }
    }

    /// Whether what lies on a tab has to be dark.
    pub fn bright(&self) -> bool {
        self.paper
    }

    pub fn tab(&self) -> Paper {
        // on a bar that is light where the windows are dark, or dark where they are light, it would be grey: less is seen through it
        let cover = if self.light == self.paper { 0.66 } else { 0.88 };
        let (from, to) = if self.paper { ([244.; 3], [252.; 3]) } else { ([32.; 3], [16., 14., 14.]) };
        let white = match (self.kind, self.paper) { (_, true) => 0.95, (Kind::Native, _) => 0.26, (Kind::Milk, _) => 0.38, (Kind::Clear, _) => 0.42 };
        let (line, wide) = self.frame.map_or((([255.; 3], white), 1.), |f| ((f, 0.92), 1.3));
        Paper { from, to, cover, line, wide, edge: if self.low { INSET } else { 0. } }
    }

    /// How much is seen of a tab that only comes while the pointer is on an app. On a bar that is light where the windows are dark, or the other
    /// way round, less of it would be neither, and the mark on it could not be told.
    pub fn faint(&self) -> f32 {
        if self.light == self.paper { 0.5 } else { 0.68 }
    }

    /// The tab behind another one: a little darker, or lighter where all is dark, or it could not be told from the one in front.
    pub fn back(&self) -> Paper {
        let t = self.tab();
        let tone = if self.paper { [220.; 3] } else { [74.; 3] };
        Paper { from: tone, to: tone, cover: 0.85, line: (t.line.0, t.line.1 * 0.7), ..t }
    }

    /// A well sunk into it, for the search box: a little darker than what is around, in the shadow of its upper edge, with light on the
    /// lower one. Premultiplied, with round ends.
    pub fn well(&self, (w, h): (i32, i32), scale: f32) -> Vec<u8> {
        let (dark, shade, light) = match (self.kind, self.light) {
            (Kind::Clear, _) => (0.13, 0.3, 0.3),
            (_, true) => (0.045, 0.17, 0.75),
            (_, false) => (0.2, 0.38, 0.13),
        };
        let (a, b) = (w as f32, h as f32);
        let round = a.min(b) / 2.;
        (0..w * h).flat_map(|i| {
            let (x, y) = ((i % w) as f32 + 0.5 - a / 2., (i / w) as f32 + 0.5 - b / 2.);
            let (qx, qy) = (x.abs() - a / 2. + round, y.abs() - b / 2. + round);
            let e = round - (qx.max(0.).hypot(qy.max(0.)) + qx.max(qy).min(0.)); // how far inside
            let cover = (e + 0.5).clamp(0., 1.);
            // up is where the light is taken away
            let up = if qx > 0. && qy > 0. { qy / qx.hypot(qy).max(0.001) * -y.signum() } else if qx > qy { 0. } else { -y.signum() };
            let e = e.max(0.) / scale;
            let white = light * (1. - (e - 0.5).abs()).clamp(0., 1.) * (-up).max(0.) * cover;
            let black = (dark + shade * ((-e / 1.1).exp() * 0.7 + (-e / 4.).exp() * 0.45) * (0.3 + 0.7 * up).max(0.)).min(1.) * cover * (1. - white);
            [(255. * white) as u8, (255. * white) as u8, (255. * white) as u8, (255. * (white + black)).ceil().min(255.) as u8]
        }).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_well_is_darkest_below_its_upper_edge_and_lit_at_the_lower() {
        for kind in [Kind::Native, Kind::Clear, Kind::Milk] {
            for light in [false, true] {
                let px = Skin { kind, light, paper: light, frame: None, low: false }.well((200, 48), 1.5);
                let at = |x: usize, y: usize| { let i = (y * 200 + x) * 4; [px[i], px[i + 3]] };
                assert!(at(100, 2)[1] > at(100, 24)[1] && at(100, 24)[0] == 0 && at(100, 47)[0] > 20, "{kind:?} {light}");
                assert!(at(0, 0) == [0, 0] && px.chunks_exact(4).all(|p| p[0] <= p[3]));
            }
        }
    }

    #[test]
    fn a_tab_has_the_tone_of_a_window_and_no_colour_and_the_bar_shows_through_its_foot() {
        for kind in [Kind::Native, Kind::Clear, Kind::Milk] {
            for (light, paper) in [(false, false), (false, true), (true, false), (true, true)] {
                let t = Skin { kind, light, paper, frame: Some([240., 202., 116.]), low: true }.tab();
                let grey = |c: [f32; 3]| c.iter().fold(0f32, |a, v| a.max((v - c[1]).abs())) <= 2.;
                assert!(grey(t.from) && grey(t.to) && (t.from[0] > 128.) == paper && (t.to[0] > 128.) == paper);
                assert!(t.cover < 1. && t.line == ([240., 202., 116.], 0.92) && t.edge == INSET);
            }
        }
    }

    #[test]
    fn the_tab_behind_can_be_told_from_the_one_in_front() {
        for kind in [Kind::Native, Kind::Clear, Kind::Milk] {
            for paper in [false, true] {
                let s = Skin { kind, light: paper, paper, frame: None, low: false };
                assert!((s.back().from[0] - s.tab().from[0]).abs() > 20. && s.back().line.1 > 0.);
            }
        }
    }
}
