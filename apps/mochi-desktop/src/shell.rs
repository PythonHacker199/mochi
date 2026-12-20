//! The three windows, and everything that happens to them.
//!
//! All state is on one thread. It sleeps until Windows reports a change, and
//! only draws in a loop while something is moving.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use mochi_design::Preferences;
use mochi_design::prefs::Design;
use mochi_design::tokens::{Motion, approach};
use mochi_paint::{Gpu, Picture, Rect, Resources, Surface, is_lost};
use windows::Win32::Foundation::*;
use windows::Win32::Globalization::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Result, w};

use crate::apps::{self, App, Identity, OpenWindow};
use crate::bar;
use crate::dock::{self, Dock, Tile};
use crate::media::{Media, Playing, Words};
use crate::player::{self, Next, Player};
use crate::settings::{self, Settings};
use crate::touch::Touch;

mod events;
use events::{follow_front, listen, set_timer, tick_clock, window_proc};

const CLASS: PCWSTR = w!("MochiDesktop");
const BAR_TITLE: PCWSTR = w!("MOCHI menu bar");

const APPBAR: u32 = WM_APP + 1;
const MEDIA: u32 = WM_APP + 2;
const FRONT: u32 = WM_APP + 3;

/// Timers. All belong to the bar's window.
const WAKE_PLAYER: usize = 1;
const REFRESH: usize = 2;
const FRAME: usize = 3;
const CLOCK: usize = 4;
const HIDE_DOCK: usize = 5;
const NEXT_LINE: usize = 6;
const PLACE: usize = 7;

/// Size of the app icons that are loaded, in pixels.
const ICON: i32 = 96;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Bar,
    Dock,
    Player,
}

struct Pane {
    hwnd: HWND,
    surface: Option<Surface>,
    /// In DIPs.
    size: (f32, f32),
    touch: Touch,
    dirty: bool,
    shown: bool,
    tracking: bool,
}

/// Which part of the dock's window takes clicks. The rest lets them through.
#[derive(Clone, Copy, PartialEq)]
enum Reach {
    All,
    Panel,
    Edge,
}

struct Shell {
    res: Resources,
    gpu: Gpu,
    settings: Settings,
    file: PathBuf,
    design: Rc<Design>,
    dpi: f32,
    /// The main screen in pixels.
    screen: (i32, i32),
    bar: Pane,
    dock_pane: Pane,
    player_pane: Pane,
    dock: Dock,
    player: Player,
    kept: Vec<App>,
    icons: HashMap<String, Option<Picture>>,
    media: Media,
    playing: Option<Playing>,
    words: Words,
    song: Option<String>,
    front: Option<HWND>,
    front_name: String,
    front_title: String,
    battery: Option<(u8, bool)>,
    clock: String,
    /// 0 is in place, 1 is below the screen.
    sunk: f32,
    covered: bool,
    called: bool,
    reach: Option<Reach>,
    fullscreen: bool,
    last_frame: Instant,
    moving: bool,
}

thread_local! {
    /// The window procedure gets no user state, and everything is on one thread.
    static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
    /// Where the event listeners below report to.
    static BAR: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static FRONT_HOOK: Cell<HWINEVENTHOOK> = const { Cell::new(HWINEVENTHOOK(std::ptr::null_mut())) };
    /// Windows sends this message when Explorer has restarted and forgot the bar.
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
}

/// Runs `work` with the state. Windows can call back in the middle of our own
/// calls; such a message finds the state in use and gets `None`.
fn with<T>(work: impl FnOnce(&mut Shell) -> T) -> Option<T> {
    SHELL.with(|shell| shell.try_borrow_mut().ok()?.as_mut().map(work))
}

pub fn running() -> Option<HWND> {
    // SAFETY: the strings are static.
    unsafe { FindWindowW(CLASS, BAR_TITLE).ok() }
}

pub fn run() -> Result<()> {
    if running().is_some() {
        return Ok(());
    }
    // SAFETY: standard set-up on the main thread; pointers are to locals or statics.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let window = |title: PCWSTR, extra: WINDOW_EX_STYLE| {
            let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | extra;
            CreateWindowExW(style, CLASS, title, WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)
        };
        let bar = window(BAR_TITLE, WS_EX_NOACTIVATE)?;
        let dock = window(w!("MOCHI dock"), WS_EX_NOACTIVATE)?;
        let player = window(w!("MOCHI music player"), WINDOW_EX_STYLE::default())?;
        BAR.set(bar);
        TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));

        let shell = Shell::new(bar, dock, player)?;
        SHELL.set(Some(shell));
        reserve_bar(bar, true);
        with(|s| {
            s.refresh_front();
            s.refresh_tiles();
            s.place()
        })
        .transpose()?;
        listen();
        tick_clock(bar);

        let mut message = MSG::default();
        loop {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return if message.wParam.0 == 0 {
                        Ok(())
                    } else {
                        Err(windows::core::Error::from(E_FAIL))
                    };
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            if frame() {
                // Wait for the screen, and draw at most about 60 times a second.
                let started = Instant::now();
                while DwmFlush().is_ok() && started.elapsed().as_millis() < 12 {}
            } else {
                let _ = WaitMessage();
            }
        }
    }
}

/// Draws what changed. Returns true if another frame should follow.
fn frame() -> bool {
    let drawn = with(|s| match s.frame() {
        Err(error) if is_lost(&error) => s.rebuild().map(|()| true),
        other => other,
    });
    match drawn {
        Some(Err(error)) => {
            eprintln!("mochi-desktop: drawing failed: {error}");
            // SAFETY: ends our own message loop.
            unsafe { PostQuitMessage(1) };
            false
        }
        Some(Ok(more)) => more,
        None => false,
    }
}

/// The Windows "Animation effects" setting.
fn system_animations() -> bool {
    let mut on = BOOL(1);
    // SAFETY: SPI_GETCLIENTAREAANIMATION writes one BOOL.
    let read = unsafe {
        let out = Some((&raw mut on).cast());
        SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, out, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
    };
    read.is_err() || on.as_bool()
}

/// Keeps the top of the screen free for the bar, or gives it back.
fn reserve_bar(hwnd: HWND, keep: bool) {
    // SAFETY: `data` is valid for each call; the window is ours.
    unsafe {
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: hwnd,
            uCallbackMessage: APPBAR,
            uEdge: ABE_TOP,
            ..Default::default()
        };
        SHAppBarMessage(ABM_REMOVE, &mut data);
        if keep {
            let height = (bar::HEIGHT * GetDpiForWindow(hwnd) as f32 / 96.0).round() as i32;
            SHAppBarMessage(ABM_NEW, &mut data);
            data.rc = RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: height };
            SHAppBarMessage(ABM_QUERYPOS, &mut data);
            data.rc.bottom = data.rc.top + height;
            SHAppBarMessage(ABM_SETPOS, &mut data);
        }
    }
}

/// Whether a window fills the whole screen, and whether it reaches under the dock,
/// which is centred, `half` pixels wide to each side, and `tall` pixels high.
fn coverage(front: Option<RECT>, (width, height): (i32, i32), half: f32, tall: f32) -> (bool, bool) {
    let Some(r) = front else { return (false, false) };
    let full = r.left <= 0 && r.top <= 0 && r.right >= width && r.bottom >= height;
    let (middle, top) = (width as f32 / 2.0, height as f32 - tall);
    let under =
        (r.left as f32) < middle + half && (r.right as f32) > middle - half && (r.bottom as f32) > top;
    (full, under)
}

/// Removes the windows of one app from the list and returns them.
fn take(windows: &mut Vec<OpenWindow>, identity: &Identity) -> Vec<HWND> {
    let (mine, rest): (Vec<_>, Vec<_>) = windows.drain(..).partition(|w| w.identity.same_app(identity));
    *windows = rest;
    mine.into_iter().map(|w| w.hwnd).collect()
}

impl Shell {
    fn new(bar: HWND, dock: HWND, player: HWND) -> Result<Self> {
        let file = settings::file();
        let settings = Settings::load(&file);
        let res = Resources::new()?;
        let pane = |hwnd| Pane {
            hwnd,
            surface: None,
            size: (1.0, 1.0),
            touch: Touch::default(),
            dirty: true,
            shown: false,
            tracking: false,
        };
        let design = Preferences { theme: settings.theme, ..Default::default() }.resolve(system_animations());
        let pins = settings.dock_apps.clone().unwrap_or_else(apps::taskbar_pins);
        Ok(Self {
            gpu: Gpu::new(&res)?,
            res,
            design: Rc::new(design),
            dpi: 96.0,
            screen: (1, 1),
            bar: pane(bar),
            dock_pane: pane(dock),
            player_pane: pane(player),
            dock: Dock::new(settings.dock_shape),
            player: Player::default(),
            kept: pins.iter().filter_map(|pin| apps::app_from(pin)).collect(),
            icons: HashMap::new(),
            media: Media::start(bar, MEDIA, settings.lyrics_online, file.with_file_name("lyrics")),
            playing: None,
            words: Words::default(),
            song: None,
            front: None,
            front_name: String::new(),
            front_title: String::new(),
            battery: None,
            clock: String::new(),
            sunk: 0.0,
            covered: false,
            called: false,
            reach: None,
            fullscreen: false,
            last_frame: Instant::now(),
            moving: false,
            settings,
            file,
        })
    }

    fn pane(&mut self, kind: Kind) -> &mut Pane {
        match kind {
            Kind::Bar => &mut self.bar,
            Kind::Dock => &mut self.dock_pane,
            Kind::Player => &mut self.player_pane,
        }
    }

    fn kind(&self, hwnd: HWND) -> Option<Kind> {
        [(self.bar.hwnd, Kind::Bar), (self.dock_pane.hwnd, Kind::Dock), (self.player_pane.hwnd, Kind::Player)]
            .into_iter()
            .find_map(|(own, kind)| (own == hwnd).then_some(kind))
    }

    fn redraw_all(&mut self) {
        (self.bar.dirty, self.dock_pane.dirty, self.player_pane.dirty) = (true, true, true);
    }

    fn save(&self) {
        if let Err(error) = self.settings.save(&self.file) {
            eprintln!("mochi-desktop: settings were not saved: {error}");
        }
    }

    /// Puts the windows where they belong and shows them.
    fn place(&mut self) -> Result<()> {
        // SAFETY: plain queries.
        unsafe {
            self.dpi = GetDpiForWindow(self.bar.hwnd).max(96) as f32;
            self.screen = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        }
        let scale = self.dpi / 96.0;
        let (w, h) = (self.screen.0 as f32 / scale, self.screen.1 as f32 / scale);
        self.put(Kind::Bar, (w, bar::HEIGHT), (0, 0))?;

        let width = self.dock.window_width(w);
        let left = ((w - width) / 2.0 * scale).round() as i32;
        self.put(Kind::Dock, (width, dock::HEIGHT), (left, ((h - dock::HEIGHT) * scale).round() as i32))?;

        let size = player::size(self.settings.player_small);
        let right = ((w - size.0 - 4.0) * scale) as i32;
        let at = self.settings.player_at.unwrap_or((right, (bar::HEIGHT * scale) as i32 - 4));
        // A saved place may be on a screen that is gone.
        let at = (at.0.clamp(-40, (self.screen.0 - 120).max(0)), at.1.clamp(0, (self.screen.1 - 120).max(0)));
        self.put(Kind::Player, size, at)?;
        self.reach = None;
        self.refresh_cover();
        self.show();
        self.redraw_all();
        Ok(())
    }

    fn put(&mut self, kind: Kind, size: (f32, f32), at: (i32, i32)) -> Result<()> {
        let scale = self.dpi / 96.0;
        let pixels = ((size.0 * scale).round() as i32, (size.1 * scale).round() as i32);
        let hwnd = self.pane(kind).hwnd;
        // SAFETY: our own live window.
        unsafe { SetWindowPos(hwnd, None, at.0, at.1, pixels.0, pixels.1, SWP_NOZORDER | SWP_NOACTIVATE)? };
        let pixels = (pixels.0 as u32, pixels.1 as u32);
        match self.pane(kind).surface.as_mut() {
            Some(surface) => surface.resize(pixels)?,
            None => {
                let surface = Surface::new(&self.gpu, hwnd, pixels)?;
                self.pane(kind).surface = Some(surface);
            }
        }
        let pane = self.pane(kind);
        (pane.size, pane.dirty) = (size, true);
        Ok(())
    }

    /// Shows or hides each window. A full-screen app gets the whole screen.
    fn show(&mut self) {
        let free = !self.fullscreen;
        let player = free && self.settings.player_open;
        self.dock.player_open = self.settings.player_open;
        for (kind, visible) in [(Kind::Bar, free), (Kind::Dock, free), (Kind::Player, player)] {
            let pane = self.pane(kind);
            if pane.shown != visible {
                (pane.shown, pane.dirty) = (visible, true);
                // SAFETY: our own live window.
                let _ = unsafe { ShowWindow(pane.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
            }
        }
        self.dock_pane.dirty = true;
    }

    /// The graphics device was lost: make everything on it again.
    fn rebuild(&mut self) -> Result<()> {
        self.icons.clear();
        self.player.forget();
        for tile in &mut self.dock.tiles {
            if let Tile::App { picture, .. } = tile {
                *picture = None;
            }
        }
        for kind in [Kind::Bar, Kind::Dock, Kind::Player] {
            self.pane(kind).surface = None;
        }
        self.gpu = Gpu::new(&self.res)?;
        self.refresh_tiles();
        self.place()
    }

    fn frame(&mut self) -> Result<bool> {
        let now = Instant::now();
        // After a rest the clock would jump, so a new movement starts at one frame.
        let elapsed = if self.moving { (now - self.last_frame).as_secs_f32() * 1000.0 } else { 8.0 };
        self.last_frame = now;
        let design = self.design.clone();
        let mut more = false;

        if self.dock_pane.shown {
            if self.dock.step(&design, &self.dock_pane.touch, elapsed) {
                (self.dock_pane.dirty, more) = (true, true);
            }
            let away = self.covered && !self.called;
            let before = self.sunk;
            self.sunk = approach(before, f32::from(u8::from(away)), elapsed, design.duration(Motion::Settle));
            if self.sunk != before {
                more = true;
                if let Some(surface) = &self.dock_pane.surface {
                    let depth = (dock::HEIGHT * self.dpi / 96.0) * self.sunk;
                    surface.shift(&self.gpu, depth)?;
                }
            }
            self.set_reach(if away {
                Reach::Edge
            } else if self.dock_pane.touch.pointer.is_some() || more {
                Reach::All
            } else {
                Reach::Panel
            });
        }

        let screen = self.screen.0 as f32 * 96.0 / self.dpi;
        if self.bar.shown && std::mem::take(&mut self.bar.dirty) {
            let view = bar::View {
                app: &self.front_name,
                title: &self.front_title,
                has_window: self.front.is_some(),
                song: self.song.as_deref(),
                battery: self.battery,
                clock: &self.clock,
            };
            let pane = &mut self.bar;
            let width = pane.size.0;
            if let Some(surface) = &pane.surface {
                surface.draw(&self.gpu, &self.res, &design, self.dpi, |canvas| {
                    bar::draw(canvas, &design, width, &view, &mut pane.touch);
                })?;
            }
        }
        if self.dock_pane.shown && std::mem::take(&mut self.dock_pane.dirty) {
            let pane = &mut self.dock_pane;
            let width = pane.size.0;
            if let Some(surface) = &pane.surface {
                surface.draw(&self.gpu, &self.res, &design, self.dpi, |canvas| {
                    self.dock.draw(canvas, &design, width, screen, &mut pane.touch);
                })?;
            }
        }
        if self.player_pane.shown && std::mem::take(&mut self.player_pane.dirty) {
            let view = player::View {
                playing: self.playing.as_ref(),
                words: &self.words,
                style: self.settings.style(),
                small: self.settings.player_small,
                elapsed,
            };
            let mut next = Next::Never;
            let pane = &mut self.player_pane;
            if let Some(surface) = &pane.surface {
                surface.draw(&self.gpu, &self.res, &design, self.dpi, |canvas| {
                    next = self.player.draw(canvas, &self.res, &design, &view, &mut pane.touch);
                })?;
            }
            match next {
                Next::Frame => (self.player_pane.dirty, more) = (true, true),
                Next::After(seconds) => set_timer(WAKE_PLAYER, (seconds * 1000.0).ceil() as u32),
                Next::Never => {}
            }
        }
        self.moving = more;
        Ok(more)
    }

    fn set_reach(&mut self, reach: Reach) {
        if self.reach == Some(reach) {
            return;
        }
        self.reach = Some(reach);
        let scale = self.dpi / 96.0;
        let (width, height) = self.dock_pane.size;
        let screen = self.screen.0 as f32 / scale;
        let rest = self.dock.rest_area(screen, width);
        let area = match reach {
            Reach::All => Rect::new(0.0, 0.0, width, height),
            Reach::Panel => rest,
            Reach::Edge => Rect::new(rest.x, height - 2.0, rest.w, 2.0),
        };
        let px = |v: f32| (v * scale).round() as i32;
        // SAFETY: the system owns the region once it is set.
        unsafe {
            let region = CreateRectRgn(px(area.x), px(area.y), px(area.right()), px(area.bottom()));
            SetWindowRgn(self.dock_pane.hwnd, Some(region), false);
        }
    }

    /// Which app is in front, and whether it covers the dock.
    fn refresh_front(&mut self) {
        // SAFETY: plain query.
        let now = unsafe { GetForegroundWindow() };
        if !now.is_invalid() && apps::is_ours(now) {
            return;
        }
        let front = apps::front_window();
        if front != self.front || front.is_none() {
            self.front = front;
            self.front_name =
                front.map_or_else(|| "Desktop".to_owned(), |h| apps::name_of(&apps::identify(h)));
            follow_front(front);
        }
        let title = front.map(apps::title).unwrap_or_default();
        // "Page - Browser" next to "Browser" would say it twice.
        let ending = [format!(" - {}", self.front_name), format!(" — {}", self.front_name)];
        let title = ending.iter().find_map(|e| title.strip_suffix(e.as_str())).unwrap_or(&title);
        self.front_title = if title == self.front_name { String::new() } else { title.to_owned() };
        self.dock.front = front;
        (self.bar.dirty, self.dock_pane.dirty) = (true, true);
        self.refresh_cover();
        self.show();
    }

    fn refresh_cover(&mut self) {
        // SAFETY: plain query of a window handle that may be gone.
        let front = self.front.filter(|h| unsafe { !IsIconic(*h).as_bool() }).and_then(apps::bounds);
        let scale = self.dpi / 96.0;
        let half = self.dock.rest_width(self.screen.0 as f32 / scale) * scale / 2.0;
        (self.fullscreen, self.covered) = coverage(front, self.screen, half, (dock::HEIGHT - 70.0) * scale);
    }

    /// Matches open windows with the apps in the dock.
    fn refresh_tiles(&mut self) {
        let mut windows = apps::open_windows();
        let mut entries: Vec<(App, Vec<HWND>, bool)> = Vec::new();
        for app in &self.kept {
            entries.push((app.clone(), take(&mut windows, &app.identity), true));
        }
        let mut starting = HashMap::new();
        for tile in std::mem::take(&mut self.dock.tiles) {
            if let Tile::App { app, kept, starting: since, .. } = tile {
                starting.insert(app.launch.clone(), since);
                let known = self.kept.iter().any(|k| k.launch == app.launch);
                let open = if kept && known { Vec::new() } else { take(&mut windows, &app.identity) };
                if !open.is_empty() {
                    entries.push((app, open, false));
                }
            }
        }
        while let Some(first) = windows.first().map(|w| w.identity.clone()) {
            let app = apps::app_of(&first);
            let mut own = take(&mut windows, &first);
            if own.is_empty() {
                // A window that does not even match itself still gets a tile.
                own.push(windows.remove(0).hwnd);
            }
            entries.push((app, own, false));
        }
        let mut tiles = vec![Tile::Start];
        for (app, windows, kept) in entries {
            let picture = self.icons.entry(app.launch.clone()).or_insert_with(|| {
                let pixels = apps::icon(&app.launch, ICON)?;
                Picture::new(&self.gpu.target().ok()?, pixels.width, pixels.height, &pixels.data).ok()
            });
            let starting = starting.get(&app.launch).copied().flatten();
            tiles.push(Tile::App { picture: picture.clone(), app, windows, kept, starting });
        }
        tiles.extend([Tile::Music, Tile::Bin]);
        self.dock.tiles = tiles;
        self.dock_pane.dirty = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dock_makes_room_only_when_it_has_to() {
        let look = |left, top, right, bottom| {
            coverage(Some(RECT { left, top, right, bottom }), (1920, 1200), 260.0, 100.0)
        };
        assert_eq!(coverage(None, (1920, 1200), 260.0, 100.0), (false, false));
        assert_eq!(look(0, 0, 1920, 1200), (true, true), "a game or video");
        assert_eq!(look(0, 43, 1920, 1200), (false, true), "maximised below the bar");
        assert_eq!(look(0, 43, 600, 1200), (false, false), "beside the dock");
        assert_eq!(look(400, 200, 1400, 900), (false, false), "above the dock");
        assert_eq!(look(400, 200, 1400, 1150), (false, true), "reaching under the dock");
    }

    #[test]
    fn one_app_gets_all_its_windows_and_no_others() {
        let window = |number: usize, exe: &str| OpenWindow {
            hwnd: HWND(number as *mut _),
            identity: Identity { exe: exe.into(), id: None },
        };
        let mut windows = vec![window(1, "a"), window(2, "b"), window(3, "a")];
        let own = take(&mut windows, &Identity { exe: "a".into(), id: None });
        assert_eq!(own.iter().map(|hwnd| hwnd.0 as usize).collect::<Vec<_>>(), [1, 3]);
        assert_eq!(windows.len(), 1);
    }
}
