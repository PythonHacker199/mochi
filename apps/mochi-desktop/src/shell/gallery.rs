//! The window of the gallery. Unlike the others it is a normal window, with a
//! title bar, and it can have the keyboard.

use windows::Win32::Graphics::Dwm::*;

use super::events::{chosen, stop_timer};
use super::*;
use crate::menu::Choice;
use crate::studio::designer::{Edit, Layer, Step as Move};
use crate::studio::easel::Stroke;
use crate::studio::{self, Stage, Step, Studio};
use crate::touch::Action;
use crate::verse::{Change, Work};

pub(super) struct Gallery {
    pub pane: Pane,
    pub studio: Studio,
}

/// Shows the window, or brings it to the front.
pub(super) fn open() {
    if let Some(Some(hwnd)) = with(|s| s.gallery.as_ref().map(|gallery| gallery.pane.hwnd)) {
        // SAFETY: our own live window.
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(hwnd);
        }
        return;
    }
    if let Err(error) = create() {
        eprintln!("mochi-desktop: the gallery could not be shown: {error}");
    }
}

fn create() -> Result<()> {
    let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX;
    let extra = WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW;
    // SAFETY: the class is registered; strings are static, out pointers are to locals.
    let (hwnd, size, dpi) = unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut same) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
        let room = info.rcWork;
        let (width, height) = (room.right - room.left, room.bottom - room.top);
        // On a small screen everything in the window gets smaller.
        let fit = (width as f32 * 0.96 / studio::SIZE.0).min((height as f32 * 0.96 - 40.0) / studio::SIZE.1);
        let scale = (dpi as f32 / 96.0).min(fit);
        let size = ((studio::SIZE.0 * scale).round() as i32, (studio::SIZE.1 * scale).round() as i32);
        let mut outer = RECT { left: 0, top: 0, right: size.0, bottom: size.1 };
        AdjustWindowRectExForDpi(&mut outer, style, false, extra, dpi)?;
        let (w, h) = (outer.right - outer.left, outer.bottom - outer.top);
        let (x, y) = (room.left + (width - w) / 2, room.top + (height - h) / 2);
        let title = w!("MOCHI gallery");
        let hwnd = CreateWindowExW(extra, CLASS, title, style, x, y, w, h, None, None, Some(instance), None)?;
        for (which, side) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
            let side = GetSystemMetrics(side);
            let name = PCWSTR(std::ptr::without_provenance(1));
            if let Ok(icon) = LoadImageW(Some(instance), name, IMAGE_ICON, side, side, LR_SHARED) {
                SendMessageW(hwnd, WM_SETICON, Some(WPARAM(which as usize)), Some(LPARAM(icon.0 as isize)));
            }
        }
        (hwnd, size, scale * 96.0)
    };
    let ready = with(|s| {
        let mut pane = Pane::new(hwnd);
        pane.dpi = dpi;
        pane.size = (size.0 as u32, size.1 as u32);
        pane.surface = Some(Surface::new(&s.gpu, hwnd, pane.size)?);
        (pane.shown, pane.dirty) = (true, true);
        let mut studio = Studio::default();
        (studio.desk, studio.easel) = s.desk.take().unwrap_or_default();
        studio.mini.icons = Some(Dock::new(Bell::new(MAIN.get(), ICONS)));
        s.gallery = Some(Box::new(Gallery { pane, studio }));
        s.outside = Outside::read();
        s.refresh_mine();
        s.refresh_scenes();
        s.refresh_backdrop();
        s.measure();
        s.cities = pc::city_times(&s.settings.own.cities);
        set_timer(LOAD, 600);
        s.color_gallery();
        Ok(())
    });
    if !matches!(ready, Some(Ok(()))) {
        // SAFETY: our own window, which nothing uses.
        let _ = unsafe { DestroyWindow(hwnd) };
        return ready.unwrap_or_else(|| Err(E_FAIL.into()));
    }
    frame();
    // SAFETY: our own live window.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(())
}

pub(super) fn close() {
    stop_timer(WAKE_GALLERY);
    let gallery = with(|s| s.gallery.take()).flatten();
    if let Some(gallery) = gallery {
        let hwnd = gallery.pane.hwnd;
        // What somebody works on is there again next time.
        let Gallery { pane, studio } = *gallery;
        let mut easel = studio.easel;
        easel.forget();
        let desk = (studio.desk, easel);
        drop(studio.mini);
        with(|s| s.desk = Some(desk));
        // What is drawn in the window has to go before the window itself.
        drop((pane, studio.verse));
        // SAFETY: our own window, on its own thread.
        let _ = unsafe { DestroyWindow(hwnd) };
        // The driver keeps what it needed for the gallery as long as the device lives.
        if let Some(Err(error)) = with(Shell::rebuild) {
            eprintln!("mochi-desktop: the graphics card did not start again: {error}");
        }
        set_timer(SETTLE, 3000);
    }
}

/// Handles a key press. Returns false if the gallery has no use for it.
pub(super) fn key(code: u16) -> bool {
    // SAFETY: plain query.
    let back = unsafe { GetKeyState(VK_SHIFT.0.into()) } < 0;
    if super::music::desk_key(VIRTUAL_KEY(code)) {
        return true;
    }
    // SAFETY: plain query.
    let control = unsafe { GetKeyState(VK_CONTROL.0.into()) } < 0;
    if with(|s| s.studio_key(VIRTUAL_KEY(code), control, back)) == Some(true) {
        return true;
    }
    if control && VIRTUAL_KEY(code) == VK_S && with(|s| s.designs()) == Some(true) {
        chosen(Some(Choice::Scene(Move::Save)));
        return true;
    }
    if control && VIRTUAL_KEY(code) == VK_S && with(|s| s.paints()) == Some(true) {
        chosen(Some(Choice::Music(Change::Work(Work::Save))));
        return true;
    }
    let key = match VIRTUAL_KEY(code) {
        VK_ESCAPE => {
            // One step back first, if there is one.
            let back = with(|s| s.gallery.as_mut().is_some_and(|gallery| gallery.studio.back()));
            if back == Some(true) {
                with(Shell::animate_gallery);
            } else {
                close();
            }
            return true;
        }
        VK_RETURN | VK_SPACE => {
            let choice = with(|s| {
                let gallery = s.gallery.as_ref()?;
                let (rect, action) = *gallery.pane.touch.targets.get(gallery.studio.focus?)?;
                s.act(action, rect, rect.x)
            });
            chosen(choice.flatten());
            return true;
        }
        VK_TAB => Step::Tab { back },
        VK_LEFT => Step::Arrow(-1.0, 0.0),
        VK_RIGHT => Step::Arrow(1.0, 0.0),
        VK_UP => Step::Arrow(0.0, -1.0),
        VK_DOWN => Step::Arrow(0.0, 1.0),
        _ => return false,
    };
    with(|s| {
        if let Some(gallery) = &mut s.gallery {
            let studio = &mut gallery.studio;
            studio.focus = studio::step(&gallery.pane.touch.targets, studio.focus, key);
            studio.reveal(&gallery.pane.touch.targets);
            gallery.pane.dirty = true;
        }
    });
    true
}

impl Shell {
    /// The title bar in the colours of the theme.
    pub(super) fn color_gallery(&self) {
        let Some(gallery) = &self.gallery else { return };
        let color = self.design.theme.color.background;
        let dark = BOOL::from(self.design.theme.is_dark());
        let bar = u32::from(color.r) | u32::from(color.g) << 8 | u32::from(color.b) << 16;
        // SAFETY: both values are four bytes, as Windows expects; older versions only refuse them.
        unsafe {
            let size = size_of::<u32>() as u32;
            let hwnd = gallery.pane.hwnd;
            let _ =
                DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), size);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_CAPTION_COLOR, (&raw const bar).cast(), size);
        }
    }

    pub(super) fn turn_page(&mut self, page: studio::Page) {
        if let Some(gallery) = &mut self.gallery {
            gallery.studio.turn(page);
            gallery.pane.dirty = true;
        }
    }

    /// Shows what has changed.
    pub(super) fn redraw_gallery(&mut self) {
        if let Some(gallery) = &mut self.gallery {
            gallery.studio.refresh();
            gallery.pane.dirty = true;
        }
    }

    /// Only the next moment of what moves.
    pub(super) fn animate_gallery(&mut self) {
        if let Some(gallery) = &mut self.gallery {
            gallery.pane.dirty = true;
        }
    }

    pub(super) fn draw_gallery(&self, gallery: &mut Gallery) -> Result<()> {
        let (pane, studio) = (&mut gallery.pane, &mut gallery.studio);
        if !pane.dirty {
            return Ok(());
        }
        // Samples stand still, so they get no time of their own.
        let view = self.view(0.0);
        let music = self.menu_music();
        let heard = if self.easel_listens() { self.sound.heard() } else { None };
        let mut next = Next::Never;
        let startup = tray::starts_with_windows();
        let (scale, free) = (self.dpi / 96.0, self.free);
        let screen = (self.screen.0 as f32 / scale, self.screen.1 as f32 / scale);
        let free = Rect::new(free.x / scale, free.y / scale, free.w / scale, free.h / scale);
        pane.draw(&self.gpu, &self.res, &self.design, |canvas, touch| {
            let stage = Stage {
                canvas,
                res: &self.res,
                design: &self.design,
                settings: &self.settings,
                outside: &self.outside,
                view: &view,
                music: &music,
                heard: heard.as_deref(),
                desk: self.verse.desk.as_ref(),
                history: &self.history,
                scenes: &self.scenes,
                number: None,
                screen,
                free,
                dark: self.dark,
                startup,
                backdrop: Some(&self.backdrop),
            };
            next = studio.draw(&stage, touch);
        })?;
        if let Next::After(seconds) = next {
            set_timer(WAKE_GALLERY, (seconds * 1000.0) as u32);
        }
        Ok(())
    }

    /// Whether somebody works on a scene.
    fn designs(&self) -> bool {
        self.gallery.as_ref().is_some_and(|gallery| gallery.studio.page == studio::Page::Scenes)
    }

    fn paints(&self) -> bool {
        self.gallery.as_ref().is_some_and(|gallery| gallery.studio.paints())
    }

    /// The canvas shows something that follows the sound, and the person agreed.
    pub(super) fn easel_listens(&self) -> bool {
        let draft = self.gallery.as_ref().and_then(|gallery| gallery.studio.easel.draft.as_ref());
        self.settings.verse.listen && self.paints() && draft.is_some_and(crate::verse::piece::Piece::measures)
    }

    /// Keys that the page itself understands.
    fn studio_key(&mut self, key: VIRTUAL_KEY, control: bool, shift: bool) -> bool {
        let (designs, paints) = (self.designs(), self.paints());
        let Some(gallery) = &mut self.gallery else { return false };
        let (studio, targets) = (&mut gallery.studio, &gallery.pane.touch.targets);
        let page = studio::SIZE.1 * 0.7;
        let done = match key {
            VK_PRIOR => studio.scroll_by(-page),
            VK_NEXT => studio.scroll_by(page),
            VK_HOME => studio.scroll_by(-1e6),
            VK_END => studio.scroll_by(1e6),
            VK_Z if control && designs => {
                studio.desk.undo();
                true
            }
            VK_Y if control && designs => {
                studio.desk.redo();
                true
            }
            VK_Z if control && paints => {
                studio.easel.stroke(Stroke::Undo);
                true
            }
            VK_Y if control && paints => {
                studio.easel.stroke(Stroke::Redo);
                true
            }
            VK_D if control && paints => {
                studio.easel.stroke(Stroke::Double);
                true
            }
            VK_DELETE if paints => {
                studio.easel.stroke(Stroke::Remove);
                true
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN if paints && studio.focus.is_none() => {
                let step = if shift { 1 } else { 10 };
                studio.easel.nudge(match key {
                    VK_LEFT => (-step, 0),
                    VK_RIGHT => (step, 0),
                    VK_UP => (0, -step),
                    _ => (0, step),
                })
            }
            VK_DELETE if designs => {
                if let Layer::Widget(kind) = studio.desk.layer {
                    studio.desk.edit(Edit::Remove(kind));
                }
                true
            }
            VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN if designs => {
                // The keyboard is either on the widget itself or nowhere.
                let on = studio.focus.and_then(|focus| targets.get(focus)).map(|(_, action)| *action);
                let own = Action::Draft(Edit::Layer(studio.desk.layer));
                let step = if shift { 1.0 } else { 8.0 };
                let by = match key {
                    VK_LEFT => (-step, 0.0),
                    VK_RIGHT => (step, 0.0),
                    VK_UP => (0.0, -step),
                    _ => (0.0, step),
                };
                on.is_none_or(|on| on == own) && studio.desk.nudge(by)
            }
            _ => false,
        };
        gallery.pane.dirty |= done;
        done
    }

    /// A letter that was typed.
    pub(super) fn type_in_gallery(&mut self, letter: char) {
        if let Some(gallery) = &mut self.gallery {
            gallery.pane.dirty |= gallery.studio.typed(letter);
        }
    }

    pub(super) fn scroll_gallery(&mut self, turns: f32) {
        if self.desk_is_open() {
            return self.scroll_desk(-(turns * 3.0) as isize);
        }
        if let Some(gallery) = &mut self.gallery
            && gallery.studio.scroll_by(-turns * 110.0)
        {
            gallery.pane.dirty = true;
        }
    }

    /// Takes hold of a widget in the designer, moves it, and lets go of it.
    pub(super) fn grab_draft(&mut self, at: (f32, f32)) {
        if self.designs()
            && let Some(gallery) = &mut self.gallery
        {
            gallery.studio.desk.grab(at);
        }
        if self.paints()
            && let Some(gallery) = &mut self.gallery
        {
            gallery.studio.easel.grab(at);
            gallery.pane.dirty = true;
        }
    }

    pub(super) fn drag_draft(&mut self, at: (f32, f32)) {
        if let Some(gallery) = &mut self.gallery {
            gallery.pane.dirty |= gallery.studio.desk.drag(at) || gallery.studio.easel.drag(at);
        }
    }

    pub(super) fn drop_draft(&mut self) {
        if let Some(gallery) = &mut self.gallery {
            let at = gallery.pane.touch.pointer;
            gallery.pane.dirty |= gallery.studio.desk.drop() || gallery.studio.easel.drop(at);
        }
    }

    /// Does what a click in the gallery asks for, if it needs nothing else.
    pub(super) fn gallery_action(&mut self, action: Action) -> Option<Choice> {
        match action {
            Action::Page(page) => self.turn_page(page),
            Action::Part(_)
            | Action::Paint(_)
            | Action::Group(_)
            | Action::Widgets(_)
            | Action::Section(_)
            | Action::Shelf(_)
            | Action::Look(_)
            | Action::Large
            | Action::Draft(_)
            | Action::Screen(_)
            | Action::Arrange(_) => {
                if let Some(gallery) = &mut self.gallery {
                    gallery.studio.act(action);
                    gallery.pane.dirty = true;
                }
                // Something on the canvas may follow the sound now, or not any more.
                self.refresh_sound();
            }
            Action::Choose(choice) => return Some(choice),
            _ => {}
        }
        None
    }
}
