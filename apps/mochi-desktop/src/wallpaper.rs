//! A moving picture behind the desktop icons.
//!
//! Windows keeps the icons in one window and the normal wallpaper in another
//! one behind it. MOCHI puts its own window between the two. Nothing is changed
//! in Explorer, and the normal wallpaper is back as soon as that window closes.
//!
//! A window inside a window of Explorer shares its input queue, so this one has
//! its own thread that never waits for anything else.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::Instant;

use mochi_design::prefs::Design;
use mochi_paint::{Gpu, Picture, Rect, Resources, Surface, Video, is_lost, read_picture};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Result, w};

use crate::scenes::{Painter, Scene};
use crate::sound::Sound;

const CLASS: PCWSTR = w!("MochiWallpaper");
/// Windows makes the window behind the icons when it gets this message.
const SPLIT_DESKTOP: u32 = 0x052C;
/// Milliseconds between two pictures of a scene. Slow movements need no more.
const PACE: u32 = 33;
/// How often to look whether Explorer is still the same one.
const CHECK: u32 = 2000;
/// Scenes start over after this many seconds, because small numbers are exact.
const ROUND: f64 = 6.0 * 3600.0;

pub const VIDEOS: [&str; 7] = ["mp4", "m4v", "mov", "wmv", "avi", "mkv", "webm"];
pub const PICTURES: [&str; 8] = ["jpg", "jpeg", "png", "bmp", "webp", "heic", "tif", "tiff"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Scene(Scene),
    Video(PathBuf),
    Picture(PathBuf),
}

impl Source {
    /// Reads the settings: the name of a scene, or a file on this PC.
    pub fn read(text: &str) -> Option<Self> {
        if let Some(scene) = Scene::from_slug(text) {
            return Some(Self::Scene(scene));
        }
        let file = Path::new(text);
        let kind = file.extension()?.to_string_lossy().to_lowercase();
        // Only full paths, so nothing depends on the folder MOCHI was started in.
        if !file.is_absolute() {
            None
        } else if VIDEOS.contains(&kind.as_str()) {
            Some(Self::Video(file.into()))
        } else if PICTURES.contains(&kind.as_str()) {
            Some(Self::Picture(file.into()))
        } else {
            None
        }
    }
}

#[derive(Clone)]
pub struct Wish {
    pub source: Source,
    pub design: Design,
    /// Nobody can see it, or the battery should last.
    pub still: bool,
}

struct Shared {
    wish: Mutex<Wish>,
    quit: AtomicBool,
    /// Wakes the thread.
    event: usize,
}

impl Shared {
    fn wake(&self) {
        // SAFETY: the event lives as long as this struct.
        let _ = unsafe { SetEvent(HANDLE(self.event as *mut _)) };
    }
}

impl Drop for Shared {
    fn drop(&mut self) {
        // SAFETY: the last owner closes the event once.
        let _ = unsafe { CloseHandle(HANDLE(self.event as *mut _)) };
    }
}

pub struct Wallpaper {
    shared: Arc<Shared>,
    thread: Option<JoinHandle<()>>,
}

impl Wallpaper {
    /// `owner` gets `failed` if the file cannot be shown.
    pub fn start(wish: Wish, sound: Sound, owner: HWND, failed: u32) -> Result<Self> {
        // SAFETY: plain creation of an event that resets itself.
        let event = unsafe { CreateEventW(None, false, false, None)? };
        let shared = Arc::new(Shared {
            wish: Mutex::new(wish),
            quit: AtomicBool::new(false),
            event: event.0 as usize,
        });
        let (ours, owner) = (shared.clone(), owner.0 as isize);
        let thread = std::thread::spawn(move || {
            if let Err(error) = show(&ours, &sound) {
                eprintln!("mochi-desktop: no wallpaper: {error}");
                // SAFETY: posting to a window that is gone only fails.
                let _ = unsafe { PostMessageW(Some(HWND(owner as *mut _)), failed, WPARAM(0), LPARAM(0)) };
            }
        });
        Ok(Self { shared, thread: Some(thread) })
    }

    pub fn change(&self, change: impl FnOnce(&mut Wish)) {
        change(&mut self.shared.wish.lock().unwrap_or_else(PoisonError::into_inner));
        self.shared.wake();
    }
}

impl Drop for Wallpaper {
    fn drop(&mut self) {
        self.shared.quit.store(true, Ordering::Release);
        self.shared.wake();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

extern "system" fn window_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match message {
        // Clicks belong to the desktop.
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_ERASEBKGND => LRESULT(1),
        // SAFETY: passes on exactly what Windows sent.
        _ => unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
}

/// The window to live in, and the one that must stay in front of us there.
fn host() -> Option<(HWND, Option<HWND>)> {
    // SAFETY: plain searches with static names, and a message that may time out.
    unsafe {
        let icons = |parent: HWND| FindWindowExW(Some(parent), None, w!("SHELLDLL_DefView"), None).ok();
        let main = FindWindowW(w!("Progman"), None).ok()?;
        if FindWindowExW(Some(main), None, w!("WorkerW"), None).is_err() {
            let _ = SendMessageTimeoutW(main, SPLIT_DESKTOP, WPARAM(0xD), LPARAM(1), SMTO_NORMAL, 1000, None);
        }
        // Windows 11 since 24H2: icons and wallpaper are both inside this window.
        if let Some(icons) = icons(main) {
            return Some((main, Some(icons)));
        }
        // Before that they were separate windows, the icons in front.
        let mut last = None;
        while let Ok(next) = FindWindowExW(None, last, w!("WorkerW"), None) {
            if icons(next).is_some() {
                return FindWindowExW(None, Some(next), w!("WorkerW"), None)
                    .ok()
                    .map(|behind| (behind, None));
            }
            last = Some(next);
        }
        None
    }
}

/// Every screen, in pixels from the top-left corner of the whole desktop.
fn screens() -> Vec<RECT> {
    extern "system" fn add(_: HMONITOR, _: HDC, rect: *mut RECT, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector below, and `rect` is valid during the call.
        unsafe { (*(list.0 as *mut Vec<RECT>)).push(*rect) };
        true.into()
    }
    let mut list: Vec<RECT> = Vec::new();
    // SAFETY: the callback runs before the call returns, so the pointer is valid.
    let (x, y) = unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(add), LPARAM(&raw mut list as isize));
        (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN))
    };
    for r in &mut list {
        *r = RECT { left: r.left - x, top: r.top - y, right: r.right - x, bottom: r.bottom - y };
    }
    list
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: our own window on its own thread. After a restart of Explorer it
        // is already gone, and the call only fails.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Everything that is made again when the source, a screen or Explorer changes.
struct Stage {
    // In this order: a surface goes before its window.
    panes: Vec<(Surface, (u32, u32), Window)>,
    video: Option<Video>,
    picture: Option<Picture>,
    gpu: Gpu,
    source: Source,
    screens: Vec<RECT>,
}

impl Stage {
    fn new(res: &Resources, source: &Source) -> Result<Option<Self>> {
        let Some((parent, front)) = host() else { return Ok(None) };
        let film = matches!(source, Source::Video(_));
        let gpu = if film { Gpu::for_video(res)? } else { Gpu::new(res)? };
        let screens = screens();
        let mut panes = Vec::new();
        for r in &screens {
            let size = (r.right - r.left, r.bottom - r.top);
            // SAFETY: the class is registered; the parent may be gone, then this fails.
            let window = unsafe {
                let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOPARENTNOTIFY | WS_EX_NOACTIVATE;
                let instance: HINSTANCE = GetModuleHandleW(None)?.into();
                let title = w!("MOCHI wallpaper");
                let hwnd = CreateWindowExW(
                    style,
                    CLASS,
                    title,
                    WS_CHILD | WS_DISABLED,
                    r.left,
                    r.top,
                    size.0,
                    size.1,
                    Some(parent),
                    None,
                    Some(instance),
                    None,
                )?;
                Window(hwnd)
            };
            let size = (size.0.max(1) as u32, size.1.max(1) as u32);
            panes.push((Surface::new(&gpu, window.0, size)?, size, window));
        }
        let video = match source {
            Source::Video(file) => Some(Video::open(&gpu, file)?),
            _ => None,
        };
        let picture = match source {
            Source::Picture(file) => {
                let longest = panes.iter().map(|(_, size, _)| size.0.max(size.1)).max().unwrap_or(1);
                // A wide picture on a high screen loses its sides, so load more of it.
                let (w, h, pixels) = read_picture(file, (longest * 3 / 2).min(5120))?;
                Some(Picture::new(&gpu.target()?, w, h, &pixels)?)
            }
            _ => None,
        };
        for (_, _, window) in &panes {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            // SAFETY: our own window, placed directly behind the icons.
            unsafe { SetWindowPos(window.0, Some(front.unwrap_or(HWND_TOP)), 0, 0, 0, 0, flags)? };
        }
        Ok(Some(Self { panes, video, picture, gpu, source: source.clone(), screens }))
    }

    /// False after a restart of Explorer, which takes our windows with it.
    fn alive(&self) -> bool {
        // SAFETY: plain query.
        self.panes.iter().all(|(_, _, window)| unsafe { IsWindow(Some(window.0)) }.as_bool())
    }

    fn draw(
        &mut self,
        res: &Resources,
        wish: &Wish,
        painter: &Painter,
        time: f32,
        sound: &Sound,
    ) -> Result<()> {
        if let Some(video) = &mut self.video {
            let surfaces: Vec<&Surface> = self.panes.iter().map(|(surface, _, _)| surface).collect();
            return if video.failed() { Err(E_FAIL.into()) } else { video.draw(&surfaces) };
        }
        for (surface, size, _) in &self.panes {
            let size = (size.0 as f32, size.1 as f32);
            surface.draw(&self.gpu, res, &wish.design, 96.0, |canvas| {
                if let Some(picture) = &self.picture {
                    canvas.picture(picture, Rect::new(0.0, 0.0, size.0, size.1), 0.0, 1.0);
                } else if let Source::Scene(scene) = wish.source {
                    painter.draw(scene, canvas, res, &wish.design, size, time, &sound.bands());
                }
            })?;
        }
        Ok(())
    }
}

fn show(shared: &Shared, sound: &Sound) -> Result<()> {
    // SAFETY: standard set-up of this thread.
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok()?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: GetModuleHandleW(None)?.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        // It is already there when a wallpaper is chosen for the second time.
        RegisterClassW(&class);
    }
    let res = Resources::new()?;
    let painter = Painter::default();
    let mut stage: Option<Stage> = None;
    // Not at the very start, where some scenes are still empty.
    let mut time = 40.0f64;
    let mut last = Instant::now();
    let mut drawn: Option<Design> = None;
    let mut checked = Instant::now();
    let mut running = false;

    while !shared.quit.load(Ordering::Acquire) {
        let mut message = MSG::default();
        // SAFETY: the usual message loop; the out pointer is to a local.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() } {
            // SAFETY: `message` was filled in above.
            unsafe { DispatchMessageW(&message) };
        }
        let wish = shared.wish.lock().unwrap_or_else(PoisonError::into_inner).clone();

        let check = checked.elapsed().as_millis() >= u128::from(CHECK);
        if check {
            checked = Instant::now();
        }
        let valid = stage.as_ref().is_some_and(|stage| {
            stage.source == wish.source && (!check || (stage.alive() && stage.screens == screens()))
        });
        if !valid {
            // The old one has to go first, or both would be in memory.
            drop(stage.take());
            stage = Stage::new(&res, &wish.source)?;
            (drawn, running) = (None, false);
        }

        let mut pause = CHECK;
        if let Some(now) = &mut stage {
            if let Some(video) = &now.video
                && running == wish.still
            {
                video.play(!wish.still);
            }
            running = !wish.still;
            let moves = now.picture.is_none() && !wish.still;
            let video = now.video.is_some();
            let started = Instant::now();
            if moves {
                // After a rest, go on where it stopped.
                time = (time + (started - last).as_secs_f64().min(0.1)) % ROUND;
            }
            last = started;
            if moves || video || drawn.as_ref() != Some(&wish.design) {
                match now.draw(&res, &wish, &painter, time as f32, sound) {
                    Ok(()) => drawn = Some(wish.design),
                    Err(error) if is_lost(&error) || !now.alive() => stage = None,
                    Err(error) => return Err(error),
                }
            }
            if moves {
                let spent = started.elapsed().as_millis() as u32;
                // A film is asked twice as often, so no picture of it is missed.
                pause = if video { PACE / 2 } else { PACE }.saturating_sub(spent).max(4);
            }
        }
        let event = [HANDLE(shared.event as *mut _)];
        // SAFETY: the event is live as long as `shared`.
        unsafe { MsgWaitForMultipleObjects(Some(&event), false, pause, QS_ALLINPUT) };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_scenes_and_full_paths_of_known_files_count() {
        assert_eq!(Source::read("rain"), Some(Source::Scene(Scene::Rain)));
        assert_eq!(Source::read(r"C:\a\Film.MP4"), Some(Source::Video(r"C:\a\Film.MP4".into())));
        assert_eq!(Source::read(r"C:\a\sky.jpg"), Some(Source::Picture(r"C:\a\sky.jpg".into())));
        for wrong in ["", "sky.jpg", r"..\film.mp4", r"C:\a\tool.exe", r"C:\a", "https://a.b/film.mp4"] {
            assert_eq!(Source::read(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn the_desktop_and_its_screens_are_found() {
        let list = screens();
        assert!(!list.is_empty() && list.iter().all(|r| r.left >= 0 && r.top >= 0 && r.right > r.left));
    }
}
