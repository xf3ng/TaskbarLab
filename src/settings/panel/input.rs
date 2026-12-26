//! What a click and the keyboard do.
use super::{place::spots, rename, rows::ROWS, state::{S, Spot, change, config, keep, redraw}};
use crate::{bar, config::{self as settings, Config}, settings::words};
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub fn press(s: Spot) {
    match s {
        Spot::Choice(row, k) => change(|c| (ROWS[row].set)(c, k)),
        Spot::Switch(row) => change(|c| (ROWS[row].set)(c, 1 - (ROWS[row].get)(c))),
        Spot::More => S.with_borrow_mut(|s| s.more = !s.more),
        Spot::Auto => {
            let on = !S.with_borrow(|s| s.auto);
            let r = settings::set_autostart(on);
            S.with_borrow_mut(|s| {
                s.auto = if r.is_ok() { on } else { !on };
                s.error = r.err().unwrap_or_default();
            });
        }
        Spot::Lang(k) => {
            // that of Windows is no choice of its own: it goes along when Windows gets another one
            let lang = if words::of_system() == k { 0 } else { k + 1 };
            change(|c| c.lang = lang);
            words::speak(lang);
            // kept at once: nobody wants to say it twice
            S.with_borrow_mut(|s| {
                s.kept.lang = lang;
                #[cfg(not(test))]
                s.kept.save();
            });
            rename();
        }
        // the language is no look
        Spot::Native => change(|c| *c = Config { lang: c.lang, ..Config::default() }),
        Spot::Back => {
            let kept = S.with_borrow(|s| s.kept.clone());
            change(|c| *c = Config { lang: c.lang, ..kept });
        }
        Spot::Keep => keep(),
        Spot::Quit => bar::quit(),
    }
    // what is gone cannot be under the pointer
    let all = spots();
    S.with_borrow_mut(|s| s.hot = s.hot.filter(|h| all.iter().any(|a| a.0 == *h)));
    redraw();
}

/// Those between which the arrows go: the choices of a row, or the languages.
fn alike(a: Spot, b: Spot) -> bool {
    match (a, b) {
        (Spot::Choice(a, _), Spot::Choice(b, _)) => a == b,
        (Spot::Lang(_), Spot::Lang(_)) => true,
        _ => a == b,
    }
}

/// False for a key that means nothing here.
pub fn key(code: u16, back: bool) -> bool {
    let all: Vec<Spot> = spots().into_iter().map(|s| s.0).collect();
    let at = S.with_borrow(|s| s.focus).and_then(|f| all.iter().position(|a| *a == f));
    let go = |to: usize| S.with_borrow_mut(|s| (s.focus, s.hot) = (Some(all[to]), None));
    let n = all.len();
    match (VIRTUAL_KEY(code), at) {
        (VK_TAB, _) if back => go(at.map_or(n - 1, |a| (a + n - 1) % n)),
        (VK_TAB, _) => go(at.map_or(0, |a| (a + 1) % n)),
        // a choice is taken at once, as the taskbar shows it
        (VK_LEFT | VK_RIGHT, Some(a)) => {
            let to = if code == VK_LEFT.0 { a.checked_sub(1) } else { Some(a + 1) };
            if let Some(to) = to.filter(|t| *t < n && alike(all[*t], all[a])) {
                go(to);
                press(all[to]);
            }
        }
        // to the next row, or back: there to what is chosen
        (VK_UP | VK_DOWN, _) => {
            let to = match at {
                None => 0,
                Some(a) if code == VK_DOWN.0 => (a..n).find(|k| !alike(all[*k], all[a])).unwrap_or(0),
                Some(a) => (0..a).rev().find(|k| !alike(all[*k], all[a])).unwrap_or(n - 1),
            };
            let now = config();
            go(if let Spot::Choice(row, _) = all[to] { all.iter().position(|s| *s == Spot::Choice(row, (ROWS[row].get)(&now))).unwrap_or(to) } else { to });
        }
        (VK_SPACE | VK_RETURN, Some(a)) => press(all[a]),
        (VK_SPACE | VK_RETURN | VK_LEFT | VK_RIGHT, _) => {}
        _ => return false,
    }
    redraw();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::panel::{place::hit, rows::{GLASSES, LAYOUT, PULL, THEME}};

    fn click(s: Spot) {
        let r = spots().into_iter().find(|a| a.0 == s).unwrap_or_else(|| panic!("{s:?} is not there")).1;
        press(hit((r.left + 3., r.bottom - 3.)).unwrap());
    }

    #[test]
    fn every_choice_can_be_clicked() {
        for (s, _) in spots() {
            if let Spot::Choice(row, k) = s {
                click(s);
                assert_eq!((ROWS[row].get)(&config()), k);
            }
        }
        click(Spot::More);
        let was = config().pull;
        click(Spot::Switch(PULL));
        assert!(config().pull != was);
        click(Spot::More);
        assert!(!S.with_borrow(|s| s.more));
    }

    #[test]
    fn what_is_kept_can_be_gone_back_to_and_native_leaves_the_language() {
        change(|c| *c = Config::default());
        S.with_borrow_mut(|s| s.kept = Config { glass: 1, ..Config::default() });
        change(|c| (c.glass, c.lang) = (2, 3));
        press(Spot::Back);
        assert_eq!(config(), Config { glass: 1, lang: 3, ..Config::default() });
        assert!(!spots().iter().any(|s| s.0 == Spot::Keep), "nothing is different now");
        press(Spot::Native);
        assert_eq!(config(), Config { lang: 3, ..Config::default() });
    }

    #[test]
    fn the_language_of_windows_is_followed() {
        let own = words::of_system();
        press(Spot::Lang((own + 1) % 3));
        assert!(config().lang == (own + 1) % 3 + 1 && words::now() == (own + 1) % 3);
        press(Spot::Lang(own));
        assert!(config().lang == 0 && words::now() == own);
    }

    #[test]
    fn the_keyboard_comes_to_everything() {
        for more in [false, true] {
            S.with_borrow_mut(|s| (s.more, s.focus) = (more, None));
            let focus = || S.with_borrow(|s| s.focus).unwrap();
            let all: Vec<_> = (0..spots().len()).map(|_| { assert!(key(VK_TAB.0, false)); focus() }).collect();
            assert_eq!(all, spots().into_iter().map(|s| s.0).collect::<Vec<_>>());
        }
        change(|c| (c.layout, c.glass, c.theme) = (1, 0, 0));
        S.with_borrow_mut(|s| (s.more, s.focus) = (false, Some(Spot::Choice(GLASSES, 0))));
        let press = |k: VIRTUAL_KEY, n| (0..n).for_each(|_| _ = key(k.0, false));
        press(VK_RIGHT, 4);
        assert_eq!(config().glass, 2, "it stays in its row");
        press(VK_UP, 1);
        assert_eq!(S.with_borrow(|s| s.focus), Some(Spot::Choice(LAYOUT, 1)), "what is chosen there");
        press(VK_DOWN, 4);
        press(VK_RIGHT, 1);
        assert_eq!((S.with_borrow(|s| s.focus), config().theme), (Some(Spot::Choice(THEME, 1)), 1));
        assert!(!key(VK_A.0, false), "what means nothing is left to Windows");
    }
}
