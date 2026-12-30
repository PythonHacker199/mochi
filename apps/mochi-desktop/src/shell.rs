//! The notch, the dock, the panel behind the taskbar and the widgets, and
//! everything that happens to them.
//!
//! All state is on one thread. It sleeps until Windows reports a change, and
//! only draws in a loop while something is moving.

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

use mochi_design::Preferences;
use mochi_design::prefs::Design;
use mochi_paint::{Canvas, Gpu, Rect, Resources, Surface, is_lost};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GetProcessHeap, HEAP_FLAGS, HeapCompact, SETPROCESSWORKINGSETSIZEEX_FLAGS, SetProcessWorkingSetSizeEx,
};
use windows::Win32::System::Threading::GetCurrentProcess;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::DragAcceptFiles;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};

use crate::apps::{self, Cover, Front};
use crate::backdrop::{Backdrop, Behind, Key};
use crate::counters::Wanted;
use crate::dock::{self, Dock};
use crate::effects::Effect;
use crate::facts::{self, Battery, Focus, Load, LoadMeter, Loudness, Now};
use crate::history::{self, History};
use crate::layout::{self, Outside, Screen, nearest_free};
use crate::media::{Bell, Media, Playing, Words};
use crate::mixer::{Mixer, Volume};
use crate::native;
use crate::notch::{self, Mode, Notch, Notice, Tab};
use crate::pc::{self, CityTime, Pc, PcMeter};
use crate::photos::Photos;
use crate::player::Next;
use crate::pocket::Pocket;
use crate::scenes::Scene;
use crate::settings::{self, Placed, Settings, TaskbarMode};
use crate::setups::SceneFile;
use crate::skins::Skin;
use crate::sound::Sound;
use crate::studio::Page;
use crate::studio::designer::Designer;
use crate::taskbar::{self, Taskbar};
use crate::touch::Touch;
use crate::tray;
use crate::wallpaper::{self, Wallpaper};
use crate::weather::Weather;
use crate::widgets::{self, Keep, Widget};

mod events;
mod gallery;
mod island;
mod music;
mod scenes;
use events::{listen, set_timer, tick_clock, window_proc};

const CLASS: PCWSTR = w!("MochiDesktop");
const TITLE: PCWSTR = w!("MOCHI");

const TRAY: u32 = WM_APP + 1;
const MEDIA: u32 = WM_APP + 2;
const FRONT: u32 = WM_APP + 3;
const BAR_MOVED: u32 = WM_APP + 4;
const NO_WALLPAPER: u32 = WM_APP + 6;
/// A forecast or a photo has arrived.
const ARRIVED: u32 = WM_APP + 7;
const GALLERY: u32 = WM_APP + 8;
const VOLUME: u32 = WM_APP + 9;
/// Sound comes out of another device now.
const SPEAKERS: u32 = WM_APP + 10;
/// The blurred wallpaper is ready.
const BACKDROP: u32 = WM_APP + 11;
/// The icons of the dock are ready.
const ICONS: u32 = WM_APP + 12;
/// Put everything of Windows back.
const RESET: u32 = WM_APP + 13;
/// Somebody uses the camera or the microphone, or does not any more.
const SIGNS: u32 = WM_APP + 14;
/// The Bluetooth devices were read.
const DEVICES: u32 = WM_APP + 15;
/// A copied picture is packed, and a picture of the screen is saved.
const PACKED: u32 = WM_APP + 16;
const CAPTURED: u32 = WM_APP + 17;
/// The icons in the notch are ready.
const WAKE: u32 = WM_APP + 18;
/// Take the keyboard for the notch, and give it back.
const TYPE: u32 = WM_APP + 19;
const UNTYPE: u32 = WM_APP + 20;

/// Timers. All belong to the hidden main window.
const WAKE_NOTCH: usize = 1;
const FRAME: usize = 4;
const CLOCK: usize = 5;
const NEXT_LINE: usize = 6;
const PLACE: usize = 7;
const DWELL: usize = 8;
const LEAVE: usize = 9;
const LOAD: usize = 10;
const REFRESH: usize = 11;
const FOCUS_DONE: usize = 13;
const PHOTO: usize = 14;
const WAKE_GALLERY: usize = 15;
const NOTICE: usize = 16;
const COPIED: usize = 17;
const SETTLE: usize = 18;
const DOCK_DWELL: usize = 19;
const DOCK_LEAVE: usize = 20;
const WAKE_PLAYER: usize = 21;
const WAKE_WORDS: usize = 22;
const WAKE_FULL: usize = 23;
const LOOK_FULL: usize = 25;
/// The music stopped a while ago.
const VERSE_REST: usize = 24;
/// The notch has left the screen, so the picture can be taken.
const CAPTURE: usize = 26;
const CAPTURE_AREA: usize = 27;
const GADGETS: usize = 28;
/// One for each widget, in the order of [`Widget::ALL`].
const WAKE_CARD: usize = 100;

/// How long a photo stays, in milliseconds.
const PHOTO_TIME: u32 = 5 * 60 * 1000;
/// How long the notch tells that something changed.
const NOTICE_TIME: u32 = 1800;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Notch,
    Dock,
    Widget(Widget),
    Gallery,
    /// The player and the lyrics of MusicVerse, and both on the whole screen.
    Player,
    Words,
    Full,
}

struct Pane {
    hwnd: HWND,
    surface: Option<Surface>,
    size: (u32, u32),
    dpi: f32,
    touch: Touch,
    dirty: bool,
    shown: bool,
    tracking: bool,
}

impl Pane {
    fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            surface: None,
            size: (0, 0),
            dpi: 96.0,
            touch: Touch::default(),
            dirty: true,
            shown: false,
            tracking: false,
        }
    }

    /// Moves and sizes the window, in pixels. `after` is the window in front of it.
    fn put(&mut self, gpu: &Gpu, at: (i32, i32), size: (i32, i32), after: Option<HWND>) -> Result<()> {
        let order = if after.is_some() { SET_WINDOW_POS_FLAGS(0) } else { SWP_NOZORDER };
        let flags = order | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
        // SAFETY: our own live window.
        unsafe { SetWindowPos(self.hwnd, after, at.0, at.1, size.0, size.1, flags)? };
        let size = (size.0.max(1) as u32, size.1.max(1) as u32);
        match self.surface.as_mut() {
            Some(surface) => surface.resize(size)?,
            None => {
                self.surface = Some(Surface::new(gpu, self.hwnd, size)?);
                self.dirty = true;
            }
        }
        if self.size != size {
            (self.size, self.dirty) = (size, true);
        }
        Ok(())
    }

    fn show(&mut self, visible: bool) {
        if self.shown != visible {
            (self.shown, self.dirty) = (visible, true);
            // SAFETY: our own live window.
            let _ = unsafe { ShowWindow(self.hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
        }
    }

    /// Draws if something changed.
    fn draw(
        &mut self,
        gpu: &Gpu,
        res: &Resources,
        design: &Design,
        paint: impl FnOnce(&Canvas, &mut Touch),
    ) -> Result<()> {
        if !self.shown || !self.dirty {
            return Ok(());
        }
        let Some(surface) = &self.surface else { return Ok(()) };
        self.dirty = false;
        surface.draw(gpu, res, design, self.dpi, |canvas| paint(canvas, &mut self.touch))
    }
}

struct Card {
    kind: Widget,
    pane: Pane,
    /// Without the shadow, in pixels.
    rect: RECT,
    /// The number of its screen, or `None` on the main one.
    screen: Option<u8>,
    /// There is room for it.
    fits: bool,
    keep: Keep,
}

struct Shell {
    res: Resources,
    gpu: Gpu,
    settings: Settings,
    file: PathBuf,
    design: Rc<Design>,
    /// The same for each look in [`Skin::ALL`].
    looks: Vec<Rc<Design>>,
    /// Whether the taskbar itself is dark.
    dark: bool,
    dpi: f32,
    /// The main screen in pixels.
    screen: (i32, i32),
    /// The part of it that is not for the taskbar.
    free: Rect,
    outside: Outside,
    /// The windows of other apps, from front to back.
    fronts: Vec<Front>,
    notch_pane: Pane,
    notch: Notch,
    /// The part of the notch's window that takes clicks, in pixels.
    reach: RECT,
    /// What the notch is telling right now.
    notice: Option<Notice>,
    mixer: Mixer,
    volume: Option<Volume>,
    pocket: Pocket,
    island: island::Island,
    /// Where the button was pressed, in DIPs.
    grip: (f32, f32),
    /// The last time a swipe changed the song.
    swiped: Option<Instant>,
    dock_pane: Pane,
    dock: Dock,
    /// The parts of the dock's window that exist.
    dock_reach: Vec<Rect>,
    /// Where on the dock the pointer took hold, and whether it moves.
    dock_grip: Option<((i32, i32), bool)>,
    /// What had no room, so it is told only once.
    told: Vec<String>,
    /// The panel behind the taskbar.
    plate: Pane,
    taskbar: Taskbar,
    cards: Vec<Card>,
    verse: music::Verse,
    gallery: Option<Box<gallery::Gallery>>,
    /// The scenes of the person, and the files they are in.
    scenes: Vec<SceneFile>,
    scene_files: Vec<PathBuf>,
    history: History,
    /// What was on the desk of the designer when the gallery was closed.
    desk: Option<(Designer, crate::studio::easel::Easel)>,
    /// The icon of the dock that is being moved to another place.
    sorting: Option<usize>,
    wallpaper: Option<Wallpaper>,
    backdrop: Backdrop,
    sound: Sound,
    /// The screen is off, or Windows saves energy.
    resting: (bool, bool),
    /// The widget that is being moved, and where on it the pointer is.
    drag: Option<(Widget, (i32, i32))>,
    media: Media,
    playing: Option<Playing>,
    words: Words,
    song: Option<String>,
    now: Now,
    battery: Option<Battery>,
    meter: LoadMeter,
    load: Load,
    pc_meter: PcMeter,
    pc: Pc,
    cities: Vec<CityTime>,
    weather: Weather,
    photos: Photos,
    loudness: Loudness,
    focus: Focus,
    cover: Cover,
    /// The same for the screen with the notch, and whether all screens are covered.
    notch_cover: Cover,
    all_covered: bool,
    last_frame: Instant,
    moving: bool,
}

thread_local! {
    /// The window procedure gets no user state, and everything is on one thread.
    static SHELL: RefCell<Option<Shell>> = const { RefCell::new(None) };
    /// The hidden window that owns the timers and the small icon.
    static MAIN: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static BAR: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static BAR_HOOK: Cell<HWINEVENTHOOK> = const { Cell::new(HWINEVENTHOOK(std::ptr::null_mut())) };
    /// Windows sends this message when Explorer has restarted.
    static TASKBAR: Cell<u32> = const { Cell::new(0) };
}

/// Runs `work` with the state. Windows can call back in the middle of our own
/// calls; such a message finds the state in use and gets `None`.
fn with<T>(work: impl FnOnce(&mut Shell) -> T) -> Option<T> {
    SHELL.with(|shell| shell.try_borrow_mut().ok()?.as_mut().map(work))
}

pub fn running() -> Option<HWND> {
    // SAFETY: the strings are static.
    unsafe { FindWindowW(CLASS, TITLE).ok() }
}

/// Asks the running MOCHI for something. Returns false if there is none.
fn ask_running(message: u32) -> bool {
    // SAFETY: posting a message to another window is always allowed to fail.
    running().is_some_and(|hwnd| unsafe { PostMessageW(Some(hwnd), message, WPARAM(0), LPARAM(0)) }.is_ok())
}

pub fn show_gallery() {
    ask_running(GALLERY);
}

/// Puts the taskbar and the settings of Windows back, also without a running MOCHI.
pub fn reset() {
    taskbar::heal();
    if !ask_running(RESET) {
        let file = settings::file();
        let mut settings = Settings::load(&file);
        settings.taskbar = TaskbarMode::Native;
        native::restore(&mut settings.windows_changed);
        if let Err(error) = settings.save(&file) {
            eprintln!("mochi-desktop: settings were not saved: {error}");
        }
    }
}

fn window(title: &str, extra: WINDOW_EX_STYLE) -> Result<HWND> {
    let style = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | extra;
    // SAFETY: the class is registered before the first call; the title outlives the call.
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let title = HSTRING::from(title);
        CreateWindowExW(style, CLASS, &title, WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)
    }
}

pub fn run() -> Result<()> {
    if running().is_some() {
        // Starting it again is what people do when they look for it.
        show_gallery();
        return Ok(());
    }
    // An older version may have left the taskbar cut.
    taskbar::heal();
    // SAFETY: standard set-up on the main thread; pointers are to locals or statics.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(window_proc),
            hInstance: GetModuleHandleW(None)?.into(),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassExW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let main = window("MOCHI", WINDOW_EX_STYLE(0))?;
        let notch = window("MOCHI notch", WS_EX_TOPMOST)?;
        let plate = window("MOCHI taskbar", WS_EX_TOPMOST | WS_EX_LAYERED | WS_EX_TRANSPARENT)?;
        let dock = window("MOCHI dock", WS_EX_TOPMOST)?;
        let player = window("MOCHI music", WINDOW_EX_STYLE(0))?;
        let words = window("MOCHI lyrics", WS_EX_LAYERED | WS_EX_TRANSPARENT)?;
        MAIN.set(main);
        TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));

        SHELL.set(Some(Shell::new(main, [notch, plate, dock, player, words])?));
        DragAcceptFiles(notch, true);
        DragAcceptFiles(dock, true);
        tray::add(main, TRAY);
        tick_clock();
        with(|s| {
            s.make_cards()?;
            s.place()?;
            s.refresh_cover();
            s.refresh_wallpaper();
            s.follow_clipboard();
            set_timer(SETTLE, 3000);
            Ok::<(), windows::core::Error>(())
        })
        .transpose()?;
        listen();
        // The first start of this version shows what there is.
        let new = with(|s| !std::mem::replace(&mut s.settings.welcomed, true));
        if new == Some(true) {
            with(|s| s.save());
            gallery::open();
        }
    }

    let mut message = MSG::default();
    loop {
        // SAFETY: the usual message loop; the out pointer is to a local.
        while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() } {
            if message.message == WM_QUIT {
                return if message.wParam.0 == 0 { Ok(()) } else { Err(E_FAIL.into()) };
            }
            // SAFETY: `message` was filled in above.
            unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
        }
        if frame() {
            // Wait for the screen, and draw at most about 60 times a second.
            let started = Instant::now();
            // SAFETY: no arguments.
            while unsafe { DwmFlush() }.is_ok() && started.elapsed().as_millis() < 12 {}
        } else {
            // SAFETY: no arguments.
            let _ = unsafe { WaitMessage() };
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

fn looks(design: &Design) -> Vec<Rc<Design>> {
    Skin::ALL.iter().map(|skin| Rc::new(skin.design(design))).collect()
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

/// The window that shows the desktop icons.
fn desktop() -> Option<HWND> {
    // SAFETY: plain searches with static names.
    unsafe {
        let has_icons = |hwnd: HWND| FindWindowExW(Some(hwnd), None, w!("SHELLDLL_DefView"), None).is_ok();
        let main = FindWindowW(w!("Progman"), None).ok()?;
        if has_icons(main) {
            return Some(main);
        }
        let mut last = None;
        while let Ok(next) = FindWindowExW(None, last, w!("WorkerW"), None) {
            if has_icons(next) {
                return Some(next);
            }
            last = Some(next);
        }
        Some(main)
    }
}

/// Which parts of one of our own windows can be seen and clicked, in pixels.
fn shape(hwnd: HWND, parts: &[Rect]) {
    // SAFETY: our own window; the system owns the region once it is set.
    unsafe {
        let all = CreateRectRgn(0, 0, 0, 0);
        for part in parts {
            let [l, t, r, b] = [part.x, part.y, part.right(), part.bottom()].map(|v| v.round() as i32);
            let one = CreateRectRgn(l, t, r, b);
            CombineRgn(Some(all), Some(all), Some(one), RGN_OR);
            let _ = DeleteObject(one.into());
        }
        SetWindowRgn(hwnd, Some(all), false);
    }
}

impl Shell {
    fn new(main: HWND, [notch, plate, dock, player, words]: [HWND; 5]) -> Result<Self> {
        let file = settings::file();
        let settings = Settings::load(&file);
        let res = Resources::new()?;
        let design = Preferences { theme: settings.theme, ..Default::default() }.resolve(system_animations());
        let mut taskbar = Taskbar::default();
        BAR.set(taskbar.look_again().unwrap_or_default());
        let mixer = Mixer::new(Bell::new(main, VOLUME), Bell::new(main, SPEAKERS));
        Ok(Self {
            gpu: Gpu::new(&res)?,
            res,
            looks: looks(&design),
            design: Rc::new(design),
            dark: taskbar::windows_is_dark(),
            dpi: 96.0,
            screen: (1, 1),
            free: Rect::new(0.0, 0.0, 1.0, 1.0),
            outside: Outside::read(),
            fronts: Vec::new(),
            notch_pane: Pane::new(notch),
            notch: Notch::default(),
            reach: RECT::default(),
            notice: None,
            volume: mixer.volume(),
            mixer,
            pocket: Pocket::with_pins(&settings.own.pins),
            island: island::Island::new(main, &settings),
            grip: (0.0, 0.0),
            swiped: None,
            dock_pane: Pane::new(dock),
            dock: Dock::new(Bell::new(main, ICONS)),
            dock_reach: Vec::new(),
            dock_grip: None,
            told: Vec::new(),
            plate: Pane::new(plate),
            taskbar,
            cards: Vec::new(),
            verse: music::Verse::new(player, words),
            gallery: None,
            scenes: Vec::new(),
            scene_files: Vec::new(),
            history: History::load(file.with_file_name("history.toml")),
            desk: None,
            sorting: None,
            wallpaper: None,
            backdrop: Backdrop::new(Bell::new(main, BACKDROP)),
            sound: Sound::start(),
            resting: (false, false),
            drag: None,
            media: Media::start(main, MEDIA, settings.lyrics_online, file.with_file_name("lyrics")),
            playing: None,
            words: Words::default(),
            song: None,
            now: Now::default(),
            battery: None,
            meter: LoadMeter::default(),
            load: Load::default(),
            pc_meter: PcMeter::default(),
            pc: Pc::default(),
            cities: Vec::new(),
            weather: Weather::start(Bell::new(main, ARRIVED)),
            photos: Photos::new(Bell::new(main, ARRIVED)),
            loudness: Loudness::default(),
            focus: Focus::of(settings.focus_minutes),
            cover: Cover::default(),
            notch_cover: Cover::default(),
            all_covered: false,
            last_frame: Instant::now(),
            moving: false,
            settings,
            file,
        })
    }

    fn pane(&mut self, kind: Kind) -> Option<&mut Pane> {
        match kind {
            Kind::Notch => Some(&mut self.notch_pane),
            Kind::Dock => Some(&mut self.dock_pane),
            Kind::Gallery => self.gallery.as_mut().map(|gallery| &mut gallery.pane),
            Kind::Player => Some(&mut self.verse.player),
            Kind::Words => Some(&mut self.verse.words),
            Kind::Full => self.verse.full.as_mut(),
            Kind::Widget(kind) => self.cards.iter_mut().find(|c| c.kind == kind).map(|c| &mut c.pane),
        }
    }

    fn kind(&self, hwnd: HWND) -> Option<Kind> {
        if hwnd == self.notch_pane.hwnd {
            return Some(Kind::Notch);
        }
        if hwnd == self.dock_pane.hwnd {
            return Some(Kind::Dock);
        }
        if self.gallery.as_ref().is_some_and(|gallery| gallery.pane.hwnd == hwnd) {
            return Some(Kind::Gallery);
        }
        if hwnd == self.verse.player.hwnd {
            return Some(Kind::Player);
        }
        if hwnd == self.verse.words.hwnd {
            return Some(Kind::Words);
        }
        if self.verse.full.as_ref().is_some_and(|full| full.hwnd == hwnd) {
            return Some(Kind::Full);
        }
        self.cards.iter().find(|card| card.pane.hwnd == hwnd).map(|card| Kind::Widget(card.kind))
    }

    fn redraw_all(&mut self) {
        (self.notch_pane.dirty, self.plate.dirty, self.dock_pane.dirty) = (true, true, true);
        self.verse.dirty();
        self.redraw_cards(|_| true);
    }

    fn redraw_cards(&mut self, which: impl Fn(Widget) -> bool) {
        // The gallery shows samples of them. Its small pictures of whole desktops stay.
        self.animate_gallery();
        self.cards.iter_mut().filter(|card| which(card.kind)).for_each(|card| card.pane.dirty = true);
    }

    /// Keeps what was used for the first page of the gallery, if the person wants that.
    fn remember(&mut self, kind: history::Kind, value: String) {
        if self.settings.remember && !value.is_empty() {
            self.history.add(kind, value, &self.now);
        }
    }

    fn save(&self) {
        if let Err(error) = self.settings.save(&self.file) {
            eprintln!("mochi-desktop: settings were not saved: {error}");
        }
    }

    /// Creates and removes widget windows until they match the settings.
    fn make_cards(&mut self) -> Result<()> {
        let wanted: Vec<Widget> = self.settings.widgets.iter().map(|w| w.kind).collect();
        let (keep, gone): (Vec<_>, Vec<_>) =
            std::mem::take(&mut self.cards).into_iter().partition(|card| wanted.contains(&card.kind));
        self.cards = keep;
        for card in gone {
            let hwnd = card.pane.hwnd;
            drop(card);
            // SAFETY: our own window, and nothing draws in it any more.
            let _ = unsafe { DestroyWindow(hwnd) };
        }
        for kind in wanted {
            if !self.cards.iter().any(|card| card.kind == kind) {
                let hwnd = window(&format!("MOCHI widget {}", kind.label()), WINDOW_EX_STYLE(0))?;
                let (pane, keep) = (Pane::new(hwnd), Keep::default());
                self.cards.push(Card { kind, pane, rect: RECT::default(), screen: None, fits: true, keep });
            }
        }
        if self.measures() {
            self.measure();
            set_timer(LOAD, 600);
        }
        self.refresh_own();
        self.refresh_sound();
        self.refresh_backdrop();
        Ok(())
    }

    fn has(&self, kind: Widget) -> bool {
        self.any(|other| other == kind)
    }

    fn any(&self, which: impl Fn(Widget) -> bool) -> bool {
        self.cards.iter().any(|card| which(card.kind))
    }

    /// Whether anything shows readings from this PC.
    fn measures(&self) -> bool {
        self.gallery.is_some() || self.any(Widget::measures) || self.notch_measures()
    }

    /// The open notch shows this PC.
    fn notch_measures(&self) -> bool {
        self.notch.mode == Mode::Open && matches!(self.notch.tab, Tab::Home | Tab::Pc)
    }

    fn measure(&mut self) {
        self.load = self.meter.read();
        let every = self.settings.measure.milliseconds() as f32 / 1000.0;
        let mut wanted = Wanted::default();
        let page = self.gallery.as_ref().map(|gallery| (gallery.studio.page, gallery.studio.group));
        let shown = page == Some((Page::Widgets, widgets::Group::Pc));
        let cards = self.cards.iter().map(|card| card.kind);
        for kind in cards.chain(Widget::ALL.into_iter().filter(|_| shown)) {
            let own = kind.wants();
            wanted.graphics |= own.graphics;
            wanted.drives |= own.drives;
            wanted.heat |= own.heat;
        }
        self.pc_meter.read(&mut self.pc, every, wanted);
    }

    /// Gets what the widgets with personal content need, and only for those.
    fn refresh_own(&mut self) {
        let city = if self.any(Widget::forecasts) { self.settings.own.city.as_str() } else { "" };
        self.weather.follow(city);
        if self.has(Widget::Photo) {
            if self.photos.open(&self.settings.own.photos) {
                set_timer(PHOTO, PHOTO_TIME);
            }
        } else {
            self.photos.open("");
        }
        if self.has(Widget::World) {
            self.cities = pc::city_times(&self.settings.own.cities);
        }
    }

    /// Nobody can see the desktop.
    fn hidden(&self) -> bool {
        let lyrics = self.is_opaque() && self.outside.screens.len() < 2;
        self.all_covered || self.resting.0 || lyrics
    }

    /// Listens to the sound of the PC only while something on the desktop moves with it.
    fn refresh_sound(&self) {
        let wallpaper = wallpaper::Source::read(&self.settings.wallpaper)
            == Some(wallpaper::Source::Scene(Scene::Sound))
            && !self.saving();
        let desktop = !self.hidden() && (wallpaper || self.any(Widget::listens));
        self.sound.want(desktop || self.verse_listens());
    }

    /// The wallpaper stands still to save energy, or for a game.
    fn saving(&self) -> bool {
        self.settings.gaming
            || self.resting.1
            || (!self.settings.wallpaper_on_battery && self.battery.is_some_and(|b| !b.charging))
    }

    fn skin(&self, kind: Widget) -> Skin {
        let own = self.settings.widgets.iter().find(|w| w.kind == kind).and_then(|w| w.skin);
        own.unwrap_or(self.settings.skin)
    }

    /// What a widget is made of.
    fn effect(&self, kind: Widget) -> Effect {
        let own = self.settings.widgets.iter().find(|w| w.kind == kind).and_then(|w| w.effect);
        own.unwrap_or(self.settings.effect)
    }

    fn looks_through(&self, kind: Widget) -> bool {
        self.skin(kind).material(self.effect(kind)).looks_through()
    }

    fn look(&self, skin: Skin) -> Rc<Design> {
        let index = Skin::ALL.iter().position(|other| *other == skin).unwrap_or(0);
        self.looks[index].clone()
    }

    /// The notch is there, or comes back after a full-screen app.
    fn has_notch(&self) -> bool {
        self.settings.notch && !self.settings.gaming
    }

    /// Where the notch is. While its screen is not connected, that is the main one.
    fn notch_screen(&self) -> Option<&Screen> {
        self.outside.numbered(self.settings.notch_screen).or(self.outside.screens.first())
    }

    /// The place of the closed notch, in pixels. Nothing else goes there.
    fn notch_place(&self) -> Option<Rect> {
        let screen = self.notch_screen().filter(|_| self.has_notch())?;
        let (free, area) = (screen.free, widgets::notch_area((screen.free.w, 0.0), 1.0 / screen.scale));
        Some(Rect { x: free.x + area.x, y: free.y, ..area })
    }

    /// Only the height ever changes, so what is shown stays where it is.
    fn place_notch(&mut self) -> Result<()> {
        let Some((free, scale)) = self.notch_screen().map(|screen| (screen.free, screen.scale)) else {
            return Ok(());
        };
        let px = |v: f32| (v * scale) as i32;
        let size = (px(notch::SIZE.0), px(self.notch.room()));
        let x = free.x + (free.w - size.0 as f32) / 2.0;
        self.notch_pane.dpi = scale * 96.0;
        self.notch_pane.put(&self.gpu, (x as i32, free.y as i32), size, None)
    }

    /// Some time after the last big change, gives back the memory that was only
    /// needed to start, to open something or to move.
    fn settle(&mut self) {
        if self.gallery.is_some() || self.notch.mode == Mode::Open {
            return set_timer(SETTLE, 3000);
        }
        // A song would need all of it again for the next line.
        if !self.moving {
            self.gpu.trim();
        }
        // SAFETY: our own process; Windows brings back whatever is needed again.
        unsafe {
            if let Ok(heap) = GetProcessHeap() {
                HeapCompact(heap, HEAP_FLAGS(0));
            }
            let _ = SetProcessWorkingSetSizeEx(
                GetCurrentProcess(),
                usize::MAX,
                usize::MAX,
                SETPROCESSWORKINGSETSIZEEX_FLAGS(0),
            );
        }
    }

    /// Puts all windows where they belong and shows them. The taskbar and its place
    /// come first, then the notch, the dock and the widgets.
    fn place(&mut self) -> Result<()> {
        self.outside = Outside::read();
        // Between two screens there is none for a moment. Windows tells when it is there.
        let Some(main) = self.outside.screens.first() else { return Ok(()) };
        self.dpi = main.scale * 96.0;
        self.screen = (main.whole.w as i32, main.whole.h as i32);
        self.free = main.free;
        self.place_notch()?;
        let mut crowded = Vec::new();
        if !self.place_dock()? {
            crowded.push("the dock".to_owned());
        }
        crowded.extend(self.place_cards()?);
        crowded.extend(self.place_verse()?);
        self.tell_crowded(crowded);
        self.refresh_taskbar()?;
        self.redraw_all();
        Ok(())
    }

    /// Says once what had to be hidden because there is no room for it.
    fn tell_crowded(&mut self, crowded: Vec<String>) {
        if crowded.iter().any(|name| !self.told.contains(name)) {
            let text = format!(
                "Hidden for now: {}. It comes back when there is room, for example with smaller widgets.",
                crowded.join(", ")
            );
            tray::say(MAIN.get(), "Not enough room", &text);
        }
        self.told = crowded;
    }

    fn dock_screen(&self) -> Option<&Screen> {
        self.outside.screen(&self.settings.dock.screen)
    }

    /// Returns false if the dock should be there but has no room.
    fn place_dock(&mut self) -> Result<bool> {
        if self.settings.taskbar != TaskbarMode::WithDock || self.settings.gaming {
            self.dock.rest();
            self.dock_pane.show(false);
            self.dock_pane.surface = None;
            return Ok(true);
        }
        let Some(screen) = self.dock_screen() else { return Ok(true) };
        let (scale, options) = (screen.scale, &self.settings.dock);
        let notch = self.notch_place();
        let mut spot = dock::arrange(screen.free, notch, options, options.items.len() + 1, scale);
        if let Some(spot) = &mut spot {
            spot.mind(screen.hidden_bar);
        }
        self.dock.spot = spot;
        if let Some(spot) = spot {
            let r = spot.window(scale);
            self.dock_pane.dpi = scale * 96.0;
            self.dock_pane.put(&self.gpu, (r.x as i32, r.y as i32), (r.w as i32, r.h as i32), None)?;
            self.dock_pane.dirty = true;
            self.dock.read(&self.settings.dock);
        }
        self.refresh_dock();
        Ok(spot.is_some())
    }

    /// Decides whether the dock is out, tucked away or gone.
    fn refresh_dock(&mut self) {
        let Some((spot, screen)) = self.dock.spot.zip(self.dock_screen()) else {
            return self.dock_pane.show(false);
        };
        let full = self.is_under_lyrics(Some(screen))
            || apps::cover(&self.fronts, screen.whole, screen.free.y, 0.0).full;
        let covered = apps::covered(&self.fronts, spot.panel);
        let used = self.dock.called || self.dock_grip.is_some() || self.dock_pane.touch.pointer.is_some();
        // The pointer on the thin line does not count: it may only pass by.
        let used = used && !(self.dock.tucked() && !self.dock.called);
        let wanted = !full && (used || spot.rests_out(self.settings.dock.hiding, covered));
        if self.dock.wanted != wanted {
            (self.dock.wanted, self.dock_pane.dirty) = (wanted, true);
        }
        let visible = wanted || spot.has_lip || !self.dock.tucked();
        self.dock_pane.show(!full && visible);
    }

    /// Returns the widgets that have no room.
    fn place_cards(&mut self) -> Result<Vec<String>> {
        let mut taken: Vec<Rect> = self.notch_place().into_iter().chain(self.dock_place()).collect();
        // Those with a place first, so new ones go around them.
        let mut order: Vec<usize> = (0..self.settings.widgets.len()).collect();
        order.sort_by_key(|index| {
            let widget = &self.settings.widgets[*index];
            widget.at.is_none() && widget.spot.is_none()
        });
        let mut crowded = Vec::new();
        for index in order {
            let placed = self.settings.widgets[index];
            let Placed { kind, at, .. } = placed;
            // While its screen is not connected, it is a guest on the main one. Its own
            // place stays saved, for when the screen is back.
            let home = self.outside.numbered(placed.screen);
            let guest = home.is_none();
            let Some(screen) = home.or(self.outside.screens.first()) else { continue };
            let (free, number) = (screen.free, placed.screen.filter(|_| !guest));
            let at = at.filter(|_| !guest);
            let wanted = placed.spot.filter(|_| !guest);
            // Each one can have a size of its own.
            let dpi = screen.scale * 96.0 * placed.scale(self.settings.widget_size);
            let scale = dpi / 96.0;
            let px = |v: f32| (v * scale).round();
            let dips = |r: Rect| Rect::new(r.x / scale, r.y / scale, r.w / scale, r.h / scale);
            let (w, h) = kind.size();
            let card = Rect::new(0.0, 0.0, px(w), px(h));
            let gap = px(widgets::GAP);
            let spot = match at {
                // A saved place may be taken by now, or outside a screen that became
                // smaller. It stays saved, for when the old screen is back.
                Some((x, y)) => nearest_free(Rect { x: x as f32, y: y as f32, ..card }, &taken, free, gap),
                // A scene said where: the same part of any screen.
                None if wanted.is_some() => {
                    let (x, y) = wanted.unwrap_or_default();
                    let part = |v: u16, room: f32| (room * f32::from(v) / 10_000.0).round();
                    let (x, y) = (free.x + part(x, free.w - card.w), free.y + part(y, free.h - card.h));
                    let spot = nearest_free(Rect { x, y, ..card }, &taken, free, gap);
                    self.settings.widgets[index].at = spot.map(|(x, y)| (x as i32, y as i32));
                    spot
                }
                None => {
                    let others: Vec<Rect> = taken.iter().map(|r| dips(*r)).collect();
                    let spot = widgets::free_spot_in((w, h), &others, dips(free));
                    let spot = spot.map(|(x, y)| (px(x), px(y))).or_else(|| {
                        nearest_free(Rect { x: free.right(), y: free.y, ..card }, &taken, free, gap)
                    });
                    if !guest {
                        self.settings.widgets[index].at = spot.map(|(x, y)| (x as i32, y as i32));
                    }
                    spot
                }
            };
            let margin = px(widgets::MARGIN) as i32;
            let Some(slot) = self.cards.iter_mut().find(|card| card.kind == kind) else { continue };
            slot.fits = spot.is_some();
            let Some((x, y)) = spot else {
                crowded.push(kind.label().to_owned());
                continue;
            };
            taken.push(Rect { x, y, ..card });
            let (x, y, width, height) = (x as i32, y as i32, card.w as i32, card.h as i32);
            slot.rect = RECT { left: x, top: y, right: x + width, bottom: y + height };
            slot.screen = number;
            slot.pane.dpi = dpi;
            let size = (width + margin * 2, height + margin * 2);
            slot.pane.put(&self.gpu, (x - margin, y - margin), size, None)?;
        }
        self.sink();
        Ok(crowded)
    }

    /// The place that belongs to the dock, also while it is tucked away.
    fn dock_place(&self) -> Option<Rect> {
        self.dock.spot.map(|spot| spot.panel)
    }

    /// Keeps the widgets directly in front of the desktop: behind all other
    /// windows, and still visible after Windows+D.
    fn sink(&self) {
        let Some(desktop) = desktop() else { return };
        let mut own: Vec<HWND> = self.cards.iter().map(|card| card.pane.hwnd).collect();
        if !self.settings.verse.front {
            own.extend([self.verse.words.hwnd, self.verse.player.hwnd]);
        }
        for one in &own {
            // SAFETY: plain queries and a move of our own window.
            unsafe {
                let mut above = GetWindow(desktop, GW_HWNDPREV).ok();
                let mut placed = false;
                while let Some(hwnd) = above.filter(|hwnd| own.contains(hwnd)) {
                    placed |= hwnd == *one;
                    above = GetWindow(hwnd, GW_HWNDPREV).ok();
                }
                if !placed {
                    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
                    let _ = SetWindowPos(*one, Some(above.unwrap_or(HWND_TOP)), 0, 0, 0, 0, flags);
                }
            }
        }
    }

    /// Shows or hides each window. A full-screen app gets the whole screen.
    fn show(&mut self) {
        let full = self.cover.full || self.is_under_lyrics(self.outside.screens.first());
        let notch = !self.is_under_lyrics(self.notch_screen());
        self.notch_pane.show(self.has_notch() && !self.notch_cover.full && notch);
        let plate = self.settings.taskbar == TaskbarMode::Enhanced && self.outside.windows_11;
        self.plate.show(plate && self.taskbar.shown && !full);
        self.cards.iter_mut().for_each(|card| card.pane.show(card.fits));
        self.refresh_dock();
        self.show_verse();
    }

    /// Puts the panel behind the taskbar. The taskbar itself is only looked at.
    fn refresh_taskbar(&mut self) -> Result<()> {
        let scale = self.dpi / 96.0;
        let whole = Rect::new(0.0, 0.0, self.screen.0 as f32, self.screen.1 as f32);
        let moved = self.taskbar.follow(whole, scale);
        let bar = self.taskbar.hwnd().filter(|_| self.taskbar.shown);
        if self.settings.taskbar != TaskbarMode::Enhanced {
            self.plate.show(false);
            self.plate.surface = None;
        } else if let Some(hwnd) = bar {
            let rect = self.taskbar.rect;
            let size = (rect.right - rect.left, rect.bottom - rect.top);
            self.plate.dpi = self.dpi;
            self.plate.dirty |= moved;
            self.plate.put(&self.gpu, (rect.left, rect.top), size, Some(hwnd))?;
        }
        self.show();
        Ok(())
    }

    /// The graphics device was lost: make everything on it again.
    fn rebuild(&mut self) -> Result<()> {
        self.notch.player.forget();
        self.island.quick.forget();
        (self.notch_pane.surface, self.plate.surface, self.dock_pane.surface) = (None, None, None);
        self.dock.forget();
        self.verse.forget();
        for card in &mut self.cards {
            card.keep.forget();
            card.pane.surface = None;
        }
        self.backdrop.forget();
        self.gpu = Gpu::new(&self.res)?;
        self.backdrop.refresh(&self.gpu);
        if let Some(gallery) = &mut self.gallery {
            gallery.studio.forget();
            gallery.pane.surface = None;
            gallery.pane.surface = Some(Surface::new(&self.gpu, gallery.pane.hwnd, gallery.pane.size)?);
        }
        self.place()
    }

    fn frame(&mut self) -> Result<bool> {
        let now = Instant::now();
        // After a rest the clock would jump, so a new movement starts at one frame.
        let elapsed = if self.moving { (now - self.last_frame).as_secs_f32() * 1000.0 } else { 8.0 };
        self.last_frame = now;
        let design = self.design.clone();
        let (gpu, res) = (&self.gpu, &self.res);
        let mut more = false;

        let (scale, dark) = (self.dpi / 96.0, self.dark);
        let settings = &self.settings;
        let style = taskbar::Style {
            look: settings.bar_look(),
            color: settings.bar_color,
            solid: settings.bar_solid,
        };
        let bar = self.taskbar.rect;
        let behind = self.backdrop.behind(self.around(None, (bar.left, bar.top), scale));
        let bar = layout::rect(bar);
        let bar = Rect::new(0.0, 0.0, bar.w / scale, bar.h / scale);
        self.plate.draw(gpu, res, &design, |canvas, _| {
            taskbar::draw(canvas, &design, bar, dark, style, behind.as_ref());
        })?;

        if self.dock_pane.shown && self.dock_pane.dirty {
            let sliding = self.dock.step(&design, self.settings.dock.pace, self.resting.1, elapsed);
            let scale = self.dock_pane.dpi / 96.0;
            let window = self.dock.spot.map_or(Rect::default(), |spot| spot.window(scale));
            let number = self.dock_screen().filter(|screen| !screen.main).map(Screen::number);
            let (origin, options) = ((window.x as i32, window.y as i32), &self.settings.dock);
            let effect = self.settings.bar_effect;
            let whole = self.around(number, origin, scale);
            let behind = if self.knows_wall(number) { self.backdrop.behind(whole) } else { None };
            let dock = &mut self.dock;
            self.dock_pane.draw(gpu, res, &design, |canvas, touch| {
                dock.draw(canvas, &design, options, effect, behind.as_ref(), scale, touch);
            })?;
            (self.dock_pane.dirty, more) = (sliding, sliding);
            self.set_dock_reach();
            if !sliding {
                self.refresh_dock();
            }
        }

        if self.notch_pane.shown && self.notch_pane.dirty {
            self.place_notch()?;
            let (gpu, res) = (&self.gpu, &self.res);
            let playing = self.playing.as_ref().is_some_and(|p| p.playing);
            let view = notch::View {
                settings: &self.settings,
                now: &self.now,
                battery: self.battery,
                focus: &self.focus,
                song: self.song.as_deref(),
                playing: self.playing.as_ref(),
                words: &self.words,
                loudness: if playing { self.loudness.read() } else { 0.0 },
                elapsed,
                notice: self.notice.as_ref(),
                volume: self.volume,
                apps: &self.mixer.apps,
                pocket: &self.pocket,
                load: self.load,
                pc: &self.pc,
                weather: &self.weather.now(),
                extra: self.island.extra(&self.settings),
            };
            let mut next = Next::Never;
            let notch = &mut self.notch;
            self.notch_pane.draw(gpu, res, &design, |canvas, touch| {
                next = notch.draw(canvas, res, &design, &view, touch);
            })?;
            match next {
                Next::Frame => (self.notch_pane.dirty, more) = (true, true),
                Next::After(seconds) => set_timer(WAKE_NOTCH, (seconds * 1000.0).ceil() as u32),
                Next::Never => {}
            }
        }

        // Behind a maximised window nobody sees the widgets.
        if !self.hidden() {
            // The cards are taken out, so the rest can be shown on them.
            let mut cards = std::mem::take(&mut self.cards);
            let drawn = self.draw_cards(&mut cards, elapsed);
            self.cards = cards;
            more |= drawn?;
        }
        more |= self.draw_verse(elapsed)?;
        if let Some(mut gallery) = self.gallery.take() {
            let drawn = self.draw_gallery(&mut gallery);
            self.gallery = Some(gallery);
            drawn?;
        }
        self.set_reach();
        // Closing has ended, so there is less to hold.
        let high = self.notch.room() * self.notch_pane.dpi / 96.0;
        if !more && self.notch_pane.shown && high + 1.0 < self.notch_pane.size.1 as f32 {
            (self.notch_pane.dirty, more) = (true, true);
            set_timer(SETTLE, 3000);
        }
        self.moving = more;
        Ok(more)
    }

    fn view(&self, elapsed: f32) -> widgets::View<'_> {
        widgets::View {
            now: &self.now,
            battery: self.battery,
            load: self.load,
            focus: &self.focus,
            playing: self.playing.as_ref(),
            words: &self.words,
            style: self.settings.style(),
            elapsed,
            own: &self.settings.own,
            pc: &self.pc,
            cities: &self.cities,
            weather: self.weather.now(),
            photo: self.photos.current(),
            bands: self.sound.bands(),
        }
    }

    fn draw_cards(&self, cards: &mut [Card], elapsed: f32) -> Result<bool> {
        if !cards.iter().any(|card| card.pane.dirty) {
            return Ok(false);
        }
        let view = self.view(elapsed);
        let mut more = false;
        for card in cards {
            let (kind, keep, skin) = (card.kind, &mut card.keep, self.skin(card.kind));
            let design = self.look(skin);
            let mut next = Next::Never;
            let scale = card.pane.dpi / 96.0;
            let margin = (widgets::MARGIN * scale).round() as i32;
            let origin = (card.rect.left - margin, card.rect.top - margin);
            let behind = self.behind(card.screen, origin, scale);
            let panel = widgets::Panel { skin, effect: self.effect(kind), behind: behind.as_ref() };
            card.pane.draw(&self.gpu, &self.res, &design, |canvas, touch| {
                next = widgets::draw(kind, &panel, canvas, &self.res, &design, &view, keep, touch);
            })?;
            match next {
                Next::Frame => (card.pane.dirty, more) = (true, true),
                Next::After(seconds) => {
                    let index = Widget::ALL.iter().position(|other| *other == kind).unwrap_or(0);
                    set_timer(WAKE_CARD + index, (seconds * 1000.0).ceil() as u32);
                }
                Next::Never => {}
            }
        }
        Ok(more)
    }

    /// A whole screen on the canvas of a window at `origin` (in pixels).
    fn around(&self, screen: Option<u8>, origin: (i32, i32), scale: f32) -> Rect {
        let main = Rect::new(0.0, 0.0, self.screen.0 as f32, self.screen.1 as f32);
        let whole = self.outside.numbered(screen).map_or(main, |screen| screen.whole);
        Rect::new(
            (whole.x - origin.0 as f32) / scale,
            (whole.y - origin.1 as f32) / scale,
            whole.w / scale,
            whole.h / scale,
        )
    }

    /// Only the wallpaper of the main screen is known, and so are screens that show the same.
    fn knows_wall(&self, screen: Option<u8>) -> bool {
        screen.is_none_or(|number| !self.settings.walls.iter().any(|wall| wall.screen == number))
    }

    fn behind(&self, screen: Option<u8>, origin: (i32, i32), scale: f32) -> Option<Behind<'_>> {
        self.backdrop.behind(self.around(screen, origin, scale)).filter(|_| self.knows_wall(screen))
    }

    /// Only the notch itself takes clicks, not the empty window around it.
    fn set_reach(&mut self) {
        let scale = self.notch_pane.dpi / 96.0;
        let r = self.notch.rect();
        let px = |v: f32| (v * scale).round() as i32;
        let (left, right) = (px(r.x - 14.0), px(r.right() + 14.0));
        let reach = RECT {
            left,
            top: 0,
            right,
            bottom: px(r.bottom() + if self.settings.notch_glow { 6.0 } else { 0.0 }) + 1,
        };
        if self.reach != reach {
            self.reach = reach;
            shape(self.notch_pane.hwnd, &[layout::rect(reach)]);
        }
    }

    /// Only the dock itself takes clicks, and nothing of it is ever on the taskbar.
    fn set_dock_reach(&mut self) {
        let Some((spot, screen)) = self.dock.spot.zip(self.dock_screen()) else { return };
        let window = spot.window(screen.scale);
        let parts = self.dock.reach(screen.free, screen.scale).into_iter();
        let parts: Vec<_> =
            parts.map(|part| Rect { x: part.x - window.x, y: part.y - window.y, ..part }).collect();
        if self.dock_reach != parts {
            shape(self.dock_pane.hwnd, &parts);
            self.dock_reach = parts;
        }
    }

    /// What the windows of other apps cover.
    fn refresh_cover(&mut self) {
        self.fronts = apps::windows();
        let whole = Rect::new(0.0, 0.0, self.screen.0 as f32, self.screen.1 as f32);
        let cover = apps::cover(&self.fronts, whole, self.free.y, 34.0 * self.dpi / 96.0);
        let over =
            |screen: &Screen| apps::cover(&self.fronts, screen.whole, screen.free.y, 34.0 * screen.scale);
        let notch = self.notch_screen().map_or(cover, over);
        let mut covers = self.outside.screens.iter().map(over);
        let all = covers.all(|cover| cover.desktop || cover.full) && !self.outside.screens.is_empty();
        if self.dock.wants_running() && self.dock.running.refresh() {
            self.dock_pane.dirty = true;
        }
        if (cover, notch, all) != (self.cover, self.notch_cover, self.all_covered) {
            (self.cover, self.notch_cover, self.all_covered) = (cover, notch, all);
            self.show();
            if self.notch.mode != Mode::Open {
                self.rest_notch();
            }
            self.refresh_wallpaper();
        } else {
            self.refresh_dock();
            self.show_verse();
        }
        self.step_back();
    }

    /// Starts, changes, pauses or removes the moving wallpaper.
    fn refresh_wallpaper(&mut self) {
        self.refresh_sound();
        self.refresh_backdrop();
        let settings = &self.settings;
        let source = wallpaper::Source::read(&settings.wallpaper);
        let walls: Vec<_> = settings
            .walls
            .iter()
            .filter_map(|wall| Some((wall.screen, wallpaper::Source::read(&wall.wallpaper)?)))
            .collect();
        let wish = wallpaper::Wish {
            source,
            walls,
            design: Design::clone(&self.design),
            still: self.hidden() || self.saving(),
            fit: settings.wallpaper_fit,
            keep: settings.wallpaper_keep,
            smooth: settings.smooth,
        };
        // Screens without anything of MOCHI's keep their wallpaper from Windows.
        if !self.outside.screens.iter().any(|s| wish.on(s.number(), s.main).is_some()) {
            self.wallpaper = None;
            return;
        }
        match &self.wallpaper {
            Some(wallpaper) => wallpaper.change(wish),
            None => {
                self.wallpaper = Wallpaper::start(wish, self.sound.clone(), MAIN.get(), NO_WALLPAPER).ok();
            }
        }
    }

    /// Keeps the blurred wallpaper up to date, but only if a panel shows it.
    fn refresh_backdrop(&mut self) {
        let bar = match self.settings.taskbar {
            TaskbarMode::Native => false,
            TaskbarMode::Enhanced => self.settings.bar_look().needs_wallpaper(),
            // Without a panel, its words have to suit the wallpaper.
            TaskbarMode::WithDock => true,
        };
        let verse = self.settings.verse.on;
        // The gallery shows the wallpaper of the person, if it is not one of MOCHI's.
        let gallery = self.gallery.is_some() && Scene::from_slug(&self.settings.wallpaper).is_none();
        if bar || verse || gallery || self.any(|kind| self.looks_through(kind)) {
            let source = wallpaper::Source::read(&self.settings.wallpaper);
            self.backdrop.follow(Key::of(source.as_ref(), &self.design), self.screen);
        } else {
            self.backdrop.rest();
        }
    }

    /// Shows for a moment that something changed.
    fn tell(&mut self, notice: Notice) {
        self.notch_pane.dirty = true;
        if self.settings.notch_notices && self.notch.mode != Mode::Open && self.notch_pane.shown {
            self.notice = Some(notice);
            set_timer(NOTICE, NOTICE_TIME);
        }
    }

    /// The notch when nobody uses it.
    fn rest_notch(&mut self) {
        let hide = self.notch_cover.top && !self.settings.notch_always;
        let mode = if hide { Mode::Lip } else { Mode::Closed };
        if self.notch.mode != mode {
            (self.notch.mode, self.notch_pane.dirty) = (mode, true);
            self.mixer.apps.clear();
        }
    }

    /// Opens on the first page, and otherwise leaves the page that is shown.
    fn open_notch(&mut self) {
        if self.notch.mode != Mode::Open {
            self.notch.mode = Mode::Open;
            self.wake_island();
            self.notch.tab = Tab::Home;
            self.turn_notch(Tab::Home);
        }
    }

    fn turn_notch(&mut self, tab: Tab) {
        self.notch.turn_to(tab);
        (self.notice, self.notch_pane.dirty) = (None, true);
        if tab == Tab::Focus {
            self.show_part();
        }
        if tab == Tab::Sound {
            self.mixer.read_apps();
        }
        if self.notch_measures() {
            self.measure();
            set_timer(LOAD, 600);
        }
    }
}
