//! Gives the real Windows taskbar another shape.
//!
//! Nothing is loaded into Explorer and no setting is changed. MOCHI asks
//! Windows to show only parts of the taskbar's window, and puts a panel of its
//! own behind those parts. [`restore`] takes the shape away again.

use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use mochi_design::Color;
use mochi_design::prefs::Design;
use mochi_design::tokens::Elevation;
use mochi_paint::{Canvas, Rect};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SetUnhandledExceptionFilter};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Result, w};

use crate::backdrop::Behind;
use crate::effects::{Effect, tint};
use crate::settings::TaskbarLook;

/// Room above the taskbar for the shadow of the panels.
pub const ABOVE: f32 = 14.0;
/// Between the panels and the edges of the taskbar.
const GAP: f32 = 3.0;
const SIDE: f32 = 8.0;
const RADIUS: f32 = 15.0;

/// Where things are, in pixels from the left edge of the taskbar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Parts {
    pub weather: Option<(i32, i32)>,
    pub apps: Option<(i32, i32)>,
    pub tray: Option<(i32, i32)>,
}

fn find() -> Option<HWND> {
    // SAFETY: the name is static.
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok() }
}

fn bounds(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: the out pointer is to a local.
    unsafe { GetWindowRect(hwnd, &mut rect) }.ok().map(|()| rect)
}

/// Gives the taskbar its normal shape back. Safe to call at any time.
pub fn restore() {
    if let Some(hwnd) = find() {
        // SAFETY: no region means the whole window.
        unsafe { SetWindowRgn(hwnd, None, true) };
    }
}

/// Takes the shape away even if this program fails.
pub fn restore_after_a_crash() {
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        restore();
        before(info);
    }));
    extern "system" fn failed(_: *const EXCEPTION_POINTERS) -> i32 {
        restore();
        0 // Windows then handles the crash as usual.
    }
    // SAFETY: the function stays valid as long as the program runs.
    unsafe { SetUnhandledExceptionFilter(Some(failed)) };
}

/// Whether Windows itself, with the taskbar, is set to dark.
pub fn windows_is_dark() -> bool {
    let (mut light, mut size) = (0u32, 4u32);
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    // SAFETY: the out pointers are to locals and the size is given.
    let read = unsafe {
        let out = Some((&raw mut light).cast());
        RegGetValueW(
            HKEY_CURRENT_USER,
            key,
            w!("SystemUsesLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            out,
            Some(&mut size),
        )
    };
    read.is_ok() && light == 0
}

pub struct Taskbar {
    hwnd: Option<HWND>,
    parts: Arc<Mutex<Parts>>,
    ask: Sender<isize>,
    /// The panels that are on now, in pixels inside the taskbar.
    pub panels: Vec<RECT>,
    pub rect: RECT,
    pub shown: bool,
}

impl Taskbar {
    /// `owner` gets `message` when new positions are known.
    pub fn new(owner: HWND, message: u32) -> Self {
        let parts = Arc::<Mutex<Parts>>::default();
        let (ask, asked) = channel::<isize>();
        let (result, owner) = (parts.clone(), owner.0 as isize);
        std::thread::spawn(move || {
            // SAFETY: first COM call on this thread.
            let reader = unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
                CoCreateInstance::<_, IUIAutomation>(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
            };
            let Ok(reader) = reader else { return };
            while let Ok(mut hwnd) = asked.recv() {
                while let Ok(newer) = asked.try_recv() {
                    hwnd = newer;
                }
                let Ok(found) = measure(&reader, HWND(hwnd as *mut _)) else { continue };
                // While the taskbar slides or hides, its buttons are not reported.
                if found.apps.is_none() {
                    continue;
                }
                let old =
                    std::mem::replace(&mut *result.lock().unwrap_or_else(PoisonError::into_inner), found);
                if old != found {
                    // SAFETY: posting to a window that is gone only fails.
                    let _ =
                        unsafe { PostMessageW(Some(HWND(owner as *mut _)), message, WPARAM(0), LPARAM(0)) };
                }
            }
        });
        Self { hwnd: None, parts, ask, panels: Vec::new(), rect: RECT::default(), shown: false }
    }

    pub fn hwnd(&self) -> Option<HWND> {
        self.hwnd
    }

    /// Explorer can restart, and then there is a new taskbar.
    pub fn look_again(&mut self) -> Option<HWND> {
        self.hwnd = find();
        self.panels.clear();
        self.hwnd
    }

    /// Asks for the button positions; the answer arrives as a message.
    pub fn measure(&self) {
        if let Some(hwnd) = self.hwnd.filter(|_| self.shown) {
            let _ = self.ask.send(hwnd.0 as isize);
        }
    }

    /// Puts the right shape on. Returns true when the panels or the place changed.
    pub fn shape(&mut self, look: TaskbarLook, screen: (i32, i32), scale: f32) -> bool {
        let Some((hwnd, rect)) = self.hwnd.and_then(|hwnd| Some((hwnd, bounds(hwnd)?))) else { return false };
        // SAFETY: plain query.
        let visible = unsafe { IsWindowVisible(hwnd).as_bool() };
        // Only a taskbar along the bottom edge is shaped.
        let wide = rect.right - rect.left > rect.bottom - rect.top && rect.top > screen.1 / 2;
        // A hidden taskbar leaves a thin line. It needs its full width, because
        // that line is what the pointer touches to bring it back.
        let shown = visible && wide && rect.top < screen.1 - (6.0 * scale) as i32;
        let panels = if shown && look != TaskbarLook::Windows {
            let parts = *self.parts.lock().unwrap_or_else(PoisonError::into_inner);
            panels(look, parts, (rect.right - rect.left, rect.bottom - rect.top), scale)
        } else {
            Vec::new()
        };
        let changed = self.rect != rect || self.shown != shown || self.panels != panels;
        let mut on = RECT::default();
        // SAFETY: the out pointer is to a local.
        let kept = unsafe { GetWindowRgnBox(hwnd, &mut on) } != RGN_ERROR;
        if self.panels != panels || kept == panels.is_empty() {
            apply(hwnd, &panels, scale);
        }
        if shown && !self.shown {
            (self.rect, self.shown) = (rect, shown);
            self.measure();
        }
        (self.rect, self.shown, self.panels) = (rect, shown, panels);
        changed
    }
}

fn apply(hwnd: HWND, panels: &[RECT], scale: f32) {
    if panels.is_empty() {
        // SAFETY: no region means the whole window.
        unsafe { SetWindowRgn(hwnd, None, true) };
        return;
    }
    let round = (RADIUS * 2.0 * scale) as i32;
    // SAFETY: helper regions are freed; the system owns the last one once it is set.
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for p in panels {
            let part = CreateRoundRectRgn(p.left, p.top, p.right + 1, p.bottom + 1, round, round);
            CombineRgn(Some(all), Some(all), Some(part), RGN_OR);
            let _ = DeleteObject(part.into());
        }
        if SetWindowRgn(hwnd, Some(all), true) == 0 {
            let _ = DeleteObject(all.into());
        }
    }
}

fn measure(reader: &IUIAutomation, hwnd: HWND) -> Result<Parts> {
    // SAFETY: the objects live on this thread; the window handle may be stale, which is an error.
    unsafe {
        let wanted = reader.CreateCacheRequest()?;
        for property in [UIA_AutomationIdPropertyId, UIA_ClassNamePropertyId, UIA_BoundingRectanglePropertyId]
        {
            wanted.AddProperty(property)?;
        }
        let buttons = reader
            .CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(UIA_ButtonControlTypeId.0))?;
        let found =
            reader.ElementFromHandle(hwnd)?.FindAllBuildCache(TreeScope_Descendants, &buttons, &wanted)?;
        let left = bounds(hwnd).unwrap_or_default().left;
        let mut parts = Parts::default();
        for index in 0..found.Length()? {
            let button = found.GetElement(index)?;
            let rect = button.CachedBoundingRectangle()?;
            if rect.right <= rect.left {
                continue;
            }
            let part = if String::from_utf16_lossy(&button.CachedClassName()?).starts_with("SystemTray.") {
                &mut parts.tray
            } else if String::from_utf16_lossy(&button.CachedAutomationId()?) == "WidgetsButton" {
                &mut parts.weather
            } else {
                &mut parts.apps
            };
            let (from, to) = (rect.left - left, rect.right - left);
            *part = Some(part.map_or((from, to), |(a, b)| (a.min(from), b.max(to))));
        }
        Ok(parts)
    }
}

/// The parts of the taskbar that stay visible.
fn panels(look: TaskbarLook, parts: Parts, (width, height): (i32, i32), scale: f32) -> Vec<RECT> {
    let px = |v: f32| (v * scale).round() as i32;
    let (top, bottom) = (px(GAP), height - px(GAP));
    let edge = px(4.0);
    let panel = |(from, to): (i32, i32)| RECT {
        left: (from - px(SIDE)).max(edge),
        top,
        right: (to + px(SIDE)).min(width - edge),
        bottom,
    };
    let wanted = match look {
        TaskbarLook::Windows => return Vec::new(),
        TaskbarLook::Islands => [parts.weather, parts.apps, parts.tray],
        TaskbarLook::Dock => [None, parts.apps, parts.tray],
        TaskbarLook::Bar => [None; 3],
    };
    if wanted[1].is_none() {
        // Also the answer while the positions are not known yet: nothing gets lost.
        return vec![panel((0, width))];
    }
    let mut list: Vec<RECT> = wanted.into_iter().flatten().map(panel).collect();
    list.sort_by_key(|r| r.left);
    // Panels that would touch become one.
    list.into_iter().fold(Vec::new(), |mut out: Vec<RECT>, next| {
        match out.last_mut() {
            Some(last) if next.left < last.right + edge => last.right = last.right.max(next.right),
            _ => out.push(next),
        }
        out
    })
}

/// The colour behind the taskbar. Windows draws its signs in white or black,
/// whatever MOCHI's theme is, so this follows Windows and takes only a tint.
fn plate_color(design: &Design, dark: bool) -> Color {
    let color = &design.theme.color;
    let (base, strength) =
        if dark { (Color::rgb(24, 26, 36), 0.16) } else { (Color::rgb(252, 252, 255), 0.22) };
    base.mix(color.accent, strength)
}

/// Draws the panels that show through and around the taskbar.
/// The origin is [`ABOVE`] over the taskbar's top-left corner.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    canvas: &Canvas,
    design: &Design,
    panels: &[RECT],
    scale: f32,
    dark: bool,
    effect: Effect,
    behind: Option<&Behind>,
) {
    let plate = plate_color(design, dark);
    let signs = if dark { Color::WHITE } else { Color::BLACK };
    let effect = if effect == Effect::Auto { Effect::Acrylic } else { effect };
    let dip = |v: i32| v as f32 / scale;
    for p in panels {
        let rect = Rect::new(dip(p.left), dip(p.top) + ABOVE, dip(p.right - p.left), dip(p.bottom - p.top));
        // A little larger than the hole, so the smooth edge of this panel hides
        // the stepped edge of the taskbar's shape.
        let rect = rect.inset(-1.0);
        let radius = RADIUS + 1.0;
        if effect == Effect::Clear {
            // The signs belong to Windows and cannot change their colour or get a
            // shadow, so even a clear bar takes the little colour they need.
            let sky = behind.map_or((Color::BLACK, Color::WHITE), |b| b.range(rect, true));
            canvas.fill(rect, radius, plate.fade(tint(plate, signs, sky, 0.0, 3.0)));
        } else {
            canvas.shadow(rect, radius, Elevation::Raised, design.theme.color.shadow);
        }
        effect.panel(canvas, behind, rect, radius, plate, signs, 1.0);
        if effect == Effect::Opaque {
            canvas.outline(rect, radius, 1.0, signs.fade(0.14));
        }
    }
}

#[cfg(test)]
mod tests {
    use mochi_design::{Preferences, ThemeId};

    use super::*;

    /// Measured on a real taskbar at 125% scaling.
    const REAL: Parts = Parts { weather: Some((8, 198)), apps: Some((739, 1180)), tray: Some((1563, 1920)) };

    fn spans(look: TaskbarLook, parts: Parts) -> Vec<(i32, i32)> {
        panels(look, parts, (1920, 60), 1.25).into_iter().map(|r| (r.left, r.right)).collect()
    }

    #[test]
    fn every_look_keeps_the_buttons_it_promises() {
        assert_eq!(spans(TaskbarLook::Islands, REAL), [(5, 208), (729, 1190), (1553, 1915)]);
        assert_eq!(spans(TaskbarLook::Dock, REAL), [(729, 1190), (1553, 1915)]);
        assert_eq!(spans(TaskbarLook::Bar, REAL), [(5, 1915)]);
        assert!(spans(TaskbarLook::Windows, REAL).is_empty());
    }

    #[test]
    fn nothing_is_cut_off_when_positions_are_unknown_or_crowded() {
        assert_eq!(spans(TaskbarLook::Dock, Parts::default()), [(5, 1915)]);
        let crowded = Parts { apps: Some((200, 1560)), ..REAL };
        assert_eq!(spans(TaskbarLook::Islands, crowded), [(5, 1915)]);
    }

    #[test]
    fn taskbar_signs_stay_readable_in_every_theme() {
        for theme in ThemeId::ALL {
            let design = Preferences { theme, ..Default::default() }.resolve(true);
            assert!(Color::WHITE.contrast(plate_color(&design, true)) >= 7.0, "{theme:?} dark");
            assert!(Color::BLACK.contrast(plate_color(&design, false)) >= 7.0, "{theme:?} light");
        }
    }
}
