//! Follows the real Windows taskbar and puts a coloured panel behind it.
//!
//! The taskbar belongs to Windows. MOCHI never moves, cuts, hides or covers it,
//! and loads nothing into Explorer. The panel is a window of MOCHI's own that lies
//! behind the taskbar, lets all clicks through and shows as far as the taskbar is
//! see-through. If MOCHI ends in any way, Windows removes it with the program.

use mochi_design::Color;
use mochi_design::prefs::Design;
use mochi_design::tokens::Elevation;
use mochi_paint::{Canvas, Rect};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetWindowRgnBox, RGN_ERROR, SetWindowRgn};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

use crate::backdrop::Behind;
use crate::effects::{Effect, tint};
use crate::layout;

/// Room above the taskbar for the shadow of the panel.
pub const ABOVE: f32 = 14.0;
/// Between the panel and the edges of the taskbar.
const GAP: f32 = 3.0;
const RADIUS: f32 = 15.0;

fn find() -> Option<HWND> {
    // SAFETY: the name is static.
    unsafe { FindWindowW(w!("Shell_TrayWnd"), None).ok() }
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

/// The colour behind the taskbar. Windows draws its signs in white or black,
/// whatever MOCHI's theme is, so this follows Windows and takes only a tint.
fn plate_color(design: &Design, dark: bool) -> Color {
    let color = &design.theme.color;
    let (base, strength) =
        if dark { (Color::rgb(24, 26, 36), 0.16) } else { (Color::rgb(252, 252, 255), 0.22) };
    base.mix(color.accent, strength)
}

/// Draws the panel. `bar` is the taskbar on this canvas.
pub fn draw(
    canvas: &Canvas,
    design: &Design,
    bar: Rect,
    dark: bool,
    effect: Effect,
    behind: Option<&Behind>,
) {
    let plate = plate_color(design, dark);
    let signs = if dark { Color::WHITE } else { Color::BLACK };
    let rect = bar.inset(GAP);
    if effect == Effect::Clear {
        // The signs belong to Windows and cannot change their colour or get a
        // shadow, so even a clear bar takes the little colour they need.
        let sky = behind.map_or((Color::BLACK, Color::WHITE), |b| b.range(rect, true));
        canvas.fill(rect, RADIUS, plate.fade(tint(plate, signs, sky, 0.0, 3.0)));
    } else {
        canvas.shadow(rect, RADIUS, Elevation::Raised, design.theme.color.shadow);
    }
    effect.panel(canvas, behind, rect, RADIUS, plate, signs, 1.0);
    if effect == Effect::Opaque {
        canvas.outline(rect, RADIUS, 1.0, signs.fade(0.14));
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
            assert!(Color::WHITE.contrast(plate_color(&design, true)) >= 7.0, "{theme:?} dark");
            assert!(Color::BLACK.contrast(plate_color(&design, false)) >= 7.0, "{theme:?} light");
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
