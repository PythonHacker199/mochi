//! The windows of other apps, how they lie over a screen, and icons of files.

use mochi_paint::Rect;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IBindCtx, IPersistFile, STGM_READ,
};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Interface, PWSTR, w};

use crate::layout::{self, overlap};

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

/// What the windows on a screen cover.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cover {
    /// A film, game or presentation uses the whole screen.
    pub full: bool,
    /// It lies under the middle of the top edge, where the notch is.
    pub top: bool,
    /// It hides nearly all of the desktop, so widgets can rest.
    pub desktop: bool,
}

/// A window of another app that can be seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Front {
    pub rect: Rect,
    /// It has no title bar, or Windows says that a game or presentation runs in it.
    pub bare: bool,
}

/// How `windows` lie over a `screen`. `strip` is the height of the closed notch, and
/// `top` where it starts.
pub fn cover(windows: &[Front], screen: Rect, top: f32, strip: f32) -> Cover {
    let whole = |r: Rect| {
        r.x <= screen.x && r.y <= screen.y && r.right() >= screen.right() && r.bottom() >= screen.bottom()
    };
    let middle = screen.x + screen.w / 2.0;
    // Windows are listed from front to back. The first one that fills the screen hides the rest.
    let filled = windows.iter().find(|w| whole(w.rect));
    Cover {
        full: filled.is_some_and(|w| w.bare),
        top: windows.iter().any(|w| {
            let r = w.rect;
            r.y < top + strip && r.bottom() > top && r.x < middle && r.right() > middle
        }),
        // The taskbar may still be visible beside it.
        desktop: windows.iter().any(|w| {
            let r = w.rect;
            r.x <= screen.x + 8.0
                && r.y <= screen.y + 8.0
                && r.right() >= screen.right() - 8.0
                && r.bottom() >= screen.bottom() - 90.0
        }),
    }
}

/// Whether a window lies over this place.
pub fn covered(windows: &[Front], place: Rect) -> bool {
    windows.iter().any(|w| overlap(w.rect, place))
}

fn look(hwnd: HWND, front: HWND, busy: bool) -> Option<Front> {
    // SAFETY: plain queries; out pointers are to locals of the sizes given.
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
            return None;
        }
        let extra = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
        // Pointers, overlays and hints lie over a screen without covering it.
        let light = WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0;
        if extra.0 & light != 0 || (hwnd != front && GetWindowTextLengthW(hwnd) == 0) {
            return None;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let (mut cloaked, mut rect) = (0u32, RECT::default());
        // Apps on another desktop, and sleeping ones, are visible but cloaked.
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        let shell = ["Progman", "WorkerW", "Shell_TrayWnd", "XamlExplorerHostIslandWindow"];
        if pid == GetCurrentProcessId() || cloaked != 0 || shell.contains(&class_name(hwnd).as_str()) {
            return None;
        }
        let size = size_of::<RECT>() as u32;
        DwmGetWindowAttribute(hwnd, DWMWA_EXTENDED_FRAME_BOUNDS, (&raw mut rect).cast(), size).ok()?;
        // With a hidden taskbar, a maximised window is as large as a full-screen
        // one. It still has a title bar, though.
        let style = WINDOW_STYLE(GetWindowLongW(hwnd, GWL_STYLE) as u32);
        let bare = !style.contains(WS_CAPTION) || (hwnd == front && busy);
        Some(Front { rect: layout::rect(rect), bare }).filter(|w| w.rect.w > 0.0 && w.rect.h > 0.0)
    }
}

/// The windows of other apps on all screens, from front to back.
pub fn windows() -> Vec<Front> {
    extern "system" fn add(hwnd: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector passed below, alive for the whole call.
        unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(hwnd);
        BOOL(1)
    }
    let mut all: Vec<HWND> = Vec::new();
    // SAFETY: the callback only runs during this call; the other two are plain queries.
    let (front, busy) = unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&raw mut all as isize));
        let busy = SHQueryUserNotificationState().is_ok_and(|state| {
            [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&state)
        });
        (GetForegroundWindow(), busy)
    };
    all.into_iter().filter_map(|hwnd| look(hwnd, front, busy)).collect()
}

/// The name Windows shows for a file, folder or `shell:` place.
pub fn name(source: &str) -> Option<String> {
    // SAFETY: the string outlives the call; Windows gives us the name to free, once.
    let name = unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(source), None::<&IBindCtx>).ok()?;
        let text = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let name = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        name?
    };
    let short = [".lnk", ".exe", ".url"].iter().find_map(|end| name.strip_suffix(end));
    Some(short.unwrap_or(&name).to_owned()).filter(|name| !name.is_empty())
}

/// The program that `source` starts, in small letters. Known for programs and shortcuts to
/// them; apps from the store do not say it.
pub fn program(source: &str) -> Option<String> {
    let lower = source.to_lowercase();
    if lower.ends_with(".exe") {
        return Some(lower);
    }
    if !lower.ends_with(".lnk") {
        return None;
    }
    // SAFETY: COM is ready on this thread; the buffer is as long as it says.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(source), STGM_READ).ok()?;
        let mut path = [0u16; 1024];
        link.GetPath(&mut path, std::ptr::null_mut(), 0).ok()?;
        let end = path.iter().position(|c| *c == 0)?;
        let path = String::from_utf16_lossy(&path[..end]).to_lowercase();
        path.ends_with(".exe").then_some(path)
    }
}

/// The programs that have a window, in small letters.
#[derive(Default)]
pub struct Running {
    programs: Vec<String>,
    /// Processes that were asked before. Their numbers can come again, so this is short.
    known: Vec<(u32, String)>,
}

impl Running {
    pub fn has(&self, program: &str) -> bool {
        self.programs.iter().any(|other| other == program)
    }

    /// Looks again. Returns true if something changed.
    pub fn refresh(&mut self) -> bool {
        extern "system" fn add(hwnd: HWND, list: LPARAM) -> BOOL {
            // SAFETY: plain queries. `list` is the vector passed below.
            unsafe {
                let extra = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
                let tool = extra.contains(WS_EX_TOOLWINDOW) && !extra.contains(WS_EX_APPWINDOW);
                if IsWindowVisible(hwnd).as_bool() && !tool && GetWindowTextLengthW(hwnd) > 0 {
                    let mut pid = 0;
                    GetWindowThreadProcessId(hwnd, Some(&mut pid));
                    let list = &mut *(list.0 as *mut Vec<u32>);
                    if !list.contains(&pid) {
                        list.push(pid);
                    }
                }
            }
            BOOL(1)
        }
        let mut pids: Vec<u32> = Vec::new();
        // SAFETY: the callback only runs during this call.
        let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut pids as isize)) };
        self.known.retain(|(pid, _)| pids.contains(pid));
        for pid in pids {
            if !self.known.iter().any(|(other, _)| *other == pid)
                && let Some(path) = path_of(pid)
            {
                self.known.push((pid, path));
            }
        }
        let mut now: Vec<String> = self.known.iter().map(|(_, path)| path.clone()).collect();
        now.sort();
        now.dedup();
        std::mem::replace(&mut self.programs, now.clone()) != now
    }
}

fn path_of(pid: u32) -> Option<String> {
    // SAFETY: only asks for the name; the handle is closed once.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let read =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        read.ok()?;
        Some(String::from_utf16_lossy(&path[..length as usize]).to_lowercase())
    }
}

/// Its icon, about `size` pixels wide.
pub fn icon(source: &str, size: i32) -> Option<Pixels> {
    image(source, size, SIIGBF_ICONONLY)
}

/// A picture file, or the icon in an icon file.
pub fn picture(file: &str, size: i32) -> Option<Pixels> {
    let icon = file.to_lowercase().ends_with(".ico");
    image(file, size, if icon { SIIGBF_ICONONLY } else { SIIGBF_THUMBNAILONLY })
}

fn image(source: &str, size: i32, how: SIIGBF) -> Option<Pixels> {
    // SAFETY: GDI objects are released on every path; buffers match the sizes given.
    unsafe {
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(source), None::<&IBindCtx>).ok()?;
        let bitmap = item.GetImage(SIZE { cx: size, cy: size }, how).ok()?;
        let mut info = BITMAP::default();
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some((&raw mut info).cast()));
        let (width, height) = (info.bmWidth.max(0) as u32, info.bmHeight.unsigned_abs());
        let mut data = vec![0u8; width as usize * height as usize * 4];
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        let screen = GetDC(None);
        let out = Some(data.as_mut_ptr().cast());
        let rows = GetDIBits(screen, bitmap, 0, height, out, &mut header, DIB_RGB_COLORS);
        ReleaseDC(None, screen);
        let _ = DeleteObject(bitmap.into());
        if rows == 0 || data.is_empty() {
            return None;
        }
        // Very old icons have no transparency and leave alpha at zero.
        if data.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
            data.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
        }
        Some(Pixels { width, height, data })
    }
}

/// Opens it as a double click would. Returns false if Windows could not.
pub fn open(source: &str) -> bool {
    // SAFETY: the strings outlive the call.
    let result =
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(source), None, None, SW_SHOWNORMAL) };
    result.0 as isize > 32
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = Rect { x: 0.0, y: 0.0, w: 1920.0, h: 1200.0 };

    fn at(left: f32, top: f32, right: f32, bottom: f32, bare: bool) -> Front {
        Front { rect: Rect::new(left, top, right - left, bottom - top), bare }
    }

    #[test]
    fn only_real_full_screen_hides_everything() {
        let look = |window: Front| cover(&[window], SCREEN, 0.0, 40.0);
        let (full, big) = (at(0.0, 0.0, 1920.0, 1200.0, true), at(0.0, 0.0, 1920.0, 1200.0, false));
        assert_eq!(look(full), Cover { full: true, top: true, desktop: true });
        assert_eq!(look(big), Cover { full: false, top: true, desktop: true });
        assert_eq!(look(at(0.0, 0.0, 1920.0, 1140.0, false)), look(big));
        assert_eq!(look(at(0.0, 0.0, 900.0, 1200.0, false)), Cover::default(), "left half");
        assert_eq!(look(at(300.0, 10.0, 1400.0, 900.0, false)), Cover { top: true, ..Default::default() });
        assert_eq!(look(at(300.0, 200.0, 1400.0, 900.0, false)), Cover::default());
        assert_eq!(cover(&[], SCREEN, 0.0, 40.0), Cover::default());
        // Something small in front of a film does not end the film, a maximised window does.
        let small = at(800.0, 500.0, 1100.0, 700.0, false);
        assert!(cover(&[small, full], SCREEN, 0.0, 40.0).full);
        assert!(!cover(&[big, full], SCREEN, 0.0, 40.0).full);
    }

    #[test]
    fn a_film_on_one_screen_leaves_the_other_alone() {
        let second = Rect { x: 1920.0, w: 2560.0, h: 1440.0, ..SCREEN };
        let film = at(1920.0, 0.0, 4480.0, 1440.0, true);
        assert_eq!(cover(&[film], SCREEN, 0.0, 40.0), Cover::default());
        assert!(cover(&[film], second, 0.0, 40.0).full);
        assert!(covered(&[film], Rect::new(3000.0, 1300.0, 300.0, 60.0)));
        assert!(!covered(&[film], Rect::new(800.0, 1080.0, 300.0, 60.0)));
    }

    #[test]
    fn known_places_have_a_name_and_an_icon() {
        // SAFETY: first COM call on this thread.
        let _ = unsafe { windows::Win32::System::Com::CoInitialize(None) };
        assert!(name("shell:Downloads").is_some_and(|name| !name.is_empty()));
        let icon = icon("shell:Downloads", 48).expect("has an icon");
        assert_eq!(icon.data.len(), icon.width as usize * icon.height as usize * 4);
        assert_eq!(name(r"C:\no such\thing.lnk"), None);
        assert_eq!(program(r"C:\A\Tool.EXE").as_deref(), Some(r"c:\a\tool.exe"));
        assert_eq!(program(r"C:\no such\thing.lnk"), None);
        assert_eq!(program("shell:Downloads"), None);
        let own = std::env::current_exe().expect("has a path").to_string_lossy().to_lowercase();
        assert_eq!(path_of(std::process::id()), Some(own));
    }
}
