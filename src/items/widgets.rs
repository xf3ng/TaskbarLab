//! The widgets: the weather and the news, at the start of the bar or beside the tray. They are read off the system's own taskbar and shown as
//! they are; only on glass ours are seen (`taskbar/content.rs`), and Windows needs no help to move them.
use crate::canvas::{Canvas, Look};
use crate::{desktop::Behind, frame::Picture, native::Layout, state::{Side, State}, taskbar::content::Art};
use windows::UI::Composition::ContainerVisual;
use windows::Win32::Foundation::RECT;
use windows::core::Result;

pub struct Widgets(Art);

impl Widgets {
    /// `free`: they lie on the wallpaper itself.
    pub fn new(cv: &Canvas, to: &ContainerVisual, free: bool) -> Self {
        Self(Art::new(cv, to, false, free)) // its pictures are bright enough to need no light behind them
    }

    pub fn show(&mut self, side: Option<&Side>, look: &Look, behind: Option<&Behind>) -> Result<()> {
        self.0.show(side, look, behind)
    }
}

/// The weather as the widgets tell it, as far as it moves anything.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub enum Sky {
    #[default]
    Calm,
    Windy, // rain, or some wind
    Storm,
    Snow,
}

/// What the name of their button tells: "Widgets 12°C Partly cloudy", in the languages this program speaks. None = it is not about the
/// weather just now, but about news or shares.
pub fn sky(name: &str) -> Option<Sky> {
    let name = name.split_once('°')?.1.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| name.contains(w));
    Some(if has(&["雪", "snow", "flurr", "sleet", "blizzard"]) {
        Sky::Snow
    } else if has(&["雷", "暴", "台风", "颱風", "大风", "大風", "强风", "強風", "大雨", "thunder", "storm", "gale", "hurricane", "heavy rain", "strong wind"]) {
        Sky::Storm
    } else if has(&["雨", "风", "風", "rain", "shower", "drizzle", "wind", "breez"]) {
        Sky::Windy
    } else {
        Sky::Calm
    })
}

/// What answers to the pointer.
pub fn places(f: &State) -> impl Iterator<Item = RECT> {
    f.widgets.iter().map(|b| b.rect)
}

impl Picture {
    /// What they show.
    pub fn widgets(&self, l: &Layout, bg: [u8; 3], light: bool, scale: f32) -> Option<Side> {
        self.side(&l.widgets, l.bar, bg, light, scale)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_weather_is_told_in_every_language_here() {
        for (name, is) in [("小组件 12°C 局部多云", Some(Sky::Calm)), ("小组件 8°C 小雨", Some(Sky::Windy)), ("小工具 26°C 雷陣雨", Some(Sky::Storm)), ("小组件 -2°C 小雪", Some(Sky::Snow)), ("Widgets 54°F Partly cloudy", Some(Sky::Calm)), ("Widgets 48°F Light rain", Some(Sky::Windy)), ("Widgets 60°F Thunderstorm", Some(Sky::Storm)), ("Widgets 30°F Snow showers", Some(Sky::Snow)), ("小组件 上证指数 +0.4%", None), ("", None)] {
            assert_eq!(sky(name), is, "{name}");
        }
    }
}
