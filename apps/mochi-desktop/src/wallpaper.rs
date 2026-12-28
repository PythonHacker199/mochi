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
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, SetEvent};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

use crate::layout;
use crate::scenes::{Painter, Scene};
use crate::settings::{Fit, Keep, Smooth};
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
    /// `None` leaves the screens to Windows.
    pub source: Option<Source>,
    /// Others for single screens, by their number.
    pub walls: Vec<(u8, Source)>,
    pub design: Design,
    /// Nobody can see it, or the battery should last.
    pub still: bool,
    /// For films and pictures.
    pub fit: Fit,
    pub keep: Keep,
    pub smooth: Smooth,
}

impl Wish {
    /// What a screen shows. The main one always has the first wallpaper.
    pub fn on(&self, number: u8, main: bool) -> Option<&Source> {
        let own = self.walls.iter().find(|(screen, _)| *screen == number && !main);
        own.map(|(_, source)| source).or(self.source.as_ref())
    }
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

    pub fn change(&self, wish: Wish) {
        *self.shared.wish.lock().unwrap_or_else(PoisonError::into_inner) = wish;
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

/// A screen, in pixels from the top-left corner of the whole desktop.
#[derive(Clone, Debug, PartialEq)]
struct Place {
    number: u8,
    main: bool,
    rect: RECT,
}

fn places() -> Vec<Place> {
    // SAFETY: plain queries.
    let (x, y) = unsafe { (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN)) };
    let place = |screen: layout::Screen| {
        let r = screen.whole;
        let (left, top) = (r.x as i32 - x, r.y as i32 - y);
        let rect = RECT { left, top, right: left + r.w as i32, bottom: top + r.h as i32 };
        Place { number: screen.number(), main: screen.main, rect }
    };
    layout::screens().into_iter().map(place).collect()
}

struct Window(HWND);

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: our own window on its own thread. After a restart of Explorer it
        // is already gone, and the call only fails.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// One screen with a wallpaper of MOCHI's.
struct Pane {
    // In this order: a surface goes before its window.
    surface: Surface,
    size: (u32, u32),
    window: Window,
    source: Source,
}

/// Everything that is made again when the source, a screen or Explorer changes.
struct Stage {
    panes: Vec<Pane>,
    /// Each film and picture once, however many screens show it.
    films: Vec<(PathBuf, Video)>,
    pictures: Vec<(PathBuf, Picture, (f32, f32))>,
    gpu: Gpu,
    places: Vec<Place>,
}

fn sources(wish: &Wish, places: &[Place]) -> Vec<Option<Source>> {
    places.iter().map(|place| wish.on(place.number, place.main).cloned()).collect()
}

/// Where something with this shape goes, so that it is not stretched. `keep` says which
/// part stays when it is larger than its place.
fn fitted((w, h): (f32, f32), (width, height): (f32, f32), fit: Fit, keep: Keep) -> Rect {
    let (across, down) = (width / w.max(1.0), height / h.max(1.0));
    let scale = if fit == Fit::Fill { across.max(down) } else { across.min(down) };
    let (w, h) = (w * scale, h * scale);
    let part = if fit == Fit::Fill { keep.part() } else { 0.5 };
    Rect::new((width - w) * part, (height - h) * part, w, h)
}

impl Stage {
    fn new(res: &Resources, wish: &Wish) -> Result<Option<Self>> {
        let Some((parent, front)) = host() else { return Ok(None) };
        let places = places();
        let wanted = sources(wish, &places);
        let film = wanted.iter().any(|source| matches!(source, Some(Source::Video(_))));
        let gpu = if film { Gpu::for_video(res)? } else { Gpu::new(res)? };
        let mut panes: Vec<Pane> = Vec::new();
        for (place, source) in places.iter().zip(wanted) {
            let Some(source) = source else { continue };
            let r = place.rect;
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
            panes.push(Pane { surface: Surface::new(&gpu, window.0, size)?, size, window, source });
        }
        let mut films: Vec<(PathBuf, Video)> = Vec::new();
        let mut pictures: Vec<(PathBuf, Picture, (f32, f32))> = Vec::new();
        for pane in &panes {
            match &pane.source {
                Source::Video(file) if !films.iter().any(|(known, _)| known == file) => {
                    films.push((file.clone(), Video::open(&gpu, file)?));
                }
                Source::Picture(file) if !pictures.iter().any(|(known, ..)| known == file) => {
                    let same = panes.iter().filter(|other| other.source == pane.source);
                    let longest = same.map(|other| other.size.0.max(other.size.1)).max().unwrap_or(1);
                    // A wide picture on a high screen loses its sides, so load more of it.
                    let (w, h, pixels) = read_picture(file, (longest * 3 / 2).min(5120))?;
                    let picture = Picture::new(&gpu.target()?, w, h, &pixels)?;
                    pictures.push((file.clone(), picture, (w as f32, h as f32)));
                }
                _ => {}
            }
        }
        for pane in &panes {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW;
            // SAFETY: our own window, placed directly behind the icons.
            unsafe { SetWindowPos(pane.window.0, Some(front.unwrap_or(HWND_TOP)), 0, 0, 0, 0, flags)? };
        }
        Ok(Some(Self { panes, films, pictures, gpu, places }))
    }

    /// False after a restart of Explorer, which takes our windows with it.
    fn alive(&self) -> bool {
        // SAFETY: plain query.
        self.panes.iter().all(|pane| unsafe { IsWindow(Some(pane.window.0)) }.as_bool())
    }

    /// Whether these are the windows for what is wanted.
    fn suits(&self, wish: &Wish) -> bool {
        let wanted = sources(wish, &self.places);
        self.panes.iter().map(|pane| &pane.source).eq(wanted.iter().flatten())
    }

    /// The milliseconds between two pictures, or `None` if nothing moves.
    fn pace(&self, smooth: Smooth) -> Option<u32> {
        let pace = |pane: &Pane| match &pane.source {
            // A film is asked twice as often, so no picture of it is missed.
            Source::Video(_) => Some(PACE / 2),
            Source::Scene(scene) => Some(smooth.pace(scene.pace())),
            Source::Picture(_) => None,
        };
        self.panes.iter().filter_map(pace).min()
    }

    fn draw(
        &mut self,
        res: &Resources,
        wish: &Wish,
        painter: &Painter,
        time: f32,
        sound: &Sound,
    ) -> Result<()> {
        for (file, video) in &mut self.films {
            let shows = |pane: &&Pane| matches!(&pane.source, Source::Video(own) if own == file);
            let surfaces: Vec<&Surface> = self.panes.iter().filter(shows).map(|pane| &pane.surface).collect();
            if video.failed() {
                return Err(E_FAIL.into());
            }
            video.draw(&surfaces, |film, window| {
                let r = fitted(film, window, wish.fit, wish.keep);
                (r.x, r.y, r.w, r.h)
            })?;
        }
        for pane in &self.panes {
            let size = (pane.size.0 as f32, pane.size.1 as f32);
            if matches!(pane.source, Source::Video(_)) {
                continue;
            }
            pane.surface.draw(&self.gpu, res, &wish.design, 96.0, |canvas| match &pane.source {
                Source::Scene(scene) => {
                    painter.draw(*scene, canvas, res, &wish.design, size, time, &sound.bands());
                }
                Source::Picture(file) => {
                    canvas.clear(wish.design.theme.color.background);
                    if let Some((_, picture, own)) = self.pictures.iter().find(|(known, ..)| known == file) {
                        let place = fitted(*own, size, wish.fit, wish.keep);
                        canvas.part(
                            picture,
                            place,
                            Rect::new(0.0, 0.0, size.0, size.1).intersect(place),
                            0.0,
                            1.0,
                        );
                    }
                }
                Source::Video(_) => {}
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
    let mut drawn: Option<(Design, Fit, Keep)> = None;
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
            stage.suits(&wish) && (!check || (stage.alive() && stage.places == places()))
        });
        if !valid {
            // The old one has to go first, or both would be in memory.
            drop(stage.take());
            stage = Stage::new(&res, &wish)?;
            (drawn, running) = (None, false);
        }

        let mut pause = CHECK;
        if let Some(now) = &mut stage {
            if running == wish.still {
                now.films.iter().for_each(|(_, video)| video.play(!wish.still));
            }
            running = !wish.still;
            let pace = now.pace(wish.smooth);
            let moves = pace.is_some() && !wish.still;
            let video = !now.films.is_empty();
            let look = (wish.design.clone(), wish.fit, wish.keep);
            let started = Instant::now();
            if moves {
                // After a rest, go on where it stopped.
                time = (time + (started - last).as_secs_f64().min(1.1)) % ROUND;
            }
            last = started;
            if moves || video || drawn.as_ref() != Some(&look) {
                match now.draw(&res, &wish, &painter, time as f32, sound) {
                    Ok(()) => drawn = Some(look),
                    Err(error) if is_lost(&error) || !now.alive() => stage = None,
                    Err(error) => return Err(error),
                }
            }
            if moves {
                let spent = started.elapsed().as_millis() as u32;
                pause = pace.unwrap_or(PACE).saturating_sub(spent).max(4);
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
        let list = places();
        assert!(!list.is_empty() && list.iter().all(|p| p.rect.left >= 0 && p.rect.right > p.rect.left));
        assert_eq!(list.iter().filter(|place| place.main).count(), 1);
    }

    #[test]
    fn every_screen_gets_its_own_wallpaper_and_the_main_one_the_first() {
        let design = mochi_design::Preferences::default().resolve(true);
        let (rain, snow) = (Source::Scene(Scene::Rain), Source::Scene(Scene::Snow));
        let mut wish = Wish {
            source: Some(rain.clone()),
            walls: vec![(2, snow.clone())],
            design,
            still: false,
            fit: Fit::Fill,
            keep: Keep::Middle,
            smooth: Smooth::Balanced,
        };
        assert_eq!(
            (wish.on(1, true), wish.on(2, false), wish.on(3, false)),
            (Some(&rain), Some(&snow), Some(&rain))
        );
        assert_eq!(wish.on(2, true), Some(&rain), "it became the main one");
        wish.source = None;
        assert_eq!((wish.on(1, true), wish.on(2, false)), (None, Some(&snow)));
    }

    #[test]
    fn pictures_keep_their_shape() {
        let screen = (1600.0, 900.0);
        for film in [(400.0, 300.0), (3000.0, 500.0), (900.0, 1600.0)] {
            for keep in Keep::ALL {
                let whole = fitted(film, screen, Fit::Whole, *keep);
                assert!(whole.w <= 1600.5 && whole.h <= 900.5 && whole.x >= -0.5 && whole.y >= -0.5);
                let full = fitted(film, screen, Fit::Fill, *keep);
                assert!(full.x <= 0.5 && full.y <= 0.5 && full.right() >= 1599.5 && full.bottom() >= 899.5);
                assert!((full.w / full.h - film.0 / film.1).abs() < 0.01);
            }
        }
        assert_eq!(fitted((800.0, 900.0), screen, Fit::Fill, Keep::Start).y, 0.0);
    }
}
