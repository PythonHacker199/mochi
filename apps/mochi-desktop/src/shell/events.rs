//! Clicks, menus, timers and news from Windows.

use windows::Win32::System::Diagnostics::Debug::MessageBeep;

use super::*;
use crate::media::Command;
use crate::menu::{self, Choice};
use crate::touch::Action;

pub(super) fn set_timer(id: usize, milliseconds: u32) {
    // SAFETY: a timer on our own window; setting it again moves it.
    unsafe { SetTimer(Some(MAIN.get()), id, milliseconds.max(10), None) };
}

fn stop_timer(id: usize) {
    // SAFETY: stopping a timer that is not running only fails.
    let _ = unsafe { KillTimer(Some(MAIN.get()), id) };
}

/// Updates the clock, and wakes again when the minute changes.
pub(super) fn tick_clock() {
    let now = Now::read();
    set_timer(CLOCK, (60 - u32::from(now.second).min(59)) * 1000 + 50);
    with(|s| {
        (s.now, s.battery, s.notch_pane.dirty) = (now, facts::battery(), true);
        s.redraw_cards(&[Widget::Clock, Widget::Today, Widget::Calendar, Widget::Battery, Widget::Mochi]);
        s.taskbar.measure();
    });
}

fn post(message: u32) {
    // SAFETY: posts to our own window.
    let _ = unsafe { PostMessageW(Some(MAIN.get()), message, WPARAM(0), LPARAM(0)) };
}

extern "system" fn heard(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || child != 0 || hwnd.is_invalid() {
        return;
    }
    if hwnd == BAR.get() {
        post(BAR_MOVED);
    }
    match event {
        EVENT_SYSTEM_FOREGROUND | EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND => {
            post(FRONT);
            set_timer(REFRESH, 200);
        }
        EVENT_SYSTEM_MOVESIZEEND => set_timer(REFRESH, 60),
        // Apps that open or close change the taskbar's buttons.
        EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_DESTROY => {
            // SAFETY: plain queries. A window that is gone has no parent.
            if unsafe { GetAncestor(hwnd, GA_PARENT) == GetDesktopWindow() } {
                set_timer(MEASURE, 350);
                set_timer(REFRESH, 200);
            }
        }
        EVENT_OBJECT_CLOAKED | EVENT_OBJECT_UNCLOAKED => {
            set_timer(MEASURE, 350);
            set_timer(REFRESH, 200);
        }
        _ => {}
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
        (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
        (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
        (EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
        (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
    ] {
        hook(first, last, 0, 0);
    }
    follow_taskbar();
}

/// The taskbar slides when it hides by itself.
fn follow_taskbar() {
    let mut process = 0;
    // SAFETY: ends a hook that this thread made; the out pointer is to a local.
    let thread = unsafe {
        let _ = UnhookWinEvent(BAR_HOOK.get());
        GetWindowThreadProcessId(BAR.get(), Some(&mut process))
    };
    let none = HWINEVENTHOOK(std::ptr::null_mut());
    let change = EVENT_OBJECT_LOCATIONCHANGE;
    BAR_HOOK.set(if thread == 0 { none } else { hook(change, change, process, thread) });
}

impl Shell {
    fn refresh_media(&mut self) {
        let before = self.playing.as_ref().is_some_and(|p| p.playing);
        (self.playing, self.words) = self.media.now();
        if !before && self.playing.as_ref().is_some_and(|p| p.playing) {
            self.loudness.look_again();
        }
        self.notch_pane.dirty = true;
        self.redraw_cards(&[Widget::Music, Widget::Mochi]);
        self.refresh_song();
    }

    /// What the closed notch says about the music, and when that changes.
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
            (self.song, self.notch_pane.dirty) = (song, true);
        }
    }

    fn allow_lyrics(&mut self, on: bool) {
        self.settings.lyrics_online = on;
        self.media.set_online(on);
        self.save();
    }

    fn refresh_focus(&mut self) {
        stop_timer(FOCUS_DONE);
        if self.focus.running() {
            set_timer(FOCUS_DONE, (self.focus.left() * 1000.0) as u32 + 20);
        }
        self.notch_pane.dirty = true;
        self.redraw_cards(&[Widget::Focus, Widget::Mochi]);
    }

    fn act(&mut self, action: Action, rect: Rect, x: f32) {
        match action {
            Action::OpenNotch => self.open_notch(),
            Action::Taller => {
                self.settings.notch_tall = !self.settings.notch_tall;
                self.notch_pane.dirty = true;
                self.save();
            }
            Action::FocusToggle => {
                self.focus.toggle();
                self.refresh_focus();
            }
            Action::FocusReset => {
                self.focus = Focus::default();
                self.refresh_focus();
            }
            Action::Previous => self.media.command(Command::Previous),
            Action::PlayPause => self.media.command(Command::PlayPause),
            Action::Next => self.media.command(Command::Next),
            Action::NextStyle => {
                self.settings.lyrics_style = self.settings.style().next().name().to_lowercase();
                self.notch_pane.dirty = true;
                self.redraw_cards(&[Widget::Music]);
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
    }

    fn pointer(&mut self, kind: Kind, at: Option<(f32, f32)>) {
        let Some(pane) = self.pane(kind) else { return };
        let (before, was_over) = (pane.touch.hit(), pane.touch.pointer.is_some());
        pane.touch.pointer = at;
        // Panels only change when another target is reached.
        pane.dirty |= before != pane.touch.hit();
        if kind == Kind::Notch && was_over != at.is_some() {
            if at.is_some() {
                stop_timer(LEAVE);
                // Passing by must not open it, least of all over another window.
                set_timer(DWELL, if self.notch.mode == Mode::Lip { 420 } else { 160 });
            } else {
                stop_timer(DWELL);
                set_timer(LEAVE, 350);
            }
        }
    }

    /// Starts moving a widget, unless a button was pressed.
    fn grab(&mut self, kind: Kind) {
        let Kind::Widget(kind) = kind else { return };
        let Some(card) = self.cards.iter().find(|card| card.kind == kind) else { return };
        if card.pane.touch.pressed.is_some() || self.settings.widgets_locked {
            return;
        }
        let mut at = POINT::default();
        // SAFETY: the out pointer is to a local.
        if unsafe { GetCursorPos(&mut at) }.is_ok() {
            self.drag = Some((kind, (at.x - card.rect.left, at.y - card.rect.top)));
        }
    }

    /// Moves the widget that is held.
    fn drag(&mut self) {
        let Some((kind, grab)) = self.drag else { return };
        let mut at = POINT::default();
        // SAFETY: the out pointer is to a local.
        if unsafe { GetCursorPos(&mut at) }.is_err() {
            return;
        }
        let rect = |r: RECT| {
            Rect::new(r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32)
        };
        let others: Vec<Rect> = self.cards.iter().filter(|c| c.kind != kind).map(|c| rect(c.rect)).collect();
        let Some(card) = self.cards.iter_mut().find(|card| card.kind == kind) else { return };
        let scale = card.pane.dpi / 96.0;
        let wanted = Rect { x: (at.x - grab.0) as f32, y: (at.y - grab.1) as f32, ..rect(card.rect) };
        let screen = (self.screen.0 as f32, self.screen.1 as f32);
        let (x, y) = widgets::snap(wanted, &others, screen, widgets::GAP * scale);
        let (x, y) = (x.round() as i32, y.round() as i32);
        let (width, height) = (card.rect.right - card.rect.left, card.rect.bottom - card.rect.top);
        card.rect = RECT { left: x, top: y, right: x + width, bottom: y + height };
        let margin = (widgets::MARGIN * scale).round() as i32;
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: our own live window.
        let _ = unsafe { SetWindowPos(card.pane.hwnd, None, x - margin, y - margin, 0, 0, flags) };
    }

    fn drop_card(&mut self) {
        let Some((kind, _)) = self.drag.take() else { return };
        let at = self.cards.iter().find(|card| card.kind == kind).map(|c| (c.rect.left, c.rect.top));
        if let Some(saved) = self.settings.widgets.iter_mut().find(|w| w.kind == kind)
            && saved.at != at
        {
            saved.at = at;
            self.save();
        }
    }

    fn choose(&mut self, choice: Choice) -> Result<()> {
        match choice {
            Choice::Look(look) => {
                self.settings.taskbar = look;
                self.taskbar.measure();
                self.refresh_taskbar()?;
            }
            Choice::Widget(kind) => {
                let before = self.settings.widgets.len();
                self.settings.widgets.retain(|w| w.kind != kind);
                if self.settings.widgets.len() == before {
                    self.settings.widgets.push(Placed { kind, at: None });
                }
                self.make_cards()?;
                self.place()?;
            }
            Choice::Size(size) => {
                self.settings.widget_size = size;
                self.tidy()?;
            }
            Choice::Tidy => self.tidy()?,
            Choice::Lock => self.settings.widgets_locked = !self.settings.widgets_locked,
            Choice::Notch => {
                self.settings.notch = !self.settings.notch;
                self.show();
            }
            Choice::NotchAlways => {
                self.settings.notch_always = !self.settings.notch_always;
                self.rest_notch();
            }
            Choice::NotchTall => {
                self.settings.notch_tall = !self.settings.notch_tall;
                self.notch_pane.dirty = true;
            }
            Choice::Theme(theme) => {
                self.settings.theme = theme;
                self.refresh_design();
            }
            Choice::Style(style) => {
                self.settings.lyrics_style = style.name().to_lowercase();
                self.redraw_all();
            }
            Choice::Online => self.allow_lyrics(!self.settings.lyrics_online),
            Choice::Startup => tray::set_start_with_windows(!tray::starts_with_windows()),
            Choice::Quit => {}
        }
        self.save();
        Ok(())
    }

    fn tidy(&mut self) -> Result<()> {
        self.settings.widgets.iter_mut().for_each(|w| w.at = None);
        self.place()
    }

    fn refresh_design(&mut self) {
        let preferences = Preferences { theme: self.settings.theme, ..Default::default() };
        self.design = Rc::new(preferences.resolve(system_animations()));
        self.dark = taskbar::windows_is_dark();
        self.redraw_all();
    }
}

fn report(result: Option<Result<()>>) {
    if let Some(Err(error)) = result {
        eprintln!("mochi-desktop: that could not be changed: {error}");
    }
}

fn chosen(choice: Option<Choice>) {
    match choice {
        // SAFETY: closes our own window, on its own thread.
        Some(Choice::Quit) => unsafe {
            let _ = DestroyWindow(MAIN.get());
        },
        Some(choice) => report(with(|s| s.choose(choice))),
        None => {}
    }
}

fn timer(id: usize) {
    match id {
        FRAME => {
            frame();
            return;
        }
        CLOCK => return tick_clock(),
        _ => {}
    }
    // If the state is in use, the timer stays and tries again.
    let done = with(|s| {
        stop_timer(id);
        match id {
            WAKE_NOTCH => s.notch_pane.dirty = true,
            WAKE_MUSIC => s.redraw_cards(&[Widget::Music]),
            WAKE_FOCUS => s.redraw_cards(&[Widget::Focus]),
            NEXT_LINE => s.refresh_song(),
            DWELL if s.notch_pane.touch.pointer.is_some() => s.open_notch(),
            LEAVE if s.notch_pane.touch.pointer.is_none() => s.rest_notch(),
            LOAD if s.cards.iter().any(|card| card.kind == Widget::System) => {
                if !s.cover.desktop && !s.cover.full {
                    s.load = s.meter.read();
                    s.redraw_cards(&[Widget::System]);
                }
                set_timer(LOAD, 2000);
            }
            REFRESH => {
                s.refresh_cover();
                s.sink();
                return s.refresh_taskbar();
            }
            MEASURE => s.taskbar.measure(),
            PLACE => return s.place(),
            FOCUS_DONE if s.focus.finish() => {
                s.refresh_focus();
                s.open_notch();
                set_timer(LEAVE, 6000);
                // SAFETY: plays the sound chosen in the Windows settings.
                let _ = unsafe { MessageBeep(MB_ICONASTERISK) };
            }
            _ => {}
        }
        Ok(())
    });
    report(done);
}

fn point(l: LPARAM) -> (i32, i32) {
    (i32::from(l.0 as i16), i32::from((l.0 >> 16) as i16))
}

pub(super) extern "system" fn window_proc(hwnd: HWND, message: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let is_main = hwnd == MAIN.get();
    let place = || {
        let (x, y) = point(l);
        with(|s| {
            let kind = s.kind(hwnd)?;
            let scale = s.pane(kind)?.dpi / 96.0;
            Some((kind, (x as f32 / scale, y as f32 / scale)))
        })
        .flatten()
    };
    match message {
        WM_MOUSEMOVE => {
            if let Some((kind, at)) = place() {
                with(|s| {
                    s.drag();
                    s.pointer(kind, Some(at));
                    if s.pane(kind).is_some_and(|pane| !std::mem::replace(&mut pane.tracking, true)) {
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
            with(|s| {
                let Some(kind) = s.kind(hwnd) else { return };
                if let Some(pane) = s.pane(kind) {
                    pane.tracking = false;
                }
                s.pointer(kind, None);
            });
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if let Some((kind, at)) = place() {
                // SAFETY: our own window, on its own thread.
                unsafe { SetCapture(hwnd) };
                with(|s| {
                    s.pointer(kind, Some(at));
                    let Some(pane) = s.pane(kind) else { return };
                    pane.touch.pressed = pane.touch.hit().map(|(_, action)| action);
                    pane.dirty = true;
                    s.grab(kind);
                });
            }
        }
        WM_LBUTTONUP => {
            if let Some((kind, at)) = place() {
                with(|s| {
                    s.drop_card();
                    s.pointer(kind, Some(at));
                    let Some(pane) = s.pane(kind) else { return };
                    let pressed = pane.touch.pressed.take();
                    pane.dirty = true;
                    if let Some((rect, action)) = pane.touch.hit()
                        && pressed == Some(action)
                    {
                        s.act(action, rect, at.0);
                    }
                });
                // Last, because it clears what was pressed.
                // SAFETY: no arguments; harmless without a capture.
                let _ = unsafe { ReleaseCapture() };
            }
        }
        WM_CAPTURECHANGED => {
            with(|s| {
                s.drop_card();
                if let Some(pane) = s.kind(hwnd).and_then(|kind| s.pane(kind)) {
                    pane.touch.pressed = None;
                }
            });
        }
        WM_RBUTTONUP if !is_main => {
            let (x, y) = point(l);
            let mut at = POINT { x, y };
            // SAFETY: our own window; the out pointer is to a local.
            let _ = unsafe { ClientToScreen(hwnd, &mut at) };
            match with(|s| (s.kind(hwnd), s.settings.clone())) {
                Some((Some(Kind::Widget(kind)), settings)) => {
                    chosen(menu::widget(MAIN.get(), at, kind, settings.widgets_locked));
                }
                Some((Some(Kind::Notch), settings)) => {
                    chosen(menu::main(MAIN.get(), at, &settings, tray::starts_with_windows()));
                }
                _ => {}
            }
        }
        // Clicks never take the keyboard away from the app in front.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        // Menus run their own loop inside Windows; keep drawing meanwhile.
        WM_ENTERMENULOOP => set_timer(FRAME, 16),
        WM_EXITMENULOOP => stop_timer(FRAME),
        WM_TIMER => timer(w.0),
        TRAY => {
            if let Some(at) = tray::asks_for_menu(w, l)
                && let Some(settings) = with(|s| s.settings.clone())
            {
                chosen(menu::main(hwnd, at, &settings, tray::starts_with_windows()));
            }
        }
        MEDIA => {
            if with(Shell::refresh_media).is_none() {
                set_timer(NEXT_LINE, 50);
            }
        }
        FRONT => {
            with(|s| {
                s.refresh_cover();
                s.sink();
            });
        }
        BAR_MOVED | BAR_MEASURED => report(with(Shell::refresh_taskbar)),
        WM_DISPLAYCHANGE | WM_DPICHANGED if is_main => set_timer(PLACE, 300),
        WM_SETTINGCHANGE if is_main => {
            with(Shell::refresh_design);
        }
        WM_POWERBROADCAST if is_main => {
            tick_clock();
            return LRESULT(1);
        }
        WM_ENDSESSION if is_main && w.0 != 0 => taskbar::restore(),
        WM_CLOSE if !is_main => {}
        WM_DESTROY if is_main => {
            taskbar::restore();
            tray::remove(hwnd);
            // Windows is already done with this call, so the state can go now. Left
            // to the end of the process, it would let go of graphics objects while
            // DLLs are unloading, which can crash.
            let shell = SHELL.with(|shell| shell.try_borrow_mut().ok().and_then(|mut shell| shell.take()));
            drop(shell);
            // SAFETY: ends our own message loop.
            unsafe { PostQuitMessage(0) };
        }
        _ if is_main && message == TASKBAR.get() => {
            tray::add(hwnd, TRAY);
            with(|s| BAR.set(s.taskbar.look_again().unwrap_or_default()));
            follow_taskbar();
            set_timer(REFRESH, 500);
        }
        // SAFETY: passes on exactly what Windows sent.
        _ => return unsafe { DefWindowProcW(hwnd, message, w, l) },
    }
    LRESULT(0)
}
