//! The volume of the PC and of single apps.
//!
//! Windows reports changes by itself, so nothing is asked again and again.

use std::path::Path;

use windows::Win32::Foundation::*;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::Threading::*;
use windows::core::{Interface, PCWSTR, PWSTR, Result, implement};

use crate::media::Bell;

/// More than this do not fit into the notch.
pub const MOST: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Volume {
    /// From 0 to 1.
    pub level: f32,
    pub muted: bool,
}

pub struct App {
    pub name: String,
    pub volume: Volume,
    /// One app can play in several places at once.
    controls: Vec<ISimpleAudioVolume>,
}

#[implement(IAudioEndpointVolumeCallback, IMMNotificationClient)]
struct Listener {
    changed: Bell,
    other_device: Bell,
}

impl IAudioEndpointVolumeCallback_Impl for Listener_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        self.changed.ring();
        Ok(())
    }
}

impl IMMNotificationClient_Impl for Listener_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole {
            self.other_device.ring();
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

pub struct Mixer {
    list: Option<IMMDeviceEnumerator>,
    listener: Option<IAudioEndpointVolumeCallback>,
    device: Option<(IMMDevice, IAudioEndpointVolume)>,
    pub apps: Vec<App>,
}

impl Mixer {
    /// `changed` rings for another volume, `other_device` for other speakers.
    pub fn new(changed: Bell, other_device: Bell) -> Self {
        // SAFETY: COM is ready on this thread. The listener only posts messages.
        let list =
            unsafe { CoCreateInstance::<_, IMMDeviceEnumerator>(&MMDeviceEnumerator, None, CLSCTX_ALL).ok() };
        let listener: IAudioEndpointVolumeCallback = Listener { changed, other_device }.into();
        if let (Some(list), Ok(client)) = (&list, listener.cast::<IMMNotificationClient>()) {
            // SAFETY: the list keeps its own reference, and is given the same one in `drop`.
            let _ = unsafe { list.RegisterEndpointNotificationCallback(&client) };
        }
        let mut mixer = Self { list, listener: Some(listener), device: None, apps: Vec::new() };
        mixer.look_again();
        mixer
    }

    /// Follows the speakers or headphones that are in use now.
    pub fn look_again(&mut self) {
        self.let_go();
        // SAFETY: all objects are live; a device that has just gone is an error.
        self.device = self.list.as_ref().and_then(|list| unsafe {
            let device = list.GetDefaultAudioEndpoint(eRender, eConsole).ok()?;
            let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
            if let Some(listener) = &self.listener {
                let _ = volume.RegisterControlChangeNotify(listener);
            }
            Some((device, volume))
        });
    }

    fn let_go(&mut self) {
        self.apps.clear();
        if let (Some((_, volume)), Some(listener)) = (self.device.take(), &self.listener) {
            // SAFETY: registered in `look_again` with the same listener.
            let _ = unsafe { volume.UnregisterControlChangeNotify(listener) };
        }
    }

    /// `None` without speakers.
    pub fn volume(&self) -> Option<Volume> {
        let (_, volume) = self.device.as_ref()?;
        // SAFETY: plain queries.
        unsafe {
            let level = volume.GetMasterVolumeLevelScalar().ok()?;
            Some(Volume { level, muted: volume.GetMute().ok()?.as_bool() })
        }
    }

    pub fn set(&self, level: f32) {
        let Some((_, volume)) = &self.device else { return };
        let level = level.clamp(0.0, 1.0);
        // SAFETY: no context is given, which is allowed.
        unsafe {
            let _ = volume.SetMasterVolumeLevelScalar(level, std::ptr::null());
            // Someone who turns it up wants to hear something.
            if level > 0.0 && volume.GetMute().is_ok_and(|on| on.as_bool()) {
                let _ = volume.SetMute(false, std::ptr::null());
            }
        }
    }

    pub fn toggle_mute(&self) {
        if let (Some((_, control)), Some(now)) = (&self.device, self.volume()) {
            // SAFETY: as in `set`.
            let _ = unsafe { control.SetMute(!now.muted, std::ptr::null()) };
        }
    }

    /// The microphone that calls use.
    fn input(&self) -> Option<IAudioEndpointVolume> {
        // SAFETY: all objects are live; a PC without a microphone gives an error.
        unsafe {
            let device = self.list.as_ref()?.GetDefaultAudioEndpoint(eCapture, eCommunications).ok()?;
            device.Activate(CLSCTX_ALL, None).ok()
        }
    }

    /// Whether the microphone is off. `None` without one.
    pub fn microphone(&self) -> Option<bool> {
        // SAFETY: plain query.
        self.input().and_then(|input| unsafe { input.GetMute() }.ok()).map(|off| off.as_bool())
    }

    pub fn toggle_microphone(&self) {
        if let (Some(input), Some(off)) = (self.input(), self.microphone()) {
            // SAFETY: as in `set`.
            let _ = unsafe { input.SetMute(!off, std::ptr::null()) };
        }
    }

    pub fn set_app(&mut self, index: usize, level: f32) {
        let Some(app) = self.apps.get_mut(index) else { return };
        app.volume = Volume { level: level.clamp(0.0, 1.0), muted: false };
        for control in &app.controls {
            // SAFETY: the app may be gone, which is an error.
            unsafe {
                let _ = control.SetMasterVolume(app.volume.level, std::ptr::null());
                let _ = control.SetMute(false, std::ptr::null());
            }
        }
    }

    /// Looks which apps play or have played something.
    pub fn read_apps(&mut self) {
        self.apps = self.sessions().unwrap_or_default();
    }

    fn sessions(&self) -> Result<Vec<App>> {
        let mut apps: Vec<(bool, App)> = Vec::new();
        let Some((device, _)) = &self.device else { return Ok(Vec::new()) };
        // SAFETY: all objects are live; sessions that end meanwhile are errors and left out.
        unsafe {
            let sessions =
                device.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
            for index in 0..sessions.GetCount()? {
                let Ok(session) = sessions.GetSession(index) else { continue };
                let Ok(facts) = session.cast::<IAudioSessionControl2>() else { continue };
                let state = session.GetState().unwrap_or(AudioSessionStateExpired);
                if state == AudioSessionStateExpired || facts.IsSystemSoundsSession() == S_OK {
                    continue;
                }
                let Some(name) = facts.GetProcessId().ok().and_then(program) else { continue };
                let Ok(control) = session.cast::<ISimpleAudioVolume>() else { continue };
                let playing = state == AudioSessionStateActive;
                if let Some((active, app)) = apps.iter_mut().find(|(_, app)| app.name == name) {
                    *active |= playing;
                    app.controls.push(control);
                    continue;
                }
                let volume = Volume {
                    level: control.GetMasterVolume().unwrap_or(1.0),
                    muted: control.GetMute().is_ok_and(|on| on.as_bool()),
                };
                apps.push((playing, App { name, volume, controls: vec![control] }));
            }
        }
        // What can be heard now comes first.
        apps.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.cmp(&b.1.name)));
        Ok(apps.into_iter().map(|(_, app)| app).take(MOST).collect())
    }
}

impl App {
    /// For pictures.
    pub fn named(name: &str, level: f32) -> Self {
        Self { name: name.into(), volume: Volume { level, muted: false }, controls: Vec::new() }
    }
}

impl Drop for Mixer {
    fn drop(&mut self) {
        self.let_go();
        if let (Some(list), Some(listener)) = (&self.list, &self.listener)
            && let Ok(client) = listener.cast::<IMMNotificationClient>()
        {
            // SAFETY: registered in `new` with the same listener.
            let _ = unsafe { list.UnregisterEndpointNotificationCallback(&client) };
        }
    }
}

/// The name of a program's file, without its ending.
fn program(process: u32) -> Option<String> {
    let mut text = [0u16; 520];
    let mut length = text.len() as u32;
    // SAFETY: the buffer is valid for its length; the handle is closed here.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let read =
            QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(text.as_mut_ptr()), &mut length);
        let _ = CloseHandle(process);
        read.ok()?;
    }
    Some(nice(&String::from_utf16_lossy(&text[..length as usize])))
}

fn nice(path: &str) -> String {
    let name = Path::new(path).file_stem().unwrap_or_default().to_string_lossy();
    let mut letters = name.chars();
    letters.next().map_or_else(String::new, |first| first.to_uppercase().chain(letters).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

    #[test]
    fn programs_get_a_nice_name() {
        assert_eq!(nice(r"C:\Program Files\x\spotify.exe"), "Spotify");
        assert_eq!(nice(""), "");
    }

    #[test]
    fn the_volume_can_be_read_without_changing_it() {
        // SAFETY: first COM call on this thread.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let bell = Bell::new(HWND::default(), 0);
        let mut mixer = Mixer::new(bell, bell);
        // A PC without speakers has no volume, which is fine too.
        if let Some(volume) = mixer.volume() {
            assert!((0.0..=1.0).contains(&volume.level));
            mixer.read_apps();
            assert!(mixer.apps.len() <= MOST && mixer.apps.iter().all(|app| !app.name.is_empty()));
        }
        assert_eq!(mixer.volume(), mixer.volume());
    }
}
