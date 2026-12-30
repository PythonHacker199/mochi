//! Whether some app uses the camera or the microphone right now.
//!
//! Windows keeps a list of this for its own privacy page. MOCHI reads that list, and
//! never opens a camera or a microphone itself.

use windows::Win32::Foundation::*;
use windows::Win32::System::ProcessStatus::EnumProcesses;
use windows::Win32::System::Registry::*;
use windows::Win32::System::SystemInformation::{GetSystemTimeAsFileTime, GetTickCount64};
use windows::Win32::System::Threading::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, w};

use crate::media::Bell;

const LIST: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore");

/// The app that uses it, by its name if that is known.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Signs {
    pub camera: Option<String>,
    pub microphone: Option<String>,
}

impl Signs {
    pub fn read() -> Self {
        // In steps of 100 ns, as in the list. What says it began before Windows did was
        // left behind by a PC that lost its power.
        // SAFETY: plain queries.
        let (now, awake) = unsafe { (GetSystemTimeAsFileTime(), GetTickCount64()) };
        let now = u64::from(now.dwHighDateTime) << 32 | u64::from(now.dwLowDateTime);
        let started = now.saturating_sub(awake * 10_000);
        let who = |what: &str| {
            let plain = users(what, started).into_iter().next().map(|name| short(&name));
            plain.or_else(|| {
                let mut classic = users(&format!(r"{what}\NonPackaged"), started);
                if classic.is_empty() {
                    return None;
                }
                // These names are paths, so it can be checked that the app still runs.
                let running = running();
                classic.retain(|name| running.contains(&name.replace('#', "\\").to_lowercase()));
                classic.first().map(|name| short(name))
            })
        };
        Self { camera: who("webcam"), microphone: who("microphone") }
    }
}

/// "C:#Program Files#Chat#chat.exe" and "Microsoft.WindowsCamera_8wekyb3d8bbwe"
fn short(name: &str) -> String {
    let last = name.rsplit('#').next().unwrap_or(name);
    let last = last.strip_suffix(".exe").unwrap_or(last);
    let last = last.split('_').next().unwrap_or(last);
    let last = last.rsplit('.').next().unwrap_or(last);
    let mut letters = last.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

/// The names in one part of the list that have begun and not ended.
fn users(what: &str, started: u64) -> Vec<String> {
    let mut found = Vec::new();
    let mut key = HKEY::default();
    // SAFETY: strings outlive the calls, buffers match the sizes given, and the key is
    // closed once.
    unsafe {
        let mut list = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, LIST, None, KEY_READ, &mut list).is_err() {
            return found;
        }
        let opened = RegOpenKeyExW(list, &HSTRING::from(what), None, KEY_READ, &mut key);
        let _ = RegCloseKey(list);
        if opened.is_err() {
            return found;
        }
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut length = name.len() as u32;
            let read = RegEnumKeyExW(
                key,
                index,
                Some(PWSTR(name.as_mut_ptr())),
                &mut length,
                None,
                None,
                None,
                None,
            );
            if read.is_err() {
                break;
            }
            let part = PCWSTR(name.as_ptr());
            let time = |value: PCWSTR| {
                let (mut time, mut size) = (0u64, size_of::<u64>() as u32);
                let out = Some((&raw mut time).cast());
                RegGetValueW(key, part, value, RRF_RT_REG_QWORD, None, out, Some(&mut size))
                    .is_ok()
                    .then_some(time)
            };
            if time(w!("LastUsedTimeStop")) == Some(0)
                && time(w!("LastUsedTimeStart")).is_some_and(|begun| begun > started)
            {
                found.push(String::from_utf16_lossy(&name[..length as usize]));
            }
        }
        let _ = RegCloseKey(key);
    }
    found
}

/// The paths of the programs that run, in small letters.
fn running() -> Vec<String> {
    let mut ids = vec![0u32; 2048];
    let mut used = 0;
    // SAFETY: the buffer has the size given; each handle is closed once.
    unsafe {
        if EnumProcesses(ids.as_mut_ptr(), size_of_val(&ids[..]) as u32, &mut used).is_err() {
            return Vec::new();
        }
        ids.truncate(used as usize / size_of::<u32>());
        let path = |id: u32| {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
            let mut name = [0u16; 512];
            let mut length = name.len() as u32;
            let text = PWSTR(name.as_mut_ptr());
            let read = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, text, &mut length);
            let _ = CloseHandle(process);
            read.ok()?;
            Some(String::from_utf16_lossy(&name[..length as usize]).to_lowercase())
        };
        ids.into_iter().filter_map(path).collect()
    }
}

/// Rings whenever the list changes. The thread sleeps inside Windows all the time.
pub fn follow(bell: Bell) {
    let work = move || {
        // SAFETY: the key and the event live as long as this thread, which never ends.
        unsafe {
            let mut key = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, LIST, None, KEY_NOTIFY, &mut key).is_err() {
                return;
            }
            let Ok(event) = CreateEventW(None, false, false, None) else { return };
            let what = REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_CHANGE_LAST_SET;
            // Armed again before it rings, so no change falls between two turns.
            while RegNotifyChangeKeyValue(key, true, what, Some(event), true).is_ok() {
                bell.ring();
                WaitForSingleObject(event, INFINITE);
                // Several values change together.
                Sleep(120);
            }
        }
    };
    if let Err(error) = std::thread::Builder::new().name("signs".into()).stack_size(64 << 10).spawn(work) {
        eprintln!("mochi-desktop: the camera and microphone signs stay off: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apps_have_short_names() {
        assert_eq!(short("C:#Program Files#Chat#chat.exe"), "Chat");
        assert_eq!(short("Microsoft.WindowsCamera_8wekyb3d8bbwe"), "WindowsCamera");
        assert_eq!((short(""), short("#"), short("ü.exe")), (String::new(), String::new(), "Ü".into()));
    }

    #[test]
    fn the_list_can_be_read_on_any_pc() {
        let _ = Signs::read();
        assert!(running().iter().any(|path| path.contains("mochi")));
    }
}
