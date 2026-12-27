//! The window of the gallery. Unlike the others it is a normal window, with a
//! title bar, and it can have the keyboard.

use windows::Win32::Graphics::Dwm::*;

use super::events::{chosen, stop_timer};
use super::*;
use crate::menu::Choice;
use crate::studio::{self, Stage, Step, Studio};
use crate::touch::Action;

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
        s.gallery = Some(Box::new(Gallery { pane, studio: Studio::default() }));
        s.outside = Outside::read();
        s.refresh_mine();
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
        // What is drawn in the window has to go before the window itself.
        drop(gallery);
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
    let key = match VIRTUAL_KEY(code) {
        VK_ESCAPE => {
            close();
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
            (gallery.studio.page, gallery.pane.dirty) = (page, true);
            gallery.studio.refresh();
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
        let mut next = Next::Never;
        pane.draw(&self.gpu, &self.res, &self.design, |canvas, touch| {
            let stage = Stage {
                canvas,
                res: &self.res,
                design: &self.design,
                looks: &self.looks,
                settings: &self.settings,
                outside: &self.outside,
                view: &view,
                music: &music,
                desk: self.verse.desk.as_ref(),
            };
            next = studio.draw(&stage, touch);
        })?;
        if let Next::After(seconds) = next {
            set_timer(WAKE_GALLERY, (seconds * 1000.0) as u32);
        }
        Ok(())
    }

    /// Does what a click in the gallery asks for, if it needs nothing else.
    pub(super) fn gallery_action(&mut self, action: Action) -> Option<Choice> {
        match action {
            Action::Page(page) => self.turn_page(page),
            Action::Part(part) => {
                if let Some(gallery) = &mut self.gallery {
                    (gallery.studio.verse.part, gallery.pane.dirty) = (part, true);
                }
            }
            Action::Group(group) => {
                if let Some(gallery) = &mut self.gallery {
                    (gallery.studio.group, gallery.pane.dirty) = (group, true);
                }
            }
            Action::Choose(choice) => return Some(choice),
            _ => {}
        }
        None
    }
}
