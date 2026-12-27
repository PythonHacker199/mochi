//! The settings of Windows itself that concern the taskbar.
//!
//! These are the same switches as in the Windows settings app. MOCHI changes one
//! only when somebody clicks it, remembers what it was before, and can put
//! everything back.

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::*;
use windows::Win32::System::Registry::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, w};

const LOOKS: &str = r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const TASKBAR: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
/// The first version of Windows 11.
const WINDOWS_11: u32 = 22000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Switch {
    /// The transparency effects of Windows.
    Transparent,
    /// Taskbar and Start menu in dark.
    Dark,
    /// The accent colour of Windows on both.
    Accent,
    /// The buttons in the middle.
    Centred,
    /// The taskbar hides until it is needed.
    Hides,
}

impl Switch {
    pub const ALL: [Self; 5] = [Self::Transparent, Self::Dark, Self::Accent, Self::Centred, Self::Hides];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Transparent => "Transparency effects",
            Self::Dark => "Dark taskbar and Start",
            Self::Accent => "Accent colour on taskbar",
            Self::Centred => "Buttons in the middle",
            Self::Hides => "Hide automatically",
        }
    }

    /// Where Windows keeps it, what it means if it is missing, and whether 1 is "on".
    const fn value(self) -> Option<(&'static str, &'static str, u32, bool)> {
        match self {
            Self::Transparent => Some((LOOKS, "EnableTransparency", 1, true)),
            Self::Dark => Some((LOOKS, "SystemUsesLightTheme", 1, false)),
            Self::Accent => Some((LOOKS, "ColorPrevalence", 0, true)),
            Self::Centred => Some((TASKBAR, "TaskbarAl", 1, true)),
            // Windows has a function for this one.
            Self::Hides => None,
        }
    }
}

/// How the switches are now. `None` for those this version of Windows does not have.
pub type Switches = [Option<bool>; Switch::ALL.len()];

/// A switch that MOCHI changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Changed {
    pub switch: Switch,
    /// Missing if Windows had no value.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub before: Option<u32>,
    pub now: u32,
}

/// Reads and writes the raw values, so tests need no real ones.
trait Store {
    fn read(&self, switch: Switch) -> Option<u32>;
    /// `None` takes the value away.
    fn write(&mut self, switch: Switch, value: Option<u32>) -> bool;
}

fn is_on(switch: Switch, raw: Option<u32>) -> bool {
    match switch.value() {
        Some((_, _, missing, one_is_on)) => (raw.unwrap_or(missing) != 0) == one_is_on,
        None => raw.is_some_and(|state| state != 0),
    }
}

fn set(store: &mut impl Store, list: &mut Vec<Changed>, switch: Switch, on: bool) -> bool {
    let before = store.read(switch);
    let now = u32::from(on == switch.value().is_none_or(|(_, _, _, one_is_on)| one_is_on));
    if is_on(switch, before) == on {
        return true;
    }
    if !store.write(switch, Some(now)) {
        return false;
    }
    match list.iter_mut().find(|changed| changed.switch == switch) {
        // The first value stays: that is what the person had.
        Some(changed) => changed.now = now,
        None => list.push(Changed { switch, before, now }),
    }
    true
}

/// Puts everything back. What the person changed in Windows since then stays.
fn restore_in(store: &mut impl Store, list: &mut Vec<Changed>) -> bool {
    list.retain(|changed| {
        store.read(changed.switch) == Some(changed.now) && !store.write(changed.switch, changed.before)
    });
    list.is_empty()
}

struct Windows;

impl Store for Windows {
    fn read(&self, switch: Switch) -> Option<u32> {
        match switch.value() {
            Some((key, name, ..)) => read(key, name),
            None => Some(bar_state(ABM_GETSTATE, 0) & ABS_AUTOHIDE),
        }
    }

    fn write(&mut self, switch: Switch, value: Option<u32>) -> bool {
        match switch.value() {
            Some((key, name, ..)) => write(key, name, value),
            None => {
                let others = bar_state(ABM_GETSTATE, 0) & !ABS_AUTOHIDE;
                bar_state(ABM_SETSTATE, others | value.unwrap_or(0));
                self.read(switch) == Some(value.unwrap_or(0))
            }
        }
    }
}

fn bar_state(message: u32, state: u32) -> u32 {
    let mut data = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        lParam: LPARAM(state as isize),
        ..Default::default()
    };
    // SAFETY: the name is static; `data` is valid and has its size filled in.
    unsafe {
        data.hWnd = FindWindowW(w!("Shell_TrayWnd"), None).unwrap_or_default();
        SHAppBarMessage(message, &mut data) as u32
    }
}

fn read(key: &str, name: &str) -> Option<u32> {
    let (mut value, mut size) = (0u32, 4u32);
    let out = Some((&raw mut value).cast());
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    // SAFETY: the strings outlive the call; the out pointers are to locals and the size is given.
    let read =
        unsafe { RegGetValueW(HKEY_CURRENT_USER, &key, &name, RRF_RT_REG_DWORD, None, out, Some(&mut size)) };
    read.is_ok().then_some(value)
}

fn write(key: &str, name: &str, value: Option<u32>) -> bool {
    let (key, name) = (HSTRING::from(key), HSTRING::from(name));
    // SAFETY: the strings and the value outlive the calls; the size is that of the value.
    let done = unsafe {
        match &value {
            Some(value) => {
                let data = Some(std::ptr::from_ref(value).cast());
                RegSetKeyValueW(HKEY_CURRENT_USER, &key, &name, REG_DWORD.0, data, 4)
            }
            None => RegDeleteKeyValueW(HKEY_CURRENT_USER, &key, &name),
        }
    };
    if done.is_err() {
        eprintln!("mochi-desktop: Windows did not take the new value of {name:?}");
    }
    done.is_ok()
}

/// Tells all programs that the colours changed. Some answer slowly, so not here.
fn announce() {
    std::thread::spawn(|| {
        let what = w!("ImmersiveColorSet");
        // SAFETY: the string is static.
        unsafe {
            let l = LPARAM(what.as_ptr() as isize);
            SendMessageTimeoutW(HWND_BROADCAST, WM_SETTINGCHANGE, WPARAM(0), l, SMTO_ABORTIFHUNG, 200, None);
        }
    });
}

/// The version of Windows, as the number behind "OS build".
fn build() -> u32 {
    let mut text = [0u16; 16];
    let mut size = size_of_val(&text) as u32;
    let key = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let out = Some(text.as_mut_ptr().cast());
    // SAFETY: the buffer is as large as the size says.
    let read = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key,
            w!("CurrentBuildNumber"),
            RRF_RT_REG_SZ,
            None,
            out,
            Some(&mut size),
        )
    };
    let end = text.iter().position(|c| *c == 0).unwrap_or(0);
    if read.is_ok() { String::from_utf16_lossy(&text[..end]).parse().unwrap_or(0) } else { 0 }
}

/// Whether the panel behind the taskbar and the place of the buttons are known here.
pub fn is_windows_11() -> bool {
    build() >= WINDOWS_11
}

pub fn switches() -> Switches {
    let new = is_windows_11();
    Switch::ALL.map(|switch| (new || switch != Switch::Centred).then(|| is_on(switch, Windows.read(switch))))
}

/// Turns a switch over. Returns false if Windows did not take it.
pub fn toggle(list: &mut Vec<Changed>, switch: Switch) -> bool {
    let on = is_on(switch, Windows.read(switch));
    let done = set(&mut Windows, list, switch, !on);
    announce();
    done
}

/// Puts all switches back that MOCHI changed.
pub fn restore(list: &mut Vec<Changed>) -> bool {
    let any = !list.is_empty();
    let done = restore_in(&mut Windows, list);
    if any {
        announce();
    }
    done
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Debug, Default, PartialEq)]
    struct Fake(Vec<(Switch, u32)>, bool);

    impl Store for Fake {
        fn read(&self, switch: Switch) -> Option<u32> {
            self.0.iter().find(|(which, _)| *which == switch).map(|(_, value)| *value)
        }

        fn write(&mut self, switch: Switch, value: Option<u32>) -> bool {
            if self.1 {
                return false;
            }
            self.0.retain(|(which, _)| *which != switch);
            self.0.extend(value.map(|value| (switch, value)));
            true
        }
    }

    #[test]
    fn everything_goes_back_to_what_it_was_even_values_that_were_missing() {
        let mut store = Fake(vec![(Switch::Dark, 0), (Switch::Transparent, 1), (Switch::Hides, 1)], false);
        let (start, mut list) = (store.clone(), Vec::new());
        for round in 0..3 {
            for switch in Switch::ALL {
                let on = is_on(switch, store.read(switch));
                assert!(set(&mut store, &mut list, switch, !on));
                assert_eq!(is_on(switch, store.read(switch)), !on, "{switch:?} in round {round}");
            }
        }
        assert_eq!(list.len(), Switch::ALL.len(), "each is remembered once");
        assert!(restore_in(&mut store, &mut list) && list.is_empty());
        for switch in Switch::ALL {
            assert_eq!(store.read(switch), start.read(switch), "{switch:?}");
        }
    }

    #[test]
    fn what_the_person_changed_in_windows_since_then_stays() {
        let mut store = Fake(vec![(Switch::Centred, 1)], false);
        let mut list = Vec::new();
        assert!(set(&mut store, &mut list, Switch::Centred, false));
        store.write(Switch::Centred, Some(1));
        assert!(restore_in(&mut store, &mut list));
        assert_eq!(store.read(Switch::Centred), Some(1));
    }

    #[test]
    fn a_refused_change_is_not_remembered_and_a_refused_return_is_not_forgotten() {
        let (mut store, mut list) = (Fake(Vec::new(), true), Vec::new());
        assert!(!set(&mut store, &mut list, Switch::Accent, true) && list.is_empty());
        store.1 = false;
        assert!(set(&mut store, &mut list, Switch::Accent, true));
        store.1 = true;
        assert!(!restore_in(&mut store, &mut list) && list.len() == 1);
    }

    #[test]
    fn the_real_registry_takes_and_forgets_a_value() {
        let key = format!(r"Software\MOCHI test {}", std::process::id());
        assert_eq!(read(&key, "Probe"), None);
        assert!(write(&key, "Probe", Some(7)));
        assert_eq!(read(&key, "Probe"), Some(7));
        assert!(write(&key, "Probe", None));
        assert_eq!(read(&key, "Probe"), None);
        // SAFETY: the key was made above and is empty.
        assert!(unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, &HSTRING::from(key)) }.is_ok());
    }
}
