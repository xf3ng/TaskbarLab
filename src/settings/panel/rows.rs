//! What there is to choose, as data. Another setting is another row here and a place in one of the lists: where it is, how it is drawn and what a
//! click does follows from that.
use crate::{config::{self, Config, FALLS, GLASS, LAYOUTS, MARKS}, hue, light, settings::words::T, taskbar::plan::PLANS, theme::THEMES};

pub struct Row {
    pub label: T,
    pub hint: T, // for what cannot be seen in the little picture
    pub names: fn() -> Vec<T>,
    pub get: fn(&Config) -> usize,
    pub set: fn(&mut Config, usize),
}

const NONE: T = T("", "", "");
const SWITCH: fn() -> Vec<T> = || vec![T("关", "關", "Off"), T("开", "開", "On")];

pub const LAYOUT: usize = 0;
pub const GLASSES: usize = 1;
pub const DEPTH: usize = 2;
pub const MARK: usize = 3;
pub const THEME: usize = 4;
pub const FALL: usize = 5;
pub const PULL: usize = 6;
pub const TILES: usize = 7;
pub const ISLAND: usize = 8;
pub const COLOR: usize = 9;

pub static ROWS: [Row; 10] = [
    Row { label: T("布局", "佈局", "Layout"), hint: NONE, names: || PLANS.iter().take(LAYOUTS).map(|p| p.name).collect(), get: |c| c.layout, set: |c, k| c.layout = k },
    Row { label: T("材质", "材質", "Material"), hint: NONE, names: || GLASS[..config::GLASSES].to_vec(), get: |c| c.glass, set: |c, k| c.glass = k },
    Row { label: T("图标", "圖示", "Icons"), hint: NONE, names: || vec![T("平面", "平面", "Flat"), T("立体", "立體", "3D")], get: |c| c.depth as usize, set: |c, k| c.depth = k == 1 },
    Row { label: T("当前窗口", "目前視窗", "App in use"), hint: NONE, names: || MARKS.to_vec(), get: |c| c.mark, set: |c, k| c.mark = k },
    Row { label: T("节日", "節日", "Festive"), hint: NONE, names: || std::iter::once(T("无", "無", "None")).chain(THEMES.iter().map(|t| t.name)).collect(), get: |c| c.theme, set: |c, k| c.theme = k },
    Row { label: T("飘落", "飄落", "Falling"), hint: NONE, names: || FALLS.to_vec(), get: |c| c.falling, set: |c, k| c.falling = k },
    Row { label: T("拖出落位", "拖出定位", "Drag to snap"), hint: T("图标拖到屏幕一边，窗口就落在那里", "圖示拖到螢幕一邊，視窗就落在那裡", "Pull an icon to a side of the screen"), names: SWITCH, get: |c| c.pull as usize, set: |c, k| c.pull = k == 1 },
    Row { label: T("快捷方块", "快捷方塊", "Quick tiles"), hint: T("点应用右边的小圆点，或按 Ctrl+Alt+Q", "點應用右邊的小圓點，或按 Ctrl+Alt+Q", "The dots beside the apps, or Ctrl+Alt+Q"), names: SWITCH, get: |c| c.tiles as usize, set: |c, k| c.tiles = k == 1 },
    Row { label: T("功能岛", "功能島", "Island"), hint: T("媒体、截图和电脑状态", "媒體、截圖和電腦狀態", "Media, capture and status"), names: SWITCH, get: |c| c.island as usize, set: |c, k| c.island = k == 1 },
    Row { label: T("玻璃颜色", "玻璃顏色", "Glass color"), hint: NONE, names: || hue::NAMES.to_vec(), get: |c| c.color, set: |c, k| c.color = k },
];

/// Why something that is chosen cannot be seen, said beside it: Windows is set that way, or something else that is chosen comes first.
pub fn off(row: usize, c: &Config) -> Option<T> {
    match row {
        GLASSES if light::solid() => Some(T("Windows 已关闭透明效果", "Windows 已關閉透明效果", "Transparency is off in Windows")),
        COLOR if c.shown().glass == 0 && c.color != 0 => Some(T("要先选玻璃材质", "要先選玻璃材質", "Only on glass")),
        FALL if light::still() => Some(T("Windows 已关闭动画", "Windows 已關閉動畫", "Off in Windows")),
        _ => None,
    }
}

/// What counts most has a picture for each choice, the others are a line each.
pub const MAIN: [usize; 2] = [LAYOUT, GLASSES];
pub const LINES: [usize; 5] = [COLOR, DEPTH, MARK, THEME, FALL];
/// On the page behind that, before what is no setting of the taskbar.
pub const EXTRA: [usize; 3] = [PULL, TILES, ISLAND];

/// Whether the two are different in anything that is kept with a click at the foot.
pub fn apart(a: &Config, b: &Config) -> bool {
    ROWS.iter().any(|r| (r.get)(a) != (r.get)(b))
}
