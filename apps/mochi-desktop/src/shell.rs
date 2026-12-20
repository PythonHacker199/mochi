//! The notch, the panels behind the taskbar and the widgets, and everything
//! that happens to them.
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

use crate::apps::{self, Cover};
use crate::backdrop::{Backdrop, Key};
use crate::effects::Effect;
use crate::facts::{self, Battery, Focus, Load, LoadMeter, Loudness, Now};
use crate::media::{Bell, Media, Playing, Words};
use crate::mixer::{Mixer, Volume};
use crate::notch::{self, Mode, Notch, Notice, Tab};
use crate::pc::{self, CityTime, Pc, PcMeter};
use crate::photos::Photos;
use crate::player::Next;
use crate::pocket::Pocket;
use crate::scenes::Scene;
use crate::settings::{self, Placed, Settings, TaskbarLook};
use crate::skins::Skin;
use crate::sound::Sound;
use crate::taskbar::{self, Taskbar};
use crate::touch::Touch;
use crate::tray;
use crate::wallpaper::{self, Wallpaper};
use crate::weather::Weather;
use crate::widgets::{self, Keep, Widget};

mod events;
mod gallery;
use events::{listen, set_timer, tick_clock, window_proc};

const CLASS: PCWSTR = w!("MochiDesktop");
const TITLE: PCWSTR = w!("MOCHI");

const TRAY: u32 = WM_APP + 1;
const MEDIA: u32 = WM_APP + 2;
const FRONT: u32 = WM_APP + 3;
const BAR_MOVED: u32 = WM_APP + 4;
const BAR_MEASURED: u32 = WM_APP + 5;
const NO_WALLPAPER: u32 = WM_APP + 6;
/// A forecast or a photo has arrived.
const ARRIVED: u32 = WM_APP + 7;
const GALLERY: u32 = WM_APP + 8;
const VOLUME: u32 = WM_APP + 9;
/// Sound comes out of another device now.
const SPEAKERS: u32 = WM_APP + 10;
/// The blurred wallpaper is ready.
const BACKDROP: u32 = WM_APP + 11;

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
const MEASURE: usize = 12;
const FOCUS_DONE: usize = 13;
const PHOTO: usize = 14;
const WAKE_GALLERY: usize = 15;
const NOTICE: usize = 16;
const COPIED: usize = 17;
const SETTLE: usize = 18;
/// One for each widget, in the order of [`Widget::ALL`].
const WAKE_CARD: usize = 100;

/// How long a photo stays, in milliseconds.
const PHOTO_TIME: u32 = 5 * 60 * 1000;
/// How long the notch tells that something changed.
const NOTICE_TIME: u32 = 1800;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Notch,
    Widget(Widget),
    Gallery,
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
    notch_pane: Pane,
    notch: Notch,
    /// The part of the notch's window that takes clicks, in pixels.
    reach: RECT,
    /// What the notch is telling right now.
    notice: Option<Notice>,
    mixer: Mixer,
    volume: Option<Volume>,
    pocket: Pocket,
    /// Where the button was pressed, in DIPs.
    grip: (f32, f32),
    /// The last time a swipe changed the song.
    swiped: Option<Instant>,
    /// The panels behind the taskbar.
    plate: Pane,
    taskbar: Taskbar,
    cards: Vec<Card>,
    gallery: Option<Box<gallery::Gallery>>,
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

/// Asks the running MOCHI to show its gallery.
pub fn show_gallery() {
    if let Some(hwnd) = running() {
        // SAFETY: posting a message to another window is always allowed to fail.
        let _ = unsafe { PostMessageW(Some(hwnd), GALLERY, WPARAM(0), LPARAM(0)) };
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
    // A crash must not leave the taskbar in pieces.
    taskbar::restore_after_a_crash();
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
        MAIN.set(main);
        TASKBAR.set(RegisterWindowMessageW(w!("TaskbarCreated")));

        SHELL.set(Some(Shell::new(main, notch, plate)?));
        DragAcceptFiles(notch, true);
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
            // SAFETY: ends our own message loop. `main` then restores the taskbar.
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

impl Shell {
    fn new(main: HWND, notch: HWND, plate: HWND) -> Result<Self> {
        let file = settings::file();
        let settings = Settings::load(&file);
        let res = Resources::new()?;
        let design = Preferences { theme: settings.theme, ..Default::default() }.resolve(system_animations());
        let mut taskbar = Taskbar::new(main, BAR_MEASURED);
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
            notch_pane: Pane::new(notch),
            notch: Notch::default(),
            reach: RECT::default(),
            notice: None,
            volume: mixer.volume(),
            mixer,
            pocket: Pocket::default(),
            grip: (0.0, 0.0),
            swiped: None,
            plate: Pane::new(plate),
            taskbar,
            cards: Vec::new(),
            gallery: None,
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
            focus: Focus::default(),
            cover: Cover::default(),
            last_frame: Instant::now(),
            moving: false,
            settings,
            file,
        })
    }

    fn pane(&mut self, kind: Kind) -> Option<&mut Pane> {
        match kind {
            Kind::Notch => Some(&mut self.notch_pane),
            Kind::Gallery => self.gallery.as_mut().map(|gallery| &mut gallery.pane),
            Kind::Widget(kind) => self.cards.iter_mut().find(|c| c.kind == kind).map(|c| &mut c.pane),
        }
    }

    fn kind(&self, hwnd: HWND) -> Option<Kind> {
        if hwnd == self.notch_pane.hwnd {
            return Some(Kind::Notch);
        }
        if self.gallery.as_ref().is_some_and(|gallery| gallery.pane.hwnd == hwnd) {
            return Some(Kind::Gallery);
        }
        self.cards.iter().find(|card| card.pane.hwnd == hwnd).map(|card| Kind::Widget(card.kind))
    }

    fn redraw_all(&mut self) {
        (self.notch_pane.dirty, self.plate.dirty) = (true, true);
        self.redraw_cards(|_| true);
    }

    fn redraw_cards(&mut self, which: impl Fn(Widget) -> bool) {
        // The gallery shows samples of them.
        self.redraw_gallery();
        self.cards.iter_mut().filter(|card| which(card.kind)).for_each(|card| card.pane.dirty = true);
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
                self.cards.push(Card { kind, pane, rect: RECT::default(), keep });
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
        self.notch.mode == Mode::Open && self.notch.tab == Tab::Pc
    }

    fn measure(&mut self) {
        self.load = self.meter.read();
        self.pc_meter.read(&mut self.pc);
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
        self.cover.desktop || self.cover.full || self.resting.0
    }

    /// Listens to the sound of the PC only while something on the desktop moves with it.
    fn refresh_sound(&self) {
        let wallpaper = wallpaper::Source::read(&self.settings.wallpaper)
            == Some(wallpaper::Source::Scene(Scene::Sound))
            && !self.saving();
        self.sound.want(!self.hidden() && (wallpaper || self.any(Widget::listens)));
    }

    /// The wallpaper stands still to save energy.
    fn saving(&self) -> bool {
        self.resting.1 || (!self.settings.wallpaper_on_battery && self.battery.is_some_and(|b| !b.charging))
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

    fn bar_effect(&self) -> Effect {
        let effect = self.settings.bar_effect;
        if effect == Effect::Auto { Effect::Acrylic } else { effect }
    }

    fn look(&self, skin: Skin) -> Rc<Design> {
        let index = Skin::ALL.iter().position(|other| *other == skin).unwrap_or(0);
        self.looks[index].clone()
    }

    /// Puts the windows where they belong and shows them.
    /// Only the height ever changes, so what is shown stays where it is.
    fn place_notch(&mut self) -> Result<()> {
        let px = |v: f32| (v * self.dpi / 96.0) as i32;
        let size = (px(notch::SIZE.0), px(self.notch.room()));
        self.notch_pane.put(&self.gpu, ((self.screen.0 - size.0) / 2, 0), size, None)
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

    fn place(&mut self) -> Result<()> {
        // SAFETY: plain queries; out pointers are to locals.
        unsafe {
            let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            self.dpi = x.max(96) as f32;
            self.screen = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        }
        self.notch_pane.dpi = self.dpi;
        self.place_notch()?;
        self.place_cards()?;
        self.refresh_taskbar()?;
        self.redraw_all();
        Ok(())
    }

    fn place_cards(&mut self) -> Result<()> {
        let dpi = self.dpi * self.settings.widget_size.scale();
        let scale = dpi / 96.0;
        let px = |v: f32| (v * scale).round() as i32;
        let screen = (self.screen.0 as f32 / scale, self.screen.1 as f32 / scale);
        // Those with a place first, so new ones go around them.
        let mut taken = vec![widgets::notch_area(screen, self.settings.widget_size.scale())];
        let mut order: Vec<usize> = (0..self.settings.widgets.len()).collect();
        order.sort_by_key(|index| self.settings.widgets[*index].at.is_none());
        for index in order {
            let Placed { kind, at, .. } = self.settings.widgets[index];
            let (w, h) = kind.size();
            let (width, height) = (px(w), px(h));
            let (x, y) = at.unwrap_or_else(|| {
                let spot = widgets::free_spot((w, h), &taken, screen);
                (px(spot.0), px(spot.1))
            });
            // A saved place may be outside a screen that became smaller.
            let x = x.clamp(0, (self.screen.0 - width).max(0));
            let y = y.clamp(0, (self.screen.1 - height).max(0));
            self.settings.widgets[index].at = Some((x, y));
            taken.push(Rect::new(x as f32 / scale, y as f32 / scale, w, h));
            let margin = px(widgets::MARGIN);
            if let Some(card) = self.cards.iter_mut().find(|card| card.kind == kind) {
                card.rect = RECT { left: x, top: y, right: x + width, bottom: y + height };
                card.pane.dpi = dpi;
                let size = (width + margin * 2, height + margin * 2);
                card.pane.put(&self.gpu, (x - margin, y - margin), size, None)?;
            }
        }
        self.sink();
        Ok(())
    }

    /// Keeps the widgets directly in front of the desktop: behind all other
    /// windows, and still visible after Windows+D.
    fn sink(&self) {
        let Some(desktop) = desktop() else { return };
        for card in &self.cards {
            // SAFETY: plain queries and a move of our own window.
            unsafe {
                let mut above = GetWindow(desktop, GW_HWNDPREV).ok();
                let mut placed = false;
                while let Some(hwnd) = above.filter(|hwnd| self.cards.iter().any(|c| c.pane.hwnd == *hwnd)) {
                    placed |= hwnd == card.pane.hwnd;
                    above = GetWindow(hwnd, GW_HWNDPREV).ok();
                }
                if !placed {
                    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
                    let _ = SetWindowPos(card.pane.hwnd, Some(above.unwrap_or(HWND_TOP)), 0, 0, 0, 0, flags);
                }
            }
        }
    }

    /// Shows or hides each window. A full-screen app gets the whole screen.
    fn show(&mut self) {
        self.notch_pane.show(self.settings.notch && !self.cover.full);
        self.plate.show(!self.taskbar.panels.is_empty() && !self.cover.full);
        self.cards.iter_mut().for_each(|card| card.pane.show(true));
    }

    /// Shapes the taskbar and puts the panels behind it.
    fn refresh_taskbar(&mut self) -> Result<()> {
        let scale = self.dpi / 96.0;
        let before = self.taskbar.panels.clone();
        self.taskbar.shape(self.settings.taskbar, self.screen, scale);
        self.plate.dirty |= before != self.taskbar.panels;
        if let Some(hwnd) = self.taskbar.hwnd().filter(|_| !self.taskbar.panels.is_empty()) {
            let above = (taskbar::ABOVE * scale).round() as i32;
            let rect = self.taskbar.rect;
            let size = (rect.right - rect.left, rect.bottom - rect.top + above);
            self.plate.dpi = self.dpi;
            self.plate.put(&self.gpu, (rect.left, rect.top - above), size, Some(hwnd))?;
        }
        self.show();
        Ok(())
    }

    /// The graphics device was lost: make everything on it again.
    fn rebuild(&mut self) -> Result<()> {
        self.notch.player.forget();
        (self.notch_pane.surface, self.plate.surface) = (None, None);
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

        let (panels, scale, dark) = (&self.taskbar.panels, self.dpi / 96.0, self.dark);
        let (effect, bar) = (self.bar_effect(), self.taskbar.rect);
        let origin = (bar.left, bar.top - (taskbar::ABOVE * scale).round() as i32);
        let behind = self.backdrop.behind(self.around(origin, scale));
        self.plate.draw(gpu, res, &design, |canvas, _| {
            taskbar::draw(canvas, &design, panels, scale, dark, effect, behind.as_ref());
        })?;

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
                notice: self.notice,
                volume: self.volume,
                apps: &self.mixer.apps,
                pocket: &self.pocket,
                load: self.load,
                pc: &self.pc,
                weather: &self.weather.now(),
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
        if let Some(mut gallery) = self.gallery.take() {
            let drawn = self.draw_gallery(&mut gallery);
            self.gallery = Some(gallery);
            drawn?;
        }
        self.set_reach();
        // Closing has ended, so there is less to hold.
        if !more && self.notch_pane.shown && self.notch.room() * scale + 1.0 < self.notch_pane.size.1 as f32 {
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
            let whole = self.around((card.rect.left - margin, card.rect.top - margin), scale);
            let behind = self.backdrop.behind(whole);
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

    /// The whole screen on the canvas of a window at `origin` (in pixels).
    fn around(&self, origin: (i32, i32), scale: f32) -> Rect {
        Rect::new(
            -origin.0 as f32 / scale,
            -origin.1 as f32 / scale,
            self.screen.0 as f32 / scale,
            self.screen.1 as f32 / scale,
        )
    }

    /// Only the notch itself takes clicks, not the empty window around it.
    fn set_reach(&mut self) {
        let scale = self.dpi / 96.0;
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
            // SAFETY: the system owns the region once it is set.
            unsafe {
                let region = CreateRectRgn(reach.left, reach.top, reach.right, reach.bottom);
                SetWindowRgn(self.notch_pane.hwnd, Some(region), false);
            }
        }
    }

    /// What the window in front covers.
    fn refresh_cover(&mut self) {
        let strip = (34.0 * self.dpi / 96.0) as i32;
        let Some(cover) = apps::cover(self.screen, strip) else { return };
        if cover != self.cover {
            self.cover = cover;
            self.show();
            if self.notch.mode != Mode::Open {
                self.rest_notch();
            }
            self.refresh_wallpaper();
        }
    }

    /// Starts, changes, pauses or removes the moving wallpaper.
    fn refresh_wallpaper(&mut self) {
        self.refresh_sound();
        self.refresh_backdrop();
        let Some(source) = wallpaper::Source::read(&self.settings.wallpaper) else {
            self.wallpaper = None;
            return;
        };
        let still = self.hidden() || self.saving();
        let design = Design::clone(&self.design);
        match &self.wallpaper {
            Some(wallpaper) => wallpaper.change(|wish| {
                (wish.source, wish.design, wish.still) = (source, design, still);
            }),
            None => {
                let wish = wallpaper::Wish { source, design, still };
                self.wallpaper = Wallpaper::start(wish, self.sound.clone(), MAIN.get(), NO_WALLPAPER).ok();
            }
        }
    }

    /// Keeps the blurred wallpaper up to date, but only if a panel shows it.
    fn refresh_backdrop(&mut self) {
        let bar = self.settings.taskbar != TaskbarLook::Windows && self.bar_effect().looks_through();
        if bar || self.any(|kind| self.looks_through(kind)) {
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
        let hide = self.cover.top && !self.settings.notch_always;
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
            self.turn_notch(Tab::Home);
        }
    }

    fn turn_notch(&mut self, tab: Tab) {
        (self.notch.tab, self.notice, self.notch_pane.dirty) = (tab, None, true);
        if tab == Tab::Sound {
            self.mixer.read_apps();
        }
        if self.notch_measures() {
            self.measure();
            set_timer(LOAD, 600);
        }
    }
}
