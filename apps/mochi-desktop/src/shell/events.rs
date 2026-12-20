//! Clicks, menus, timers and news from Windows.

use super::*;
use crate::media::Command;
use crate::menu::{self, Choice};
use crate::player::GRIP;
use crate::touch::Action;

/// Work that may call back into our windows, so it runs after the state is free.
type Later = Box<dyn FnOnce()>;

pub(super) fn set_timer(id: usize, milliseconds: u32) {
    // SAFETY: a timer on our own window; setting it again moves it.
    unsafe { SetTimer(Some(BAR.get()), id, milliseconds.max(10), None) };
}

fn stop_timer(id: usize) {
    // SAFETY: stopping a timer that is not running only fails.
    let _ = unsafe { KillTimer(Some(BAR.get()), id) };
}

/// Updates the clock, and wakes again when the minute changes.
pub(super) fn tick_clock(_bar: HWND) {
    let mut date = [0u16; 64];
    let mut hour = [0u16; 64];
    // SAFETY: buffers are valid for their lengths; null names mean the user's own format.
    let (now, days, hours) = unsafe {
        let now = GetLocalTime();
        let none = PCWSTR::null();
        let days = GetDateFormatEx(
            none,
            ENUM_DATE_FORMATS_FLAGS(0),
            Some(&now),
            w!("ddd d MMM"),
            Some(&mut date),
            none,
        );
        let hours = GetTimeFormatEx(none, TIME_NOSECONDS, Some(&now), none, Some(&mut hour));
        (now, days, hours)
    };
    // The length includes the closing zero.
    let text =
        |buffer: &[u16], length: i32| String::from_utf16_lossy(&buffer[..(length - 1).max(0) as usize]);
    let clock = format!("{}  {}", text(&date, days), text(&hour, hours));
    with(|s| {
        (s.clock, s.battery, s.bar.dirty) = (clock, battery(), true);
    });
    set_timer(CLOCK, (60 - u32::from(now.wSecond).min(59)) * 1000 + 50);
}

fn battery() -> Option<(u8, bool)> {
    let mut status = SYSTEM_POWER_STATUS::default();
    // SAFETY: the out pointer is to a local.
    unsafe { GetSystemPowerStatus(&mut status).ok()? };
    let missing = status.BatteryFlag & 128 != 0 || status.BatteryLifePercent > 100;
    (!missing).then_some((status.BatteryLifePercent, status.ACLineStatus == 1))
}

/// Presses the Windows key, alone or with a letter.
fn windows_key(letter: Option<VIRTUAL_KEY>) {
    let key = |key, flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, dwFlags: flags, ..Default::default() } },
    };
    let (down, up) = (KEYBD_EVENT_FLAGS(0), KEYEVENTF_KEYUP);
    let mut keys = vec![key(VK_LWIN, down)];
    keys.extend(letter.into_iter().flat_map(|l| [key(l, down), key(l, up)]));
    keys.push(key(VK_LWIN, up));
    // SAFETY: the inputs are valid and their size is given.
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) };
}

/// Asks another app's window to do what its own title bar buttons do.
fn ask(hwnd: HWND, what: u32) {
    // SAFETY: posting to a window that is gone, or that runs as administrator, only fails.
    if let Err(error) = unsafe { PostMessageW(Some(hwnd), WM_SYSCOMMAND, WPARAM(what as usize), LPARAM(0)) } {
        eprintln!("mochi-desktop: that window cannot be controlled: {error}");
    }
}

fn bring_forward(hwnd: HWND) {
    // SAFETY: both calls only fail when the window is gone.
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        }
        let _ = SetForegroundWindow(hwnd);
    }
}

extern "system" fn heard(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || child != 0 || hwnd.is_invalid() {
        return;
    }
    match event {
        EVENT_SYSTEM_FOREGROUND | EVENT_SYSTEM_MINIMIZEEND => {
            // SAFETY: posts to our own window.
            let _ = unsafe { PostMessageW(Some(BAR.get()), FRONT, WPARAM(0), LPARAM(0)) };
            set_timer(REFRESH, 150);
        }
        EVENT_OBJECT_SHOW | EVENT_OBJECT_UNCLOAKED => {
            // SAFETY: plain query.
            if unsafe { GetAncestor(hwnd, GA_ROOT) } == hwnd && !apps::is_ours(hwnd) {
                set_timer(REFRESH, 150);
            }
        }
        EVENT_OBJECT_LOCATIONCHANGE | EVENT_OBJECT_NAMECHANGE | EVENT_SYSTEM_MINIMIZESTART => {
            if with(|s| s.front == Some(hwnd)) != Some(false) {
                set_timer(REFRESH, 120);
            }
        }
        // Closed or hidden: only windows that have a place in the dock matter.
        _ => {
            let listed = |s: &mut Shell| {
                s.dock.tiles.iter().any(|t| matches!(t, Tile::App { windows, .. } if windows.contains(&hwnd)))
            };
            if with(listed) != Some(false) {
                set_timer(REFRESH, 120);
            }
        }
    }
}

fn hook(first: u32, last: u32, process: u32, thread: u32) -> HWINEVENTHOOK {
    let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
    // SAFETY: `heard` is a plain function; nothing is loaded into other programs.
    unsafe { SetWinEventHook(first, last, None, Some(heard), process, thread, flags) }
}

pub(super) fn listen() {
    for (first, last) in [
        (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
        (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
        (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
        (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
    ] {
        hook(first, last, 0, 0);
    }
}

/// Moves and title changes are frequent, so only the front window is followed.
pub(super) fn follow_front(front: Option<HWND>) {
    let mut process = 0;
    // SAFETY: ends hooks that this thread made; the out pointer is to a local.
    let thread = unsafe {
        let _ = UnhookWinEvent(FRONT_HOOK.get());
        front.map_or(0, |hwnd| GetWindowThreadProcessId(hwnd, Some(&mut process)))
    };
    let none = HWINEVENTHOOK(std::ptr::null_mut());
    let follow = || hook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE, process, thread);
    FRONT_HOOK.set(if thread == 0 { none } else { follow() });
}

impl Shell {
    fn refresh_media(&mut self) {
        (self.playing, self.words) = self.media.now();
        self.player_pane.dirty = true;
        self.refresh_song();
    }

    /// What the menu bar says about the music, and when that changes.
    fn refresh_song(&mut self) {
        stop_timer(NEXT_LINE);
        let song = self.playing.as_ref().map(|playing| {
            let track = &playing.track;
            let name = if track.artist.is_empty() {
                track.title.clone()
            } else {
                format!("{} · {}", track.title, track.artist)
            };
            let Words::Found(lyrics) = &self.words else { return name };
            if !playing.playing {
                return name;
            }
            let now = playing.position();
            let current =
                lyrics.line_at(now).map(|index| &lyrics.lines[index]).filter(|line| now < line.leave());
            let next = lyrics.lines.iter().map(|line| line.start).find(|start| *start > now);
            let change =
                current.map(|line| line.leave()).into_iter().chain(next).fold(f64::INFINITY, f64::min);
            if change.is_finite() {
                set_timer(NEXT_LINE, ((change - now) * 1000.0).ceil() as u32 + 10);
            }
            current.map_or(name, mochi_music::Line::text)
        });
        if song != self.song {
            (self.song, self.bar.dirty) = (song, true);
        }
    }

    fn set_player(&mut self, open: bool) {
        self.settings.player_open = open;
        self.show();
        self.save();
    }

    fn set_small(&mut self, small: bool) -> Result<()> {
        self.settings.player_small = small;
        self.save();
        self.place()
    }

    fn allow_lyrics(&mut self, on: bool) {
        self.settings.lyrics_online = on;
        self.media.set_online(on);
        self.save();
    }

    fn keep(&mut self, index: usize) {
        let Some(Tile::App { app, .. }) = self.dock.tiles.get(index) else { return };
        let app = app.clone();
        let before = self.kept.len();
        self.kept.retain(|kept| kept.launch != app.launch);
        if self.kept.len() == before {
            self.kept.push(app);
        }
        self.settings.dock_apps = Some(self.kept.iter().map(|kept| kept.launch.clone()).collect());
        self.save();
        self.refresh_tiles();
    }

    fn start(&mut self, index: usize) -> Option<Later> {
        let Some(Tile::App { app, starting, .. }) = self.dock.tiles.get_mut(index) else { return None };
        *starting = Some(Instant::now());
        self.dock_pane.dirty = true;
        let source = app.launch.clone();
        Some(Box::new(move || apps::launch(&source)))
    }

    fn click_tile(&mut self, index: usize) -> Option<Later> {
        match self.dock.tiles.get(index)? {
            Tile::Start => Some(Box::new(|| windows_key(None))),
            Tile::Music => {
                self.set_player(!self.settings.player_open);
                None
            }
            Tile::Bin => Some(Box::new(|| apps::launch("shell:RecycleBinFolder"))),
            Tile::App { windows, .. } => {
                let at = self.front.and_then(|front| windows.iter().position(|w| *w == front));
                match (windows.len(), at) {
                    (0, _) => self.start(index),
                    (1, Some(_)) => {
                        let hwnd = windows[0];
                        Some(Box::new(move || ask(hwnd, SC_MINIMIZE)))
                    }
                    (count, at) => {
                        // Clicking again goes through the windows of the app.
                        let hwnd = windows[at.map_or(0, |at| (at + 1) % count)];
                        Some(Box::new(move || bring_forward(hwnd)))
                    }
                }
            }
        }
    }

    fn act(&mut self, action: Action, rect: Rect, x: f32) -> Option<Later> {
        let front = self.front;
        let ask_front = |what| front.map(|hwnd| Box::new(move || ask(hwnd, what)) as Later);
        match action {
            Action::Menu => return Some(Box::new(show_menu)),
            Action::CloseFront => return ask_front(SC_CLOSE),
            Action::MinimiseFront => return ask_front(SC_MINIMIZE),
            Action::ZoomFront => {
                // SAFETY: plain query.
                let zoomed = front.is_some_and(|hwnd| unsafe { IsZoomed(hwnd).as_bool() });
                return ask_front(if zoomed { SC_RESTORE } else { SC_MAXIMIZE });
            }
            Action::QuickSettings => return Some(Box::new(|| windows_key(Some(VK_A)))),
            Action::Calendar => return Some(Box::new(|| windows_key(Some(VK_N)))),
            Action::Tile(index) => return self.click_tile(index),
            Action::TogglePlayer => self.set_player(!self.settings.player_open),
            Action::HidePlayer => self.set_player(false),
            Action::ResizePlayer => {
                if let Err(error) = self.set_small(!self.settings.player_small) {
                    eprintln!("mochi-desktop: the player could not change size: {error}");
                }
            }
            Action::Previous => self.media.command(Command::Previous),
            Action::PlayPause => self.media.command(Command::PlayPause),
            Action::Next => self.media.command(Command::Next),
            Action::NextStyle => {
                self.settings.lyrics_style = self.settings.style().next().name().to_lowercase();
                self.save();
            }
            Action::AllowLyrics => self.allow_lyrics(true),
            Action::RetryLyrics => self.media.retry(),
            Action::Scrub => {
                let length = self.playing.as_ref().map_or(0.0, |p| p.track.duration);
                let part = f64::from(((x - rect.x) / rect.w).clamp(0.0, 1.0));
                self.media.command(Command::Seek(length * part));
            }
            Action::Line(index) => {
                if let Words::Found(lyrics) = &self.words
                    && let Some(line) = lyrics.lines.get(index)
                {
                    self.media.command(Command::Seek(line.start));
                }
            }
        }
        None
    }

    fn pointer(&mut self, kind: Kind, at: Option<(f32, f32)>) {
        let at = at.filter(|(x, y)| {
            if kind != Kind::Dock {
                return true;
            }
            // Empty space above the dock belongs to whatever is behind it.
            let rest = self.dock.rest_area(self.screen.0 as f32 * 96.0 / self.dpi, self.dock_pane.size.0);
            rest.contains(*x, *y)
                || self.dock_pane.touch.targets.iter().any(|(rect, _)| rect.contains(*x, *y))
        });
        let pane = self.pane(kind);
        let before = pane.touch.hit();
        pane.touch.pointer = at;
        // The bar and player only change when another target is reached.
        pane.dirty |= kind == Kind::Dock || before != pane.touch.hit();
        if kind == Kind::Dock {
            if at.is_some() {
                self.called = true;
                stop_timer(HIDE_DOCK);
            } else {
                set_timer(HIDE_DOCK, 450);
            }
        }
    }

    fn choose(&mut self, choice: Choice) -> Result<()> {
        match choice {
            Choice::Theme(theme) => {
                self.settings.theme = theme;
                self.refresh_design();
            }
            Choice::Shape(shape) => {
                (self.settings.dock_shape, self.dock.shape) = (shape, shape);
                self.place()?;
            }
            Choice::Style(style) => {
                self.settings.lyrics_style = style.name().to_lowercase();
                self.player_pane.dirty = true;
            }
            Choice::Player => self.set_player(!self.settings.player_open),
            Choice::SmallPlayer => self.set_small(!self.settings.player_small)?,
            Choice::Online => self.allow_lyrics(!self.settings.lyrics_online),
            Choice::Quit | Choice::Open | Choice::Keep | Choice::Close => {}
        }
        self.save();
        Ok(())
    }

    fn refresh_design(&mut self) {
        let preferences = Preferences { theme: self.settings.theme, ..Default::default() };
        self.design = Rc::new(preferences.resolve(system_animations()));
        self.redraw_all();
    }

    /// The dock grows and shrinks with the number of apps.
    fn refresh_windows(&mut self) -> Result<()> {
        let before = self.dock.tiles.len();
        self.refresh_tiles();
        self.refresh_front();
        if self.dock.tiles.len() != before { self.place() } else { Ok(()) }
    }
}

fn later(work: Option<Option<Later>>) {
    if let Some(work) = work.flatten() {
        work();
    }
}

fn show_menu() {
    let bar = BAR.get();
    let Some((settings, scale)) = with(|s| (s.settings.clone(), s.dpi / 96.0)) else { return };
    let at = POINT { x: (8.0 * scale) as i32, y: (bar::HEIGHT * scale) as i32 };
    match menu::main(bar, at, &settings) {
        // SAFETY: closes our own window, on its own thread.
        Some(Choice::Quit) => unsafe {
            let _ = DestroyWindow(bar);
        },
        Some(choice) => {
            if let Some(Err(error)) = with(|s| s.choose(choice)) {
                eprintln!("mochi-desktop: that could not be changed: {error}");
            }
        }
        None => {}
    }
}

fn show_app_menu(index: usize, at: POINT) {
    let state = with(|s| match s.dock.tiles.get(index) {
        Some(Tile::App { windows, kept, .. }) => Some((windows.clone(), *kept)),
        _ => None,
    });
    let Some((windows, kept)) = state.flatten() else { return };
    match menu::app(BAR.get(), at, !windows.is_empty(), kept) {
        Some(Choice::Open) => later(with(|s| s.start(index))),
        Some(Choice::Keep) => {
            with(|s| s.keep(index));
            set_timer(PLACE, 10);
        }
        Some(Choice::Close) => windows.into_iter().for_each(|hwnd| ask(hwnd, SC_CLOSE)),
        _ => {}
    }
}

fn timer(id: usize) {
    if id == FRAME {
        frame();
        return;
    }
    if id == CLOCK {
        tick_clock(BAR.get());
        return;
    }
    // If the state is in use, the timer stays and tries again.
    let done = with(|s| {
        stop_timer(id);
        match id {
            WAKE_PLAYER => s.player_pane.dirty = true,
            NEXT_LINE => s.refresh_song(),
            HIDE_DOCK => {
                s.called = s.dock_pane.touch.pointer.is_some();
                s.dock_pane.dirty = true;
            }
            REFRESH => return s.refresh_windows(),
            PLACE => return s.place(),
            _ => {}
        }
        Ok(())
    });
    if let Some(Err(error)) = done {
        eprintln!("mochi-desktop: the windows could not be arranged: {error}");
    }
}

fn point(l: LPARAM) -> (i32, i32) {
    (i32::from(l.0 as i16), i32::from((l.0 >> 16) as i16))
}

pub(super) extern "system" fn window_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let is_bar = hwnd == BAR.get();
    let local = || with(|s| s.kind(hwnd).map(|k| (k, s.dpi / 96.0))).flatten();
    let place = || {
        let (x, y) = point(l);
        local().map(|(kind, scale)| (kind, (x as f32 / scale, y as f32 / scale)))
    };
    match message {
        WM_MOUSEMOVE => {
            if let Some((kind, at)) = place() {
                with(|s| {
                    s.pointer(kind, Some(at));
                    if !std::mem::replace(&mut s.pane(kind).tracking, true) {
                        let size = size_of::<TRACKMOUSEEVENT>() as u32;
                        let mut track = TRACKMOUSEEVENT {
                            cbSize: size,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        };
                        // SAFETY: `track` is valid and names our own window.
                        let _ = unsafe { TrackMouseEvent(&mut track) };
                    }
                });
            }
        }
        WM_MOUSELEAVE => {
            if let Some((kind, _)) = local() {
                with(|s| {
                    s.pane(kind).tracking = false;
                    s.pointer(kind, None);
                });
            }
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if let Some((kind, at)) = place() {
                // SAFETY: our own window, on its own thread.
                unsafe { SetCapture(hwnd) };
                with(|s| {
                    s.pointer(kind, Some(at));
                    let pane = s.pane(kind);
                    pane.touch.pressed = pane.touch.hit().map(|(_, action)| action);
                    pane.dirty = true;
                });
            }
        }
        WM_LBUTTONUP => {
            if let Some((kind, at)) = place() {
                let work = with(|s| {
                    s.pointer(kind, Some(at));
                    let pane = s.pane(kind);
                    let pressed = pane.touch.pressed.take();
                    pane.dirty = true;
                    let (rect, action) = pane.touch.hit()?;
                    if pressed == Some(action) { s.act(action, rect, at.0) } else { None }
                });
                // Last, because it clears what was pressed.
                // SAFETY: no arguments; harmless without a capture.
                let _ = unsafe { ReleaseCapture() };
                later(work);
            }
        }
        WM_CAPTURECHANGED => {
            with(|s| {
                if let Some(kind) = s.kind(hwnd) {
                    s.pane(kind).touch.pressed = None;
                }
            });
        }
        WM_RBUTTONUP => {
            let hit = place().and_then(|(kind, at)| {
                with(|s| {
                    s.pointer(kind, Some(at));
                    s.pane(kind).touch.hit()
                })
                .flatten()
            });
            let (x, y) = point(l);
            let mut at = POINT { x, y };
            // SAFETY: our own window; the out pointer is to a local.
            let _ = unsafe { ClientToScreen(hwnd, &mut at) };
            match hit {
                Some((_, Action::Tile(index))) => show_app_menu(index, at),
                _ if is_bar => show_menu(),
                _ => {}
            }
        }
        WM_NCHITTEST => {
            // The top of the player moves it, except where the buttons are.
            let (x, y) = point(l);
            let mut at = POINT { x, y };
            // SAFETY: our own window; the out pointer is to a local.
            let _ = unsafe { ScreenToClient(hwnd, &mut at) };
            let grip = with(|s| {
                let scale = s.dpi / 96.0;
                let (x, y) = (at.x as f32 / scale, at.y as f32 / scale);
                let targets = &s.player_pane.touch.targets;
                hwnd == s.player_pane.hwnd
                    && y < player::MARGIN + GRIP
                    && !targets.iter().any(|(rect, _)| rect.contains(x, y))
            });
            return LRESULT(if grip == Some(true) { HTCAPTION as isize } else { HTCLIENT as isize });
        }
        WM_NCLBUTTONDBLCLK => {}
        WM_KEYDOWN => {
            let key = VIRTUAL_KEY(w.0 as u16);
            later(with(|s| match key {
                VK_SPACE => s.act(Action::PlayPause, Rect::default(), 0.0),
                VK_ESCAPE => s.act(Action::HidePlayer, Rect::default(), 0.0),
                VK_LEFT | VK_RIGHT => {
                    let playing = s.playing.as_ref().filter(|p| p.can_seek)?;
                    let step = if key == VK_LEFT { -5.0 } else { 5.0 };
                    s.media.command(Command::Seek((playing.position() + step).max(0.0)));
                    None
                }
                _ => None,
            }));
        }
        // Menus and dragging run their own loop inside Windows; keep drawing meanwhile.
        WM_ENTERMENULOOP | WM_ENTERSIZEMOVE => set_timer(FRAME, 16),
        WM_EXITMENULOOP => stop_timer(FRAME),
        WM_EXITSIZEMOVE => {
            stop_timer(FRAME);
            let mut rect = RECT::default();
            // SAFETY: our own window; the out pointer is to a local.
            if unsafe { GetWindowRect(hwnd, &mut rect) }.is_ok() {
                with(|s| {
                    s.settings.player_at = Some((rect.left, rect.top));
                    s.save();
                });
            }
        }
        WM_TIMER => timer(w.0),
        MEDIA => {
            if with(Shell::refresh_media).is_none() {
                set_timer(NEXT_LINE, 50);
            }
        }
        FRONT => {
            if with(Shell::refresh_front).is_none() {
                set_timer(REFRESH, 50);
            }
        }
        APPBAR => {}
        WM_DISPLAYCHANGE | WM_DPICHANGED if is_bar => {
            reserve_bar(hwnd, true);
            set_timer(PLACE, 200);
        }
        WM_SETTINGCHANGE if is_bar => {
            with(Shell::refresh_design);
        }
        WM_POWERBROADCAST if is_bar => {
            tick_clock(hwnd);
            return LRESULT(1);
        }
        WM_ENDSESSION if is_bar && w.0 != 0 => reserve_bar(hwnd, false),
        WM_CLOSE if !is_bar => {
            with(|s| {
                if hwnd == s.player_pane.hwnd {
                    s.set_player(false);
                }
            });
        }
        WM_DESTROY if is_bar => {
            reserve_bar(hwnd, false);
            // Windows is already done with this call, so the state can go now. Left
            // to the end of the process, it would let go of graphics objects while
            // DLLs are unloading, which can crash.
            let shell = SHELL.with(|shell| shell.try_borrow_mut().ok().and_then(|mut shell| shell.take()));
            drop(shell);
            // SAFETY: ends our own message loop.
            unsafe { PostQuitMessage(0) };
        }
        _ if is_bar && message == TASKBAR.get() => reserve_bar(hwnd, true),
        // SAFETY: passes on exactly what Windows sent.
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(0)
}
