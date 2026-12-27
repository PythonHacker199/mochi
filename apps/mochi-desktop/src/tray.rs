//! The small icon near the clock. Windows puts new ones among the hidden icons.

use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

fn data(owner: HWND) -> NOTIFYICONDATAW {
    NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: owner, uID: 1, ..Default::default() }
}

/// Adds the icon. `owner` gets `message` when it is used.
pub fn add(owner: HWND, message: u32) -> bool {
    let mut icon = data(owner);
    icon.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP;
    icon.uCallbackMessage = message;
    for (to, from) in icon.szTip.iter_mut().zip("MOCHI".encode_utf16()) {
        *to = from;
    }
    icon.Anonymous.uVersion = NOTIFYICON_VERSION_4;
    // SAFETY: icon 2 is built into this program; `icon` is valid for each call.
    unsafe {
        let instance = GetModuleHandleW(None).map(HINSTANCE::from).ok();
        let (width, height) = (GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON));
        let picture = LoadImageW(
            instance,
            PCWSTR(std::ptr::without_provenance(2)),
            IMAGE_ICON,
            width,
            height,
            LR_SHARED,
        );
        icon.hIcon = picture.map(|p| HICON(p.0)).unwrap_or_default();
        Shell_NotifyIconW(NIM_ADD, &icon).as_bool() && Shell_NotifyIconW(NIM_SETVERSION, &icon).as_bool()
    }
}

/// Shows a short message of Windows beside the icon. Silent, and not while the
/// person wants to be left alone.
pub fn say(owner: HWND, title: &str, text: &str) {
    let mut icon = data(owner);
    icon.uFlags = NIF_INFO;
    icon.dwInfoFlags = NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
    let fill = |to: &mut [u16], from: &str| {
        // The last place stays empty, because Windows looks for a closing zero.
        let room = to.len() - 1;
        to[..room].iter_mut().zip(from.encode_utf16()).for_each(|(to, from)| *to = from);
    };
    // Packed fields cannot be borrowed on every system, so they are filled apart.
    let (mut head, mut body) = ([0u16; 64], [0u16; 256]);
    fill(&mut head, title);
    fill(&mut body, text);
    (icon.szInfoTitle, icon.szInfo) = (head, body);
    // SAFETY: `icon` is valid for the call.
    let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &icon) };
}

pub fn remove(owner: HWND) {
    // SAFETY: removing an icon that is not there only fails.
    let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data(owner)) };
}

/// If the message asks for the menu, the place to show it.
pub fn asks_for_menu(w: WPARAM, l: LPARAM) -> Option<POINT> {
    let event = (l.0 & 0xffff) as u32;
    let at = POINT { x: i32::from(w.0 as i16), y: i32::from((w.0 >> 16) as i16) };
    [WM_CONTEXTMENU, NIN_SELECT, NIN_SELECT | NINF_KEY].contains(&event).then_some(at)
}

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("MOCHI");

/// Whether MOCHI is in the person's own list of start-up apps.
pub fn starts_with_windows() -> bool {
    // SAFETY: only asks whether the value is there.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, None, None) }.is_ok()
}

pub fn set_start_with_windows(on: bool) {
    let Ok(program) = std::env::current_exe() else { return };
    let line = HSTRING::from(format!("\"{}\"", program.display()));
    // SAFETY: the string has a closing zero, which the size includes.
    let done = unsafe {
        if on {
            let size = (line.len() + 1) * 2;
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(line.as_ptr().cast()), size as u32)
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME)
        }
    };
    if let Err(error) = done.ok() {
        eprintln!("mochi-desktop: the start-up list was not changed: {error}");
    }
}
