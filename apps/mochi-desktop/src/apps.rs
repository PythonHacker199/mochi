//! Open windows, pinned apps and their icons.

use std::path::Path;

use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_FileDescription};
use windows::Win32::Storage::FileSystem::WIN32_FIND_DATAW;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, Interface, PWSTR, Result, w};

/// How Windows tells apps apart.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Identity {
    /// Lower case path of the program.
    pub exe: String,
    /// The app's own id. Store apps and web apps share a program, but not this.
    pub id: Option<String>,
}

impl Identity {
    pub fn same_app(&self, other: &Self) -> bool {
        match (&self.id, &other.id) {
            (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
            _ => {
                !self.exe.is_empty()
                    && self.exe == other.exe
                    && !self.exe.ends_with("applicationframehost.exe")
            }
        }
    }
}

#[derive(Clone, Debug)]
pub struct OpenWindow {
    pub hwnd: HWND,
    pub identity: Identity,
}

/// An app that can be started. `launch` is a file or a `shell:` name.
#[derive(Clone, Debug)]
pub struct App {
    pub name: String,
    pub launch: String,
    pub identity: Identity,
}

/// Rows of premultiplied BGRA.
pub struct Pixels {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// Reads a string that Windows allocated, and frees it.
fn take(text: PWSTR) -> Option<String> {
    if text.is_null() {
        return None;
    }
    // SAFETY: the API returned a valid string that we own; it is freed once.
    unsafe {
        let value = text.to_string().ok();
        CoTaskMemFree(Some(text.0.cast()));
        value.filter(|v| !v.is_empty())
    }
}

fn app_id(store: &IPropertyStore) -> Option<String> {
    // SAFETY: the store is live.
    let value = unsafe { store.GetValue(&PKEY_AppUserModel_ID) }.ok()?;
    Some(value.to_string()).filter(|id| !id.is_empty())
}

pub fn program(hwnd: HWND) -> String {
    let mut pid = 0;
    let mut path = [0u16; 1024];
    let mut length = path.len() as u32;
    // SAFETY: out pointers are to locals; the handle is closed.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return String::new();
        };
        let read =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        if read.is_err() {
            return String::new();
        }
    }
    String::from_utf16_lossy(&path[..length as usize]).to_lowercase()
}

pub fn identify(hwnd: HWND) -> Identity {
    // SAFETY: any window handle may be passed; a bad one gives an error.
    let store = unsafe { SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd) };
    Identity { exe: program(hwnd), id: store.ok().as_ref().and_then(app_id) }
}

/// True for windows that belong on a taskbar.
fn is_app_window(hwnd: HWND) -> bool {
    // SAFETY: only reads properties of a window; out pointers are to locals.
    unsafe {
        let style = WINDOW_EX_STYLE(GetWindowLongW(hwnd, GWL_EXSTYLE) as u32);
        let forced = style.contains(WS_EX_APPWINDOW);
        let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        IsWindowVisible(hwnd).as_bool()
            && cloaked == 0
            && (forced || (!owned && !style.contains(WS_EX_TOOLWINDOW) && !style.contains(WS_EX_NOACTIVATE)))
            && GetWindowTextLengthW(hwnd) > 0
            && pid != GetCurrentProcessId()
            && class_name(hwnd) != "Progman"
    }
}

pub fn class_name(hwnd: HWND) -> String {
    let mut name = [0u16; 128];
    // SAFETY: the buffer is valid for its length.
    let length = unsafe { GetClassNameW(hwnd, &mut name) };
    String::from_utf16_lossy(&name[..length.max(0) as usize])
}

pub fn title(hwnd: HWND) -> String {
    let mut text = [0u16; 256];
    // SAFETY: the buffer is valid for its length.
    let length = unsafe { GetWindowTextW(hwnd, &mut text) };
    String::from_utf16_lossy(&text[..length.max(0) as usize])
}

/// Every app window, front to back.
pub fn open_windows() -> Vec<OpenWindow> {
    extern "system" fn add(hwnd: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector passed below, alive for the whole call.
        let list = unsafe { &mut *(list.0 as *mut Vec<HWND>) };
        list.push(hwnd);
        BOOL(1)
    }
    let mut handles: Vec<HWND> = Vec::new();
    // SAFETY: the callback only runs during this call.
    let _ = unsafe { EnumWindows(Some(add), LPARAM(&raw mut handles as isize)) };
    handles
        .into_iter()
        .filter(|hwnd| is_app_window(*hwnd))
        .map(|hwnd| OpenWindow { hwnd, identity: identify(hwnd) })
        .collect()
}

/// The window in front, if it is an app and not the desktop or MOCHI.
pub fn front_window() -> Option<HWND> {
    // SAFETY: plain query.
    let hwnd = unsafe { GetForegroundWindow() };
    (!hwnd.is_invalid() && is_app_window(hwnd)).then_some(hwnd)
}

pub fn is_ours(hwnd: HWND) -> bool {
    let mut pid = 0;
    // SAFETY: the out pointer is to a local.
    unsafe {
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}

/// Where a window is on screen, without its invisible resize border. Pixels.
pub fn bounds(hwnd: HWND) -> Option<RECT> {
    let mut rect = RECT::default();
    // SAFETY: the out pointer matches the size given.
    unsafe {
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS,
            (&raw mut rect).cast(),
            size_of::<RECT>() as u32,
        )
    }
    .ok()
    .map(|()| rect)
}

/// A friendly name for a running program.
pub fn name_of(identity: &Identity) -> String {
    let shell_name = identity.id.as_ref().and_then(|id| display_name(&format!(r"shell:AppsFolder\{id}")));
    shell_name.or_else(|| description(&identity.exe)).unwrap_or_else(|| {
        Path::new(&identity.exe).file_stem().map_or_else(String::new, |s| s.to_string_lossy().into_owned())
    })
}

fn display_name(source: &str) -> Option<String> {
    // SAFETY: the string outlives the call.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(source), None::<&IBindCtx>).ok()?;
        take(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?)
    }
}

fn description(exe: &str) -> Option<String> {
    // SAFETY: the string outlives the call.
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&HSTRING::from(exe), None::<&IBindCtx>).ok()?;
        take(item.GetString(&PKEY_FileDescription).ok()?)
    }
}

/// The app behind a window, in a form that can be started again.
pub fn app_of(identity: &Identity) -> App {
    let name = name_of(identity);
    let store_app = identity.id.as_ref().map(|id| format!(r"shell:AppsFolder\{id}"));
    let launch =
        store_app.filter(|source| display_name(source).is_some()).unwrap_or_else(|| identity.exe.clone());
    App { name, launch, identity: identity.clone() }
}

/// The app a saved dock entry stands for. `None` if it is no longer installed.
pub fn app_from(launch: &str) -> Option<App> {
    let name = display_name(launch)?;
    let name = name.strip_suffix(".lnk").or_else(|| name.strip_suffix(".exe")).unwrap_or(&name).to_owned();
    let identity = if let Some(id) = launch.strip_prefix(r"shell:AppsFolder\") {
        Identity { id: Some(id.to_owned()), ..Default::default() }
    } else if launch.to_lowercase().ends_with(".lnk") {
        read_link(launch).unwrap_or_default()
    } else {
        Identity { exe: launch.to_lowercase(), id: None }
    };
    let name =
        if launch.to_lowercase().ends_with(".exe") { description(launch).unwrap_or(name) } else { name };
    Some(App { name, launch: launch.to_owned(), identity })
}

fn read_link(file: &str) -> Result<Identity> {
    let mut path = [0u16; 1024];
    // SAFETY: COM is initialised on this thread; buffers outlive the calls.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?;
        link.cast::<IPersistFile>()?.Load(&HSTRING::from(file), STGM_READ)?;
        let mut data = WIN32_FIND_DATAW::default();
        let _ = link.GetPath(&mut path, &mut data, 0);
        let end = path.iter().position(|c| *c == 0).unwrap_or(0);
        let id = link.cast::<IPropertyStore>().ok().as_ref().and_then(app_id);
        Ok(Identity { exe: String::from_utf16_lossy(&path[..end]).to_lowercase(), id })
    }
}

/// What is pinned to the Windows taskbar, as a first set of dock apps.
pub fn taskbar_pins() -> Vec<String> {
    let folder = Path::new(&std::env::var_os("APPDATA").unwrap_or_default())
        .join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let mut pins: Vec<String> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    // File Explorer leads, as Finder does on a Mac.
    pins.sort_by_key(|pin| (!pin.ends_with("File Explorer.lnk"), pin.to_lowercase()));
    pins
}

/// The icon of a file or `shell:` name, about `size` pixels wide.
pub fn icon(source: &str, size: i32) -> Option<Pixels> {
    // SAFETY: GDI handles are released on every path; buffers match the sizes given.
    unsafe {
        let item: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(source), None::<&IBindCtx>).ok()?;
        let bitmap = item.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY).ok()?;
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
        let rows =
            GetDIBits(screen, bitmap, 0, height, Some(data.as_mut_ptr().cast()), &mut header, DIB_RGB_COLORS);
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

pub fn launch(source: &str) {
    // SAFETY: the strings outlive the call.
    let result =
        unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(source), None, None, SW_SHOWNORMAL) };
    if result.0 as isize <= 32 {
        eprintln!("mochi-desktop: Windows could not open {source}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity(exe: &str, id: Option<&str>) -> Identity {
        Identity { exe: exe.into(), id: id.map(Into::into) }
    }

    #[test]
    fn web_apps_are_not_mistaken_for_their_browser() {
        let browser = identity(r"c:\chrome.exe", Some("Chrome"));
        assert!(browser.same_app(&identity("", Some("chrome"))));
        assert!(browser.same_app(&identity(r"c:\chrome.exe", None)));
        assert!(!browser.same_app(&identity(r"c:\chrome.exe", Some("Chrome._crx_music"))));
        let host = r"c:\windows\system32\applicationframehost.exe";
        assert!(!identity(host, None).same_app(&identity(host, None)));
        assert!(!identity("", None).same_app(&identity("", None)));
    }
}
