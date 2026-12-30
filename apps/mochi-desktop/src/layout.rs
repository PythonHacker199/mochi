//! Where MOCHI may put its windows.
//!
//! The Windows taskbar comes first: its place is kept free on every screen, also
//! while it hides by itself. Everything here is in pixels.

use mochi_paint::Rect;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, w};

use crate::native::{self, Switches};
use crate::setups::Room;

/// Rounding may let neighbours share a pixel.
const SLACK: f32 = 1.5;

#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    /// The name Windows gives it, such as `\\.\DISPLAY1`.
    pub name: String,
    pub main: bool,
    pub whole: Rect,
    /// Without the taskbar and other bars.
    pub free: Rect,
    pub scale: f32,
    /// The part that a taskbar needs which hides by itself now.
    pub hidden_bar: Option<Rect>,
}

impl Screen {
    /// The 2 of `\\.\DISPLAY2`. Windows keeps it for a screen at the same socket.
    pub fn number(&self) -> u8 {
        let digits: String = self.name.chars().skip_while(|c| !c.is_ascii_digit()).collect();
        digits.parse().unwrap_or(0)
    }
}

/// What the program knows about the screens and about Windows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Outside {
    pub screens: Vec<Screen>,
    pub switches: Switches,
    pub windows_11: bool,
}

impl Outside {
    pub fn read() -> Self {
        Self { screens: screens(), switches: native::switches(), windows_11: native::is_windows_11() }
    }

    /// The screen with this name, or else the main one.
    pub fn screen(&self, name: &str) -> Option<&Screen> {
        self.screens.iter().find(|screen| screen.name == name).or(self.screens.first())
    }

    /// The screen with this number, or the main one for `None`. A number whose screen is
    /// not there gives nothing.
    pub fn numbered(&self, number: Option<u8>) -> Option<&Screen> {
        match number {
            Some(number) => self.screens.iter().find(|screen| screen.number() == number),
            None => self.screens.first(),
        }
    }

    /// The room for widgets on each screen.
    pub fn rooms(&self) -> Vec<Room> {
        let mut rooms = Vec::new();
        for screen in &self.screens {
            let (free, scale) = (screen.free, screen.scale);
            rooms.push(Room { screen: Some(screen.number()), free, scale });
            if screen.main {
                rooms.push(Room { screen: None, free, scale });
            }
        }
        rooms
    }

    /// The screen that a point lies on.
    pub fn screen_at(&self, x: f32, y: f32) -> Option<&Screen> {
        self.screens.iter().find(|screen| screen.whole.contains(x, y))
    }
}

/// The other way round.
pub fn frame(r: Rect) -> RECT {
    RECT { left: r.x as i32, top: r.y as i32, right: r.right() as i32, bottom: r.bottom() as i32 }
}

pub fn rect(r: RECT) -> Rect {
    Rect::new(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32)
}

pub fn overlap(a: Rect, b: Rect) -> bool {
    let both = a.intersect(b);
    both.w > SLACK && both.h > SLACK
}

pub fn inside(a: Rect, area: Rect) -> bool {
    a.x >= area.x - SLACK
        && a.y >= area.y - SLACK
        && a.right() <= area.right() + SLACK
        && a.bottom() <= area.bottom() + SLACK
}

/// What is left of a screen when the taskbar keeps its place. A taskbar that
/// hides by itself is not in the work area, and may be outside the screen now.
fn without_bar(whole: Rect, work: Rect, bar: Option<Rect>) -> Rect {
    let (mut left, mut top) = (work.x.max(whole.x), work.y.max(whole.y));
    let (mut right, mut bottom) = (work.right().min(whole.right()), work.bottom().min(whole.bottom()));
    if let Some(bar) = bar {
        let middle = (bar.x + bar.w / 2.0, bar.y + bar.h / 2.0);
        if bar.w >= bar.h {
            let thick = bar.h.min(whole.h / 4.0);
            if middle.1 > whole.y + whole.h / 2.0 {
                bottom = bottom.min(whole.bottom() - thick);
            } else {
                top = top.max(whole.y + thick);
            }
        } else {
            let thick = bar.w.min(whole.w / 4.0);
            if middle.0 > whole.x + whole.w / 2.0 {
                right = right.min(whole.right() - thick);
            } else {
                left = left.max(whole.x + thick);
            }
        }
    }
    Rect::new(left, top, (right - left).max(0.0), (bottom - top).max(0.0))
}

/// The strip that is in the work area but not free: a taskbar comes out there.
fn hidden_part(whole: Rect, work: Rect, free: Rect) -> Option<Rect> {
    if work.bottom() > free.bottom() + SLACK {
        Some(Rect { y: free.bottom(), h: work.bottom() - free.bottom(), ..whole })
    } else if work.y < free.y - SLACK {
        Some(Rect { h: free.y - whole.y, ..whole })
    } else if work.right() > free.right() + SLACK {
        Some(Rect { x: free.right(), w: work.right() - free.right(), ..whole })
    } else if work.x < free.x - SLACK {
        Some(Rect { w: free.x - whole.x, ..whole })
    } else {
        None
    }
}

/// The place for `card` that is nearest to where it wants to be, inside `area`
/// and clear of `taken`. `None` if there is no room.
pub fn nearest_free(card: Rect, taken: &[Rect], area: Rect, gap: f32) -> Option<(f32, f32)> {
    if card.w > area.w + SLACK || card.h > area.h + SLACK {
        return None;
    }
    let (most_x, most_y) = ((area.right() - card.w).max(area.x), (area.bottom() - card.h).max(area.y));
    let tame = |x: f32, y: f32| (x.clamp(area.x, most_x), y.clamp(area.y, most_y));
    let free = |(x, y): (f32, f32)| {
        let spot = Rect { x, y, ..card };
        !taken.iter().any(|other| overlap(spot, *other))
    };
    let wanted = tame(card.x, card.y);
    if free(wanted) {
        return Some(wanted);
    }
    // The nearest free place touches something on each side it was pushed to.
    let mut across = vec![wanted.0, area.x, most_x];
    let mut down = vec![wanted.1, area.y, most_y];
    for other in taken {
        across.extend([other.x - gap - card.w, other.right() + gap]);
        down.extend([other.y - gap - card.h, other.bottom() + gap]);
    }
    let distance = |(x, y): (f32, f32)| (x - wanted.0).powi(2) + (y - wanted.1).powi(2);
    let mut best: Option<(f32, f32)> = None;
    for x in &across {
        for y in &down {
            let spot = tame(*x, *y);
            if best.is_none_or(|best| distance(spot) < distance(best)) && free(spot) {
                best = Some(spot);
            }
        }
    }
    best
}

/// Where the main taskbar is when it is shown.
fn main_bar() -> Option<Rect> {
    let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() };
    // SAFETY: `data` is valid and has its size filled in.
    let found = unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &mut data) } != 0;
    Some(rect(data.rc)).filter(|bar| found && bar.w > 0.0 && bar.h > 0.0)
}

/// The taskbars on the other screens.
fn other_bars() -> Vec<(HMONITOR, Rect)> {
    let (mut bars, mut last) = (Vec::new(), None);
    // SAFETY: plain searches and queries; the out pointer is to a local.
    unsafe {
        while let Ok(bar) = FindWindowExW(None, last, w!("Shell_SecondaryTrayWnd"), None) {
            let mut place = RECT::default();
            if IsWindowVisible(bar).as_bool() && GetWindowRect(bar, &mut place).is_ok() {
                bars.push((MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST), rect(place)));
            }
            last = Some(bar);
        }
    }
    bars
}

/// All screens, the main one first.
pub fn screens() -> Vec<Screen> {
    extern "system" fn add(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector passed below, alive for the whole call.
        unsafe { &mut *(list.0 as *mut Vec<HMONITOR>) }.push(monitor);
        BOOL(1)
    }
    let mut found: Vec<HMONITOR> = Vec::new();
    // SAFETY: the callback only runs during this call.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut found as isize)) };
    let (main_bar, bars) = (main_bar(), other_bars());
    let mut screens: Vec<Screen> = found
        .into_iter()
        .filter_map(|monitor| {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            let (mut dpi, mut same) = (96, 96);
            // SAFETY: the larger struct starts with the smaller one and says its size;
            // out pointers are to locals.
            unsafe {
                GetMonitorInfoW(monitor, (&raw mut info).cast()).ok().ok()?;
                let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            }
            let end = info.szDevice.iter().position(|c| *c == 0).unwrap_or(info.szDevice.len());
            let main = info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0;
            let bar =
                if main { main_bar } else { bars.iter().find(|(on, _)| *on == monitor).map(|(_, bar)| *bar) };
            let (whole, work) = (rect(info.monitorInfo.rcMonitor), rect(info.monitorInfo.rcWork));
            let free = without_bar(whole, work, bar);
            Some(Screen {
                name: String::from_utf16_lossy(&info.szDevice[..end]),
                main,
                whole,
                free,
                hidden_bar: hidden_part(whole, work, free),
                scale: dpi.max(96) as f32 / 96.0,
            })
        })
        .collect();
    screens.sort_by(|a, b| b.main.cmp(&a.main).then_with(|| a.name.cmp(&b.name)));
    screens
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: Rect = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1200.0 };

    #[test]
    fn the_taskbar_keeps_its_place_on_every_edge_also_while_it_hides() {
        let shown = Rect::new(0.0, 1140.0, 1920.0, 60.0);
        let above_it = Rect::new(0.0, 0.0, 1920.0, 1140.0);
        assert_eq!(without_bar(WHOLE, above_it, Some(shown)), above_it);
        // Hidden: the work area is the whole screen and the bar is outside.
        assert_eq!(without_bar(WHOLE, WHOLE, Some(Rect { y: 1198.0, ..shown })), above_it);
        let on_top = Rect::new(0.0, 60.0, 1920.0, 1140.0);
        assert_eq!(without_bar(WHOLE, WHOLE, Some(Rect { y: -58.0, ..shown })), on_top);
        let right = Rect::new(1918.0, 0.0, 70.0, 1200.0);
        assert_eq!(without_bar(WHOLE, WHOLE, Some(right)), Rect::new(0.0, 0.0, 1850.0, 1200.0));
        let left = Rect::new(-68.0, 0.0, 70.0, 1200.0);
        assert_eq!(without_bar(WHOLE, WHOLE, Some(left)), Rect::new(70.0, 0.0, 1850.0, 1200.0));
        assert_eq!(without_bar(WHOLE, WHOLE, None), WHOLE, "no taskbar on this screen");
        assert_eq!(hidden_part(WHOLE, above_it, above_it), None);
        assert_eq!(hidden_part(WHOLE, WHOLE, above_it), Some(shown));
        assert_eq!(hidden_part(WHOLE, WHOLE, on_top), Some(Rect { y: 0.0, ..shown }));
    }

    #[test]
    fn a_card_moves_only_as_far_as_it_must() {
        let card = Rect::new(100.0, 100.0, 200.0, 100.0);
        assert_eq!(nearest_free(card, &[], WHOLE, 10.0), Some((100.0, 100.0)));
        let other = Rect::new(280.0, 0.0, 400.0, 400.0);
        assert_eq!(nearest_free(card, &[other], WHOLE, 10.0), Some((70.0, 100.0)));
        let outside = Rect { x: 5000.0, y: -90.0, ..card };
        assert_eq!(nearest_free(outside, &[], WHOLE, 10.0), Some((1720.0, 0.0)));
        assert_eq!(nearest_free(card, &[WHOLE], WHOLE, 10.0), None, "nothing is free");
        assert_eq!(nearest_free(Rect { w: 4000.0, ..card }, &[], WHOLE, 10.0), None, "too wide");
    }

    #[test]
    fn many_cards_never_end_up_on_each_other() {
        let mut taken: Vec<Rect> = Vec::new();
        for index in 0..30 {
            let size = 100.0 + (index * 37 % 160) as f32;
            let card = Rect::new((index * 211 % 1500) as f32, (index * 97 % 900) as f32, size, size * 0.7);
            if let Some((x, y)) = nearest_free(card, &taken, WHOLE, 12.0) {
                let spot = Rect { x, y, ..card };
                assert!(inside(spot, WHOLE) && !taken.iter().any(|other| overlap(spot, *other)));
                taken.push(spot);
            }
        }
        assert!(taken.len() > 20);
    }

    #[test]
    fn this_pc_has_a_main_screen_with_room() {
        let screens = screens();
        // A build server may have no screen at all.
        if let Some(first) = screens.first() {
            assert!(first.main && inside(first.free, first.whole) && first.free.w > 0.0);
            assert_eq!(screens.iter().filter(|screen| screen.main).count(), 1);
        }
    }
}
