//! The window in front, and how it lies over the screen.

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Rows of premultiplied BGRA.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

pub fn class_name(hwnd: HWND) -> String {
    let mut name = [0u16; 128];
    // SAFETY: the buffer is valid for its length.
    let length = unsafe { GetClassNameW(hwnd, &mut name) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

/// What the window in front covers.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cover {
    /// A film, game or presentation uses the whole screen.
    pub full: bool,
    /// It lies under the middle of the top edge, where the notch is.
    pub top: bool,
    /// It hides nearly all of the desktop, so widgets can rest.
    pub desktop: bool,
}

impl Cover {
    fn of(r: RECT, (width, height): (i32, i32), strip: i32, bare: bool) -> Self {
        let whole = r.left <= 0 && r.top <= 0 && r.right >= width && r.bottom >= height;
        let top = r.top < strip && r.left < width / 2 && r.right > width / 2;
        // The taskbar may still be visible below it.
        let desktop = r.left <= 8 && r.top <= 8 && r.right >= width - 8 && r.bottom >= height - 90;
        Self { full: whole && bare, top, desktop }
    }
}

/// `None` while one of our own windows is in front: then nothing changed.
pub fn cover(screen: (i32, i32), strip: i32) -> Option<Cover> {
    // SAFETY: plain queries; out pointers are to locals of the sizes given.
    unsafe {
        let hwnd = GetForegroundWindow();
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if pid == GetCurrentProcessId() {
            return None;
        }
        let shell = ["Progman", "WorkerW", "Shell_TrayWnd", "XamlExplorerHostIslandWindow"];
        if hwnd.is_invalid()
            || !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || shell.contains(&class_name(hwnd).as_str())
        {
            return Some(Cover::default());
        }
        let mut rect = RECT::default();
        let size = size_of::<RECT>() as u32;
        if DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut rect).cast(), size).is_err() {
            return Some(Cover::default());
        }
        // With a hidden taskbar, a maximised window is as large as a full-screen
        // one. It still has a title bar, though.
        let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
        let busy = SHQueryUserNotificationState().is_ok_and(|state| {
            [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&state)
        });
        Some(Cover::of(rect, screen, strip, !style.contains(WS_CAPTION) || busy))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_real_full_screen_hides_everything() {
        let look = |left, top, right, bottom, bare| {
            Cover::of(RECT { left, top, right, bottom }, (1920, 1200), 40, bare)
        };
        assert_eq!(look(0, 0, 1920, 1200, true), Cover { full: true, top: true, desktop: true });
        assert_eq!(look(0, 0, 1920, 1200, false), Cover { full: false, top: true, desktop: true });
        assert_eq!(look(0, 0, 1920, 1140, false), Cover { full: false, top: true, desktop: true });
        assert_eq!(look(0, 0, 900, 1200, false), Cover::default(), "left half");
        assert_eq!(look(300, 10, 1400, 900, false), Cover { top: true, ..Default::default() });
        assert_eq!(look(300, 200, 1400, 900, false), Cover::default());
    }
}
