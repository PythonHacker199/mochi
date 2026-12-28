//! Follows the real Windows taskbar and puts a coloured panel behind it.
//!
//! The taskbar belongs to Windows. MOCHI never moves, cuts, hides or covers it,
//! and loads nothing into Explorer. The panel is a window of MOCHI's own that lies
//! behind the taskbar, lets all clicks through and shows as far as the taskbar is
//! see-through. If MOCHI ends in any way, Windows removes it with the program.

use mochi_design::Color;
use mochi_design::prefs::Design;
use mochi_paint::{Canvas, Rect};
use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetWindowRgnBox, RGN_ERROR, SetWindowRgn};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

use crate::backdrop::Behind;
use crate::effects::tint;
use crate::layout;

options!(
    /// How the panel behind the taskbar looks.
    BarLook {
        /// The colour of MOCHI's theme.
        #[default]
        Theme = "Theme",
        Clear = "Clear",
        Tint = "Subtle tint",
        Acrylic = "Acrylic",
        Dark = "Dark",
        Light = "Light",
        Mono = "One colour",
    }
);

options!(
    /// The colour of a tint.
    BarColor {
        /// The accent of MOCHI's theme.
        #[default]
        Theme = "Theme",
        Rose = "Rose",
        Amber = "Amber",
        Moss = "Moss",
        Sea = "Sea",
        Sky = "Sky",
        Plum = "Plum",
        Stone = "Stone",
    }
);

/// How solid the panel can be, in percent. 0 leaves it to the look.
pub const SOLID: [(u8, &str); 5] =
    [(0, "As the look"), (25, "Mostly clear"), (50, "Half"), (75, "A little"), (100, "Solid")];

impl BarLook {
    /// Whether the chosen colour can be seen in it.
    pub const fn has_color(self) -> bool {
        matches!(self, Self::Theme | Self::Tint | Self::Acrylic)
    }

    pub const fn sees_through(self) -> bool {
        !matches!(self, Self::Theme | Self::Clear | Self::Mono)
    }

    pub const fn needs_wallpaper(self) -> bool {
        matches!(self, Self::Clear | Self::Tint | Self::Acrylic | Self::Dark | Self::Light)
    }
}

impl BarColor {
    fn color(self, design: &Design) -> Color {
        match self {
            Self::Theme => design.theme.color.accent,
            Self::Rose => Color::rgb(214, 96, 122),
            Self::Amber => Color::rgb(222, 158, 66),
            Self::Moss => Color::rgb(112, 146, 88),
            Self::Sea => Color::rgb(58, 146, 146),
            Self::Sky => Color::rgb(82, 138, 206),
            Self::Plum => Color::rgb(136, 100, 178),
            Self::Stone => Color::rgb(140, 140, 146),
        }
    }
}

/// What the person chose for the panel.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Style {
    pub look: BarLook,
    pub color: BarColor,
    /// In percent, or 0.
    pub solid: u8,
}

fn find() -> Option<HWND> {
    // SAFETY: the name is static.
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok() }
}

/// The taskbar on a screen. Other windows can be put behind it, and it stays what it is.
pub fn on(screen: &crate::layout::Screen) -> Option<HWND> {
    if screen.main {
        return find();
    }
    let mut last = None;
    // SAFETY: plain searches and queries; the out pointer is to a local.
    unsafe {
        while let Ok(bar) = FindWindowExW(None, last, w!("Shell_SecondaryTrayWnd"), None) {
            let mut place = RECT::default();
            if GetWindowRect(bar, &mut place).is_ok()
                && screen.whole.contains(
                    (place.left + place.right) as f32 / 2.0,
                    (place.top + place.bottom) as f32 / 2.0,
                )
            {
                return Some(bar);
            }
            last = Some(bar);
        }
    }
    None
}

/// MOCHI 0.2 to 0.4 cut the taskbar into panels. If one of them was ended by
/// force, the taskbar is still cut. This makes it whole again, and does nothing
/// to a taskbar that is whole.
pub fn heal() {
    let Some(hwnd) = find() else { return };
    let mut cut = RECT::default();
    // SAFETY: the out pointer is to a local; no region means the whole window.
    unsafe {
        if GetWindowRgnBox(hwnd, &mut cut) != RGN_ERROR {
            SetWindowRgn(hwnd, None, true);
        }
    }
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

/// Where the main taskbar is.
#[derive(Default)]
pub struct Taskbar {
    hwnd: Option<HWND>,
    pub rect: RECT,
    /// It is on the screen now, not hidden at the edge.
    pub shown: bool,
}

impl Taskbar {
    pub fn hwnd(&self) -> Option<HWND> {
        self.hwnd
    }

    /// Explorer can restart, and then there is a new taskbar.
    pub fn look_again(&mut self) -> Option<HWND> {
        self.hwnd = find();
        self.hwnd
    }

    /// Reads its place. Returns true when that changed.
    pub fn follow(&mut self, screen: Rect, scale: f32) -> bool {
        let mut rect = RECT::default();
        // SAFETY: plain queries; the out pointer is to a local.
        let visible = self.hwnd.is_some_and(|hwnd| unsafe {
            IsWindowVisible(hwnd).as_bool() && GetWindowRect(hwnd, &mut rect).is_ok()
        });
        let seen = layout::rect(rect).intersect(screen);
        // A hidden taskbar leaves a thin line.
        let shown = visible && seen.w.min(seen.h) > 6.0 * scale;
        let changed = (self.rect, self.shown) != (rect, shown);
        (self.rect, self.shown) = (rect, shown);
        changed
    }
}

/// The colour of the panel, and how much of it a look wants at least. Windows draws its
/// signs in white or black, whatever MOCHI's theme is. So the panel is always on the other
/// side: "Light" under white signs is only as light as they allow.
fn plate(design: &Design, dark: bool, style: Style) -> (Color, f32) {
    let night = Color::rgb(24, 26, 36);
    let day = Color::rgb(252, 252, 255);
    let base = if dark { night } else { day };
    let color = style.color.color(design);
    let (color, solid) = match style.look {
        BarLook::Theme => (base.mix(color, if dark { 0.16 } else { 0.22 }), 1.0),
        BarLook::Clear => (base, 0.0),
        BarLook::Tint => (base.mix(color, if dark { 0.34 } else { 0.30 }), 0.34),
        BarLook::Acrylic => (base.mix(color, if dark { 0.16 } else { 0.22 }), 0.52),
        BarLook::Dark => (if dark { Color::rgb(10, 11, 16) } else { Color::rgb(176, 178, 186) }, 0.62),
        BarLook::Light => (if dark { Color::rgb(78, 82, 98) } else { Color::WHITE }, 0.62),
        BarLook::Mono => (if dark { Color::rgb(20, 20, 22) } else { Color::rgb(244, 244, 246) }, 1.0),
    };
    let solid =
        if style.solid > 0 && style.look.sees_through() { f32::from(style.solid) / 100.0 } else { solid };
    (color, solid)
}

/// Draws the panel. `bar` is the taskbar on this canvas.
pub fn draw(canvas: &Canvas, design: &Design, bar: Rect, dark: bool, style: Style, behind: Option<&Behind>) {
    let (plate, solid) = plate(design, dark, style);
    let signs = if dark { Color::WHITE } else { Color::BLACK };
    // From edge to edge, like the taskbar itself: a panel in a panel is one too many.
    let sky = behind.map_or((Color::BLACK, Color::WHITE), |b| b.range(bar, true));
    // The signs belong to Windows and cannot get a shadow, so there is always as much
    // colour as they need.
    let least = if style.look == BarLook::Clear { 3.0 } else { 4.5 };
    let needed = tint(plate, signs, sky, solid, least).max(solid);
    if style.look == BarLook::Acrylic
        && let Some(behind) = behind
    {
        canvas.part(behind.deep, behind.whole, bar, 0.0, 1.0);
    }
    canvas.fill(bar, 0.0, plate.fade(needed.min(1.0)));
    let line = Rect { h: 1.0, ..bar };
    if style.look != BarLook::Clear {
        canvas.fill(line, 0.0, signs.fade(0.14));
    }
}

#[cfg(test)]
mod tests {
    use mochi_design::{Preferences, ThemeId};

    use super::*;

    #[test]
    fn taskbar_signs_stay_readable_in_every_theme() {
        for theme in ThemeId::ALL {
            let design = Preferences { theme, ..Default::default() }.resolve(true);
            for (look, color) in BarLook::ALL.iter().flat_map(|l| BarColor::ALL.iter().map(move |c| (*l, *c)))
            {
                let style = Style { look, color, solid: 0 };
                let (night, day) = (plate(&design, true, style).0, plate(&design, false, style).0);
                assert!(Color::WHITE.contrast(night) >= 6.0, "{theme:?} {style:?} dark");
                assert!(Color::BLACK.contrast(day) >= 6.0, "{theme:?} {style:?} light");
            }
        }
    }

    /// The promise of this module, checked in the source of the whole program.
    #[test]
    fn nothing_in_mochi_changes_the_window_of_the_taskbar() {
        fn sources(folder: &std::path::Path, out: &mut Vec<(String, String)>) {
            for entry in std::fs::read_dir(folder).expect("reads").flatten() {
                let path = entry.path();
                if path.is_dir() {
                    sources(&path, out);
                } else {
                    let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    out.push((name, std::fs::read_to_string(&path).expect("reads")));
                }
            }
        }
        let mut all = Vec::new();
        sources(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        let words = |parts: [&str; 2]| parts.concat();
        for (name, text) in all {
            for word in [
                words(["SetWindows", "HookEx"]),
                words(["WriteProcess", "Memory"]),
                words(["CreateRemote", "Thread"]),
                words(["Terminate", "Process"]),
                words(["WINEVENT_IN", "CONTEXT"]),
                words(["SetWindowComposition", "Attribute"]),
            ] {
                assert!(!text.contains(&word), "{name} uses {word}");
            }
            let regions = text.matches(&words(["SetWindow", "Rgn("])).count();
            let allowed = match name.as_str() {
                // Making an old cut whole again.
                "taskbar.rs" => 1,
                // The shape of MOCHI's own notch and dock.
                "shell.rs" | "dock.rs" => 1,
                _ => 0,
            };
            assert!(regions <= allowed, "{name} shapes {regions} windows");
        }
    }
}
