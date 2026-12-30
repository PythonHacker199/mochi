//! Clicks, menus, timers and news from Windows.

use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemServices::{
    GUID_POWER_SAVING_STATUS, GUID_SESSION_DISPLAY_STATUS, MK_SHIFT,
};

use windows::Win32::UI::Shell::HDROP;

use super::*;
use crate::ask::{self, Field};
use crate::history::{Kind as Used, Thing};
use crate::media::Command;
use crate::menu::{self, Choice};
use crate::native;
use crate::pocket;
use crate::settings::{Part, Wall};
use crate::setups;
use crate::studio::designer::Subject;
use crate::studio::options::Section;
use crate::touch::Action;
use crate::verse::Change;

pub(super) fn set_timer(id: usize, milliseconds: u32) {
    // SAFETY: a timer on our own window; setting it again moves it.
    unsafe { SetTimer(Some(MAIN.get()), id, milliseconds.max(10), None) };
}

pub(super) fn stop_timer(id: usize) {
    // SAFETY: stopping a timer that is not running only fails.
    let _ = unsafe { KillTimer(Some(MAIN.get()), id) };
}

/// What to tell when the battery went from one state to the other.
fn battery_news(before: Battery, now: Battery) -> Option<Notice> {
    let passed = |limit: u8| before.percent > limit && now.percent <= limit;
    match (before.charging, now.charging) {
        (false, true) => Some(Notice::Plugged(now.percent)),
        (true, false) => Some(Notice::Unplugged(now.percent)),
        (false, false) if passed(20) || passed(10) => Some(Notice::Low(now.percent)),
        _ => None,
    }
}

/// Updates the clock, and wakes again when the minute changes.
pub(super) fn tick_clock() {
    let now = Now::read();
    set_timer(CLOCK, (60 - u32::from(now.second).min(59)) * 1000 + 50);
    with(|s| {
        let battery = facts::battery();
        let news = s.battery.zip(battery).and_then(|(before, now)| battery_news(before, now));
        (s.now, s.battery, s.notch_pane.dirty) = (now, battery, true);
        if let Some(news) = news {
            s.tell(news);
        }
        if s.has(Widget::World) {
            s.cities = pc::city_times(&s.settings.own.cities);
        }
        s.redraw_cards(Widget::ticks);
    });
}

pub(super) fn post(message: u32) {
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
        EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_DESTROY => {
            // SAFETY: plain queries. A window that is gone has no parent.
            if unsafe { GetAncestor(hwnd, GA_PARENT) == GetDesktopWindow() } {
                set_timer(REFRESH, 200);
            }
        }
        EVENT_OBJECT_CLOAKED | EVENT_OBJECT_UNCLOAKED => set_timer(REFRESH, 200),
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
    for what in [GUID_SESSION_DISPLAY_STATUS, GUID_POWER_SAVING_STATUS] {
        // SAFETY: our own window gets the news until the program ends.
        let _ = unsafe {
            RegisterPowerSettingNotification(HANDLE(MAIN.get().0), &what, DEVICE_NOTIFY_WINDOW_HANDLE)
        };
    }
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
    pub(super) fn refresh_media(&mut self) {
        let before = self.playing.as_ref().is_some_and(|p| p.playing);
        (self.playing, self.words) = self.media.now();
        self.correct_words();
        if !before && self.playing.as_ref().is_some_and(|p| p.playing) {
            self.loudness.look_again();
        }
        self.notch_pane.dirty = true;
        self.redraw_cards(Widget::sings);
        self.refresh_song();
        self.verse_music(before);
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
            if !playing.runs() {
                return name;
            }
            let now = playing.sung();
            let current =
                lyrics.line_at(now).map(|index| &lyrics.lines[index]).filter(|line| now < line.leave());
            let next = lyrics.lines.iter().map(|line| line.start).find(|start| *start > now);
            let change =
                current.map(|line| line.leave()).into_iter().chain(next).fold(f64::INFINITY, f64::min);
            if let Some(wait) = playing.until(change) {
                set_timer(NEXT_LINE, (wait * 1000.0).ceil() as u32 + 1);
            }
            current.map_or(name, mochi_music::Line::row)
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

    pub(super) fn refresh_focus(&mut self) {
        stop_timer(FOCUS_DONE);
        if self.focus.running() {
            set_timer(FOCUS_DONE, (self.focus.left() * 1000.0) as u32 + 20);
        }
        self.notch_pane.dirty = true;
        self.redraw_cards(|kind| matches!(kind, Widget::Focus | Widget::Mochi));
    }

    /// Does what a click asks for. What needs other windows comes back as a choice.
    pub(super) fn act(&mut self, action: Action, rect: Rect, x: f32) -> Option<Choice> {
        if self.island_action(action) {
            return None;
        }
        match action {
            Action::Widgets(_)
            | Action::Section(_)
            | Action::Shelf(_)
            | Action::Look(_)
            | Action::Large
            | Action::Draft(_)
            | Action::Paint(_)
            | Action::Screen(_)
            | Action::Arrange(_)
            | Action::Page(_)
            | Action::Part(_)
            | Action::Group(_)
            | Action::Choose(_) => {
                return self.gallery_action(action);
            }
            Action::Edit(kind) => return Some(Choice::Edit(kind)),
            Action::Open(index) => return Some(Choice::Open(index)),
            Action::Dock(index) | Action::Quick(index) => return Some(Choice::DockOpen(index)),
            Action::OpenClip(index) => return Some(Choice::Address(index)),
            Action::NotchSettings => return Some(Choice::NotchSettings),
            Action::DockAdd => return Some(Choice::DockAdd),
            Action::Task(index) => {
                if let Some(task) = self.settings.own.tasks.get_mut(index) {
                    task.done = !task.done;
                    self.redraw_cards(|kind| kind == Widget::Tasks);
                    self.notch_pane.dirty = true;
                    self.save();
                }
            }
            Action::NextPhoto => {
                self.photos.next();
                set_timer(PHOTO, PHOTO_TIME);
            }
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
                self.focus = self.focus.again();
                self.refresh_focus();
            }
            Action::Tab(tab) => self.turn_notch(tab),
            Action::Volume => self.set_volume((x - rect.x) / rect.w),
            Action::Later | Action::Delay => self.slide_words(action, (x - rect.x) / rect.w),
            Action::AppVolume(index) => {
                self.mixer.set_app(index, (x - rect.x) / rect.w);
                self.notch_pane.dirty = true;
            }
            Action::Mute => self.mixer.toggle_mute(),
            Action::File(index) => return Some(Choice::File(index)),
            Action::ForgetFile(index) => {
                if index < self.pocket.files.len() {
                    self.pocket.files.remove(index);
                }
                self.notch_pane.dirty = true;
            }
            Action::ClearFiles => {
                self.pocket.files.clear();
                self.notch_pane.dirty = true;
            }
            Action::KeepTexts => return Some(Choice::Texts),
            Action::Previous => self.media.command(Command::Previous),
            Action::PlayPause => self.media.command(Command::PlayPause),
            Action::Next => self.media.command(Command::Next),
            Action::Shuffle => {
                if let Some(on) = self.playing.as_ref().and_then(|p| p.shuffle) {
                    self.media.command(Command::Shuffle(!on));
                }
            }
            Action::Repeat => {
                if let Some(how) = self.playing.as_ref().and_then(|p| p.repeat) {
                    self.media.command(Command::Repeat(how.next()));
                }
            }
            Action::NextStyle => {
                self.settings.lyrics_style = self.settings.style().next().name().to_lowercase();
                self.notch_pane.dirty = true;
                self.redraw_cards(|kind| kind == Widget::Music);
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
                let later = self.playing.as_ref().map_or(0.0, |playing| playing.later);
                if let Words::Found(lyrics) = &self.words
                    && let Some(line) = lyrics.lines.get(index)
                {
                    if lyrics.sync == mochi_music::Sync::None {
                        self.turn_to(index);
                    } else {
                        self.media.command(Command::Seek((line.start + later).max(0.0)));
                    }
                }
            }
            Action::Turn(by) => self.turn(by.into()),
            // Done before.
            Action::Span(_)
            | Action::WatchToggle
            | Action::WatchReset
            | Action::FocusFor(_)
            | Action::ForgetTask(_)
            | Action::ClearTasks
            | Action::Filter(_)
            | Action::CopyAgain(_)
            | Action::PinClip(_)
            | Action::ForgetClip(_)
            | Action::Type(_)
            | Action::Untype(_)
            | Action::Hold
            | Action::Capture
            | Action::CaptureArea
            | Action::Microphone => {}
        }
        None
    }

    /// From 0 to 1.
    fn set_volume(&mut self, level: f32) {
        self.mixer.set(level);
        self.refresh_volume();
    }

    fn refresh_volume(&mut self) {
        let volume = self.mixer.volume();
        if volume == self.volume {
            return;
        }
        self.volume = volume;
        self.verse.dirty();
        if let Some(volume) = volume {
            self.tell(Notice::Volume(volume));
        }
    }

    /// The wheel over the notch: up and down for the volume, sideways for the song.
    fn wheel(&mut self, kind: Kind, amount: i16, sideways: bool) {
        let turns = f32::from(amount) / 120.0;
        if kind == Kind::Gallery {
            return self.scroll_gallery(turns);
        }
        if !matches!(kind, Kind::Notch | Kind::Player | Kind::Full) {
            return;
        }
        let on = self.pane(kind).and_then(|pane| pane.touch.hit()).map(|(_, action)| action);
        if !sideways && kind == Kind::Notch && self.scroll_island(on, turns) {
            return;
        }
        if self.is_untimed() && matches!(on, Some(Action::Line(_) | Action::Turn(_))) {
            if amount != 0 {
                self.turn(if amount > 0 { -1 } else { 1 });
            }
        } else if !sideways {
            if let Some(volume) = self.volume {
                // A quiet song that was off starts quietly again.
                let from = if volume.muted { 0.0 } else { volume.level };
                self.set_volume(((from + turns * 0.02) * 100.0).round() / 100.0);
            }
        } else if self.swiped.is_none_or(|last| last.elapsed().as_millis() > 600) && amount != 0 {
            // One swipe sends many messages.
            self.swiped = Some(Instant::now());
            self.media.command(if amount > 0 { Command::Next } else { Command::Previous });
        }
    }

    /// Moves a slider that is held.
    fn slide(&mut self, kind: Kind, at: (f32, f32)) {
        let Some(touch) = self.pane(kind).map(|pane| &pane.touch) else { return };
        let Some(pressed) = touch.pressed.filter(|action| action.slides()) else { return };
        if let Some((rect, _)) = touch.targets.iter().find(|(_, action)| *action == pressed).copied() {
            self.act(pressed, rect, at.0);
        }
    }

    /// The file on the shelf that the person has started to drag.
    fn lift_file(&mut self, kind: Kind, at: (f32, f32)) -> Option<PathBuf> {
        let grip = self.grip;
        let touch = &mut self.pane(kind)?.touch;
        let Some(Action::File(index)) = touch.pressed else { return None };
        if (at.0 - grip.0).hypot(at.1 - grip.1) < 6.0 {
            return None;
        }
        touch.pressed = None;
        self.pocket.files.get(index).cloned()
    }

    /// Windows tells about the clipboard only while the notch has a use for it.
    pub(super) fn follow_clipboard(&self) {
        let wanted = self.settings.notch && (self.settings.notch_notices || self.settings.notch_texts);
        // SAFETY: our own window. Removing first keeps it in the list once.
        unsafe {
            let _ = RemoveClipboardFormatListener(MAIN.get());
            if wanted {
                let _ = AddClipboardFormatListener(MAIN.get());
            }
        }
    }

    fn pointer(&mut self, kind: Kind, at: Option<(f32, f32)>) {
        let Some(pane) = self.pane(kind) else { return };
        let (before, last) = (pane.touch.hit(), pane.touch.pointer);
        let was_over = last.is_some();
        pane.touch.pointer = at;
        // Panels only change when another target is reached.
        pane.dirty |= before != pane.touch.hit();
        // This one shows its buttons as soon as the pointer is on it.
        pane.dirty |= kind == Kind::Player && was_over != at.is_some();
        if kind == Kind::Gallery
            && was_over
            && at.is_some_and(|at| Some(at) != last)
            && let Some(gallery) = &mut self.gallery
        {
            // The mouse takes over from the keyboard, but only once it moves: Windows
            // also reports a mouse that lies still when a window appears under it.
            gallery.pane.dirty |= gallery.studio.focus.take().is_some();
        }
        if kind == Kind::Dock && was_over != at.is_some() {
            if at.is_some() {
                stop_timer(DOCK_LEAVE);
                if self.dock.tucked() {
                    set_timer(DOCK_DWELL, self.settings.dock.reveal.milliseconds());
                }
            } else {
                stop_timer(DOCK_DWELL);
                set_timer(DOCK_LEAVE, 450);
            }
        }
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

    /// Moves the dock, if it is held and may lie anywhere.
    fn drag_dock(&mut self) {
        let Some((grip, moving)) = self.dock_grip else { return };
        let (mut at, scale) = (POINT::default(), self.dock_pane.dpi / 96.0);
        // SAFETY: the out pointer is to a local.
        if unsafe { GetCursorPos(&mut at) }.is_err() {
            return;
        }
        let Some(panel) = self.dock_place() else { return };
        let (x, y) = (at.x - grip.0, at.y - grip.1);
        // A click is not a move.
        if !moving && (x as f32 - panel.x).hypot(y as f32 - panel.y) < 6.0 * scale {
            return;
        }
        self.dock_grip = Some((grip, true));
        self.dock_pane.touch.pressed = None;
        self.settings.dock.at = Some((x, y));
        report(Some(self.place_dock().map(|_| ())));
    }

    /// Moves the icon that is held to the place under the pointer.
    fn sort_dock(&mut self, at: (f32, f32)) {
        let scale = self.dock_pane.dpi / 96.0;
        let held = match (self.sorting, self.dock_pane.touch.pressed) {
            (Some(index), _) => index,
            (None, Some(Action::Dock(index))) if (at.0 - self.grip.0).hypot(at.1 - self.grip.1) > 8.0 => {
                // It is not a click any more.
                self.dock_pane.touch.pressed = None;
                self.sorting = Some(index);
                index
            }
            _ => return,
        };
        let items = &mut self.settings.dock.items;
        if let Some(to) = self.dock.nearest(at, scale).filter(|to| *to < items.len() && held < items.len())
            && to != held
        {
            let item = items.remove(held);
            items.insert(to, item);
            self.sorting = Some(to);
            self.dock.read(&self.settings.dock);
            self.dock_pane.dirty = true;
        }
    }

    fn drop_sorted(&mut self) {
        if self.sorting.take().is_some() {
            self.save();
            self.redraw_gallery();
        }
    }

    /// Lets go of the dock, and lets the widgets make room.
    fn drop_dock(&mut self) {
        if let Some((_, true)) = self.dock_grip.take() {
            // Where it really is, and not where the pointer would have liked it.
            self.settings.dock.at = self.dock_place().map(|r| (r.x as i32, r.y as i32));
            self.save();
            report(Some(self.place()));
        }
    }

    /// Starts moving a widget or the dock, unless a button was pressed.
    fn grab(&mut self, kind: Kind) {
        // Icons are sorted by dragging, so the dock itself is held anywhere else.
        let icon = matches!(self.dock_pane.touch.pressed, Some(Action::Dock(_)));
        if kind == Kind::Dock && self.settings.dock.place == dock::Place::Custom && !icon {
            let mut at = POINT::default();
            // SAFETY: the out pointer is to a local.
            if let Some(panel) = self.dock_place().filter(|_| unsafe { GetCursorPos(&mut at) }.is_ok()) {
                self.dock_grip = Some(((at.x - panel.x as i32, at.y - panel.y as i32), false));
            }
        }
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
        let screen = self.outside.screen_at(at.x as f32, at.y as f32);
        let (free, others) = (screen.map_or(self.free, |screen| screen.free), self.others(kind));
        let Some(card) = self.cards.iter_mut().find(|card| card.kind == kind) else { return };
        let scale = card.pane.dpi / 96.0;
        let wanted = Rect { x: (at.x - grab.0) as f32, y: (at.y - grab.1) as f32, ..layout::rect(card.rect) };
        let (x, y) = widgets::snap(wanted, &others, free, widgets::GAP * scale);
        self.move_card(kind, (x.round() as i32, y.round() as i32));
    }

    /// What a widget must not lie on. The overlays of MusicVerse make room by themselves.
    fn others(&self, kind: Widget) -> Vec<Rect> {
        let cards = self.cards.iter().filter(|c| c.kind != kind && c.fits).map(|c| layout::rect(c.rect));
        cards.chain(self.notch_place()).chain(self.dock_place()).collect()
    }

    fn move_card(&mut self, kind: Widget, (x, y): (i32, i32)) {
        let Some(card) = self.cards.iter_mut().find(|card| card.kind == kind) else { return };
        let scale = card.pane.dpi / 96.0;
        let (width, height) = (card.rect.right - card.rect.left, card.rect.bottom - card.rect.top);
        card.rect = RECT { left: x, top: y, right: x + width, bottom: y + height };
        let margin = (widgets::MARGIN * scale).round() as i32;
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: our own live window.
        let _ = unsafe { SetWindowPos(card.pane.hwnd, None, x - margin, y - margin, 0, 0, flags) };
        // Another part of the wallpaper lies behind it now.
        if self.looks_through(kind)
            && let Some(pane) = self.pane(Kind::Widget(kind))
        {
            pane.dirty = true;
        }
    }

    fn drop_card(&mut self) {
        let Some((kind, _)) = self.drag.take() else { return };
        let Some(card) = self.cards.iter().find(|card| card.kind == kind) else { return };
        let (rect, gap) = (layout::rect(card.rect), widgets::GAP * card.pane.dpi / 96.0);
        // It belongs to the screen that its middle is on.
        let screen = self.outside.screen_at(rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let screen = screen.or(self.outside.screens.first());
        let number = screen.filter(|screen| !screen.main).map(Screen::number);
        let free = screen.map_or(self.free, |screen| screen.free);
        let moved = card.screen != number;
        // Let go on top of something else, it goes to the nearest free place.
        let place = nearest_free(rect, &self.others(kind), free, gap);
        let Some((x, y)) = place.map(|(x, y)| (x.round() as i32, y.round() as i32)) else { return };
        if (x, y) != (card.rect.left, card.rect.top) {
            self.move_card(kind, (x, y));
        }
        let at = Some((x, y));
        if let Some(saved) = self.settings.widgets.iter_mut().find(|w| w.kind == kind)
            && saved.at != at
        {
            // The person's own place counts from now on.
            (saved.at, saved.spot, saved.screen) = (at, None, number);
            self.save();
            if moved {
                // Another screen can have other sizes.
                report(Some(self.place()));
            }
        }
    }

    /// What a choice puts on the desktop, for the list of what was used.
    fn note(&mut self, choice: Choice) {
        let thing = match choice {
            Choice::Setup(setup) => Thing::Setup(setup),
            Choice::Wallpaper(Some(scene)) | Choice::Wall(_, Some(scene)) => Thing::Wallpaper(scene),
            Choice::Skin(skin) => Thing::Look(skin),
            // Only what was added.
            Choice::Widget(kind) if !self.settings.widgets.iter().any(|w| w.kind == kind) => {
                Thing::Widget(kind)
            }
            _ => return,
        };
        self.remember(thing.kind(), thing.value());
    }

    fn choose(&mut self, choice: Choice) -> Result<()> {
        self.note(choice);
        match choice {
            Choice::Taskbar(mode) => {
                self.settings.taskbar = mode;
                self.refresh_backdrop();
                self.place()?;
            }
            Choice::SetupBar(bar) => self.settings.setup_bar = bar,
            Choice::Windows(switch) => {
                if !native::toggle(&mut self.settings.windows_changed, switch) {
                    tray::say(MAIN.get(), "Windows did not allow it", switch.label());
                }
                // Windows takes a moment to move or paint its taskbar.
                set_timer(PLACE, 500);
                self.outside.switches = native::switches();
            }
            Choice::WindowsBack => {
                if !native::restore(&mut self.settings.windows_changed) {
                    tray::say(MAIN.get(), "Not everything could be put back", "Windows did not allow it.");
                }
                set_timer(PLACE, 500);
                self.outside.switches = native::switches();
            }
            Choice::Gaming => {
                self.settings.gaming = !self.settings.gaming;
                self.follow_clipboard();
                self.refresh_wallpaper();
                self.place()?;
            }
            Choice::DockShow => {
                self.dock.called = true;
                self.refresh_dock();
                set_timer(DOCK_LEAVE, 5000);
            }
            Choice::DockRemove(index) => {
                if index < self.settings.dock.items.len() {
                    self.settings.dock.items.remove(index);
                }
                self.place()?;
            }
            Choice::DockMove(index, on) => {
                let items = &mut self.settings.dock.items;
                let other = if on { Some(index + 1) } else { index.checked_sub(1) };
                if let Some(other) = other.filter(|other| (*other).max(index) < items.len()) {
                    items.swap(index, other);
                }
                self.place()?;
            }
            Choice::DockPlace(place) => {
                // It starts where it is now.
                if place == dock::Place::Custom && self.settings.dock.at.is_none() {
                    self.settings.dock.at = self.dock_place().map(|r| (r.x as i32, r.y as i32));
                }
                self.settings.dock.place = place;
                self.place()?;
            }
            Choice::DockHiding(hiding) => {
                self.settings.dock.hiding = hiding;
                self.refresh_dock();
            }
            Choice::DockReveal(reveal) => self.settings.dock.reveal = reveal,
            Choice::DockPace(pace) => self.settings.dock.pace = pace,
            Choice::DockSize(size) => {
                self.settings.dock.size = size;
                self.place()?;
            }
            Choice::DockScreen(index) => {
                if let Some(screen) = self.outside.screens.get(index) {
                    self.settings.dock.screen = screen.name.clone();
                }
                self.place()?;
            }
            Choice::DockStyle(style) => {
                self.settings.dock.style = style;
                self.place()?;
            }
            Choice::DockSpacing(spacing) => {
                self.settings.dock.spacing = spacing;
                self.place()?;
            }
            Choice::DockHover(hover) => {
                (self.settings.dock.hover, self.dock_pane.dirty) = (hover, true);
            }
            Choice::DockPlain(index) => {
                if let Some(item) = self.settings.dock.items.get(index) {
                    self.settings.dock.icons.remove(item);
                }
                self.place()?;
            }
            Choice::BarLook(look) => {
                // Whoever chooses a look wants to see it.
                (self.settings.bar_look, self.plate.dirty) = (Some(look), true);
                self.refresh_backdrop();
            }
            Choice::BarColor(color) => (self.settings.bar_color, self.plate.dirty) = (color, true),
            Choice::BarSolid(solid) => (self.settings.bar_solid, self.plate.dirty) = (solid, true),
            Choice::Wall(number, scene) => {
                self.settings.walls.retain(|wall| wall.screen != number);
                if let Some(scene) = scene {
                    self.settings.walls.push(Wall { screen: number, wallpaper: scene.slug().to_owned() });
                }
                self.refresh_wallpaper();
                self.redraw_all();
            }
            Choice::Fit(fit) => {
                self.settings.wallpaper_fit = fit;
                self.refresh_wallpaper();
            }
            Choice::Keep(keep) => {
                self.settings.wallpaper_keep = keep;
                self.refresh_wallpaper();
            }
            Choice::Favourite(scene) => self.settings.toggle_favourite(scene),
            Choice::Smooth(smooth) => {
                self.settings.smooth = smooth;
                self.refresh_wallpaper();
            }
            Choice::Measure(every) => self.settings.measure = every,
            Choice::Remember => {
                self.settings.remember = !self.settings.remember;
                if !self.settings.remember {
                    self.history.clear();
                }
            }
            Choice::ClearHistory => self.history.clear(),
            Choice::NotchLayout(layout) => {
                (self.settings.notch_layout, self.notch_pane.dirty) = (layout, true);
            }
            Choice::NotchScreen(number) => {
                self.settings.notch_screen = number;
                self.place()?;
                self.refresh_cover();
            }
            Choice::WidgetScreen(kind, number) => {
                if let Some(widget) = self.settings.widgets.iter_mut().find(|w| w.kind == kind) {
                    (widget.screen, widget.at, widget.spot) = (number, None, None);
                }
                self.place()?;
            }
            Choice::BarEffect(effect) => {
                self.settings.bar_effect = effect;
                self.dock_pane.dirty = true;
                self.refresh_backdrop();
            }
            Choice::Widget(kind) => {
                let before = self.settings.widgets.len();
                self.settings.widgets.retain(|w| w.kind != kind);
                if self.settings.widgets.len() == before {
                    self.settings.widgets.push(Placed::new(kind));
                }
                self.make_cards()?;
                self.place()?;
            }
            Choice::Size(size) => {
                self.settings.widget_size = size;
                self.tidy()?;
            }
            Choice::WidgetSize(kind, size) => {
                if let Some(widget) = self.settings.widgets.iter_mut().find(|w| w.kind == kind) {
                    widget.size = size;
                }
                self.place()?;
            }
            Choice::Tidy => self.tidy()?,
            Choice::Lock => self.settings.widgets_locked = !self.settings.widgets_locked,
            Choice::Notch => {
                self.settings.notch = !self.settings.notch;
                self.follow_clipboard();
                self.place()?;
            }
            Choice::NotchAlways => {
                self.settings.notch_always = !self.settings.notch_always;
                self.rest_notch();
            }
            Choice::NotchTall => {
                self.settings.notch_tall = !self.settings.notch_tall;
                self.notch_pane.dirty = true;
            }
            Choice::NotchForm(form) => (self.settings.notch_form, self.notch_pane.dirty) = (form, true),
            Choice::NotchPaint(paint) => (self.settings.notch_paint, self.notch_pane.dirty) = (paint, true),
            Choice::NotchColors(colors) => {
                (self.settings.notch_colors, self.notch_pane.dirty) = (colors, true);
                // Colours that nobody could see would look like a mistake.
                if self.settings.notch_paint == notch::Paint::Black {
                    self.settings.notch_glow = true;
                }
            }
            Choice::NotchGlow => {
                self.settings.notch_glow = !self.settings.notch_glow;
                self.notch_pane.dirty = true;
            }
            Choice::NotchSigns => {
                self.settings.notch_signs = !self.settings.notch_signs;
                self.notch_pane.dirty = true;
            }
            Choice::Notices => {
                self.settings.notch_notices = !self.settings.notch_notices;
                self.follow_clipboard();
            }
            Choice::Texts => {
                self.settings.notch_texts = !self.settings.notch_texts;
                self.pocket.forget_clips();
                self.notch_pane.dirty = true;
                self.follow_clipboard();
            }
            Choice::Theme(theme) => {
                self.settings.theme = theme;
                self.refresh_design();
            }
            Choice::Style(style) => {
                self.settings.lyrics_style = style.name().to_lowercase();
                self.redraw_all();
            }
            Choice::Setup(setup) => self.use_scene(&setup.scene())?,
            Choice::Mine(index) => {
                if let Some(file) = self.scenes.get(index).cloned() {
                    self.remember(Used::Mine, file.name.clone());
                    self.use_scene(&file.scene)?;
                }
            }
            Choice::Undo => {
                setups::undo(&mut self.settings);
                self.show_scene()?;
                // The pictures show the desktop that came back.
                if let Some(gallery) = &mut self.gallery {
                    gallery.studio.desk.open(Subject::Desktop);
                }
            }
            Choice::Skin(skin) => {
                self.settings.skin = skin;
                self.settings.widgets.iter_mut().for_each(|w| w.skin = None);
                self.refresh_backdrop();
                self.redraw_all();
            }
            Choice::Effect(effect) => {
                self.settings.effect = effect;
                self.settings.widgets.iter_mut().for_each(|w| w.effect = None);
                self.refresh_backdrop();
                self.redraw_all();
            }
            Choice::WidgetSkin(kind, skin) => {
                if let Some(widget) = self.settings.widgets.iter_mut().find(|w| w.kind == kind) {
                    widget.skin = skin;
                }
                self.refresh_backdrop();
                self.redraw_cards(|other| other == kind);
            }
            Choice::WidgetEffect(kind, effect) => {
                if let Some(widget) = self.settings.widgets.iter_mut().find(|w| w.kind == kind) {
                    widget.effect = effect;
                }
                self.refresh_backdrop();
                self.redraw_cards(|other| other == kind);
            }
            Choice::City(index) => {
                self.settings.own.toggle_city(index);
                self.refresh_own();
                self.redraw_cards(|kind| kind == Widget::World);
            }
            Choice::Wallpaper(scene) => {
                self.settings.wallpaper = scene.map_or_else(String::new, |scene| scene.slug().to_owned());
                self.refresh_wallpaper();
            }
            Choice::OnBattery => {
                self.settings.wallpaper_on_battery = !self.settings.wallpaper_on_battery;
                self.refresh_wallpaper();
            }
            Choice::Online => self.allow_lyrics(!self.settings.lyrics_online),
            Choice::Startup => tray::set_start_with_windows(!tray::starts_with_windows()),
            Choice::Reset(part) => {
                self.settings.reset(part);
                self.show_scene()?;
                self.refresh_wallpaper();
                self.rest_notch();
            }
            // These have windows of their own and are handled before.
            Choice::Music(_)
            | Choice::Scene(_)
            | Choice::DockIcon(_)
            | Choice::WallFile(_)
            | Choice::Backup
            | Choice::Restore
            | Choice::Files
            | Choice::Edit(_)
            | Choice::Open(_)
            | Choice::DockOpen(_)
            | Choice::DockAdd
            | Choice::WindowsPage(_)
            | Choice::File(_)
            | Choice::Address(_)
            | Choice::NotchSettings
            | Choice::WallpaperFile
            | Choice::Gallery
            | Choice::Quit => {}
        }
        self.redraw_gallery();
        self.save();
        Ok(())
    }

    fn tidy(&mut self) -> Result<()> {
        self.settings.widgets.iter_mut().for_each(|w| (w.at, w.spot) = (None, None));
        self.place()
    }

    pub(super) fn refresh_design(&mut self) {
        let preferences = Preferences { theme: self.settings.theme, ..Default::default() };
        let design = preferences.resolve(system_animations());
        self.looks = looks(&design);
        self.design = Rc::new(design);
        self.dark = taskbar::windows_is_dark();
        self.redraw_all();
        self.refresh_wallpaper();
        self.color_gallery();
        self.redraw_gallery();
    }
}

pub(super) fn report(result: Option<Result<()>>) {
    if let Some(Err(error)) = result {
        eprintln!("mochi-desktop: that could not be changed: {error}");
    }
}

pub(super) fn chosen(choice: Option<Choice>) {
    match choice {
        // SAFETY: closes our own window, on its own thread.
        Some(Choice::Quit) => unsafe {
            let _ = DestroyWindow(MAIN.get());
        },
        Some(Choice::Music(change)) => {
            if let Change::Preset(preset) = change {
                let thing = Thing::Music(preset);
                with(|s| s.remember(thing.kind(), thing.value()));
            }
            music::chosen(change);
        }
        Some(Choice::Scene(step)) => scenes::chosen(step),
        Some(Choice::Backup) => scenes::backup(),
        Some(Choice::Restore) => scenes::restore(),
        Some(Choice::Reset(Part::All)) => {
            let question = "Put all settings back to the first day?\n\nYour notes, tasks, scenes, themes and what is \
                            in the dock stay. Everything else goes back.";
            if scenes::sure(question) {
                report(with(|s| s.choose(Choice::Reset(Part::All))));
            }
        }
        Some(Choice::Files) => {
            let folder = with(|s| s.file.parent().map(|folder| folder.to_string_lossy().into_owned()));
            if let Some(folder) = folder.flatten() {
                apps::open(&folder);
            }
        }
        Some(Choice::DockIcon(index)) => choose_icon(index),
        Some(Choice::WallFile(number)) => choose_wallpaper(Some(number)),
        Some(Choice::Edit(kind)) => edit(kind),
        Some(Choice::Open(index)) => open(index),
        Some(Choice::File(index)) => {
            if let Some(file) = with(|s| s.pocket.files.get(index).cloned()).flatten() {
                pocket::open(&file);
            }
        }
        Some(Choice::WallpaperFile) => choose_wallpaper(None),
        Some(Choice::DockOpen(index)) => {
            let item = with(|s| {
                // It has done its work.
                s.dock.called = false;
                s.settings.dock.items.get(index).cloned()
            });
            if let Some(item) = item.flatten()
                && !apps::open(&item)
            {
                eprintln!("mochi-desktop: {item} could not be opened");
            }
        }
        Some(Choice::DockAdd) => {
            if let Some(file) = asking(ask::app) {
                add_to_dock([file]);
            }
        }
        Some(Choice::WindowsPage(page)) => {
            apps::open(page.address());
        }
        Some(Choice::Gallery) => gallery::open(),
        Some(Choice::NotchSettings) => {
            gallery::open();
            with(|s| {
                s.gallery_action(Action::Page(Page::Settings));
                s.gallery_action(Action::Section(Section::Notch));
            });
        }
        Some(Choice::Address(index)) => {
            if let Some(address) = with(|s| s.address(index)).flatten() {
                apps::open(&address);
            }
        }
        Some(choice) => report(with(|s| s.choose(choice))),
        None => {}
    }
}

/// Opens one of the places of the shortcuts widget.
fn open(index: usize) {
    if let Some((_, _, place)) = widgets::PLACES.get(index) {
        apps::open(place);
    }
}

fn add_to_dock(files: impl IntoIterator<Item = String>) {
    report(with(|s| {
        if s.settings.dock.add(files) == 0 {
            tray::say(MAIN.get(), "Nothing was added", "It is in the dock already, or the dock is full.");
        }
        s.save();
        s.place()
    }));
}

/// Shows a window that waits for the person, while everything else goes on.
pub(super) fn asking<T>(ask: impl FnOnce(HWND) -> Option<T>) -> Option<T> {
    thread_local!(static BUSY: Cell<bool> = const { Cell::new(false) });
    if BUSY.replace(true) {
        return None;
    }
    set_timer(FRAME, 33);
    // In front of the gallery, if the person is there.
    let gallery = with(|s| s.gallery.as_ref().map(|gallery| gallery.pane.hwnd)).flatten();
    let answer = ask(gallery.unwrap_or(MAIN.get()));
    stop_timer(FRAME);
    BUSY.set(false);
    answer
}

/// Hands a file from the shelf to wherever the person lets it go.
fn drag_out(hwnd: HWND, file: &std::path::Path) {
    // SAFETY: no arguments; Windows takes the mouse over next.
    let _ = unsafe { ReleaseCapture() };
    // Windows runs its own loop meanwhile.
    set_timer(FRAME, 33);
    if let Err(error) = pocket::drag_out(hwnd, file) {
        eprintln!("mochi-desktop: {} could not be dragged: {error}", file.display());
    }
    stop_timer(FRAME);
    set_timer(LEAVE, 600);
}

/// Lets the person type or choose what a widget shows.
fn edit(kind: Widget) {
    let Some((own, now)) = with(|s| (s.settings.own.clone(), s.now.clone())) else { return };
    let changed = asking(|owner| {
        let mut own = own;
        let ok = match kind {
            Widget::Weather | Widget::Sidebar => {
                let mut fields = [("City", Field::Line(own.city.clone()))];
                let note =
                    "MOCHI asks open-meteo.com for the weather there. Only the name of the city is sent.";
                let ok = ask::form(owner, "Weather", &mut fields, note);
                if let [(_, Field::Line(city))] = fields {
                    own.city = city.trim().to_owned();
                }
                ok
            }
            Widget::Note => {
                let mut fields = [("Your note", Field::Lines(own.note.clone()))];
                let ok = ask::form(owner, "Note", &mut fields, "");
                if let [(_, Field::Lines(note))] = fields {
                    own.note = note;
                }
                ok
            }
            Widget::Tasks => {
                let list: Vec<_> = own.tasks.iter().map(|task| task.text.as_str()).collect();
                let mut fields = [("One task on each line", Field::Lines(list.join("\n")))];
                let ok = ask::form(owner, "Tasks", &mut fields, "");
                if let [(_, Field::Lines(list))] = &fields {
                    own.set_tasks(list);
                }
                ok
            }
            Widget::Countdown => {
                let day = own.event_day.unwrap_or((now.year + 1, 1, 1));
                let name = if own.event_day.is_some() { own.event.clone() } else { "New Year".to_owned() };
                let mut fields =
                    [("What are you looking forward to?", Field::Line(name)), ("When", Field::Date(day))];
                let ok = ask::form(owner, "Countdown", &mut fields, "");
                if let [(_, Field::Line(name)), (_, Field::Date(day))] = fields {
                    (own.event, own.event_day) = (name.trim().to_owned(), Some(day));
                }
                ok
            }
            Widget::Photo => {
                let folder = ask::folder(owner, "Choose a folder with pictures");
                let ok = folder.is_some();
                own.photos = folder.unwrap_or_default();
                ok
            }
            _ => false,
        };
        ok.then_some(own)
    });
    if let Some(own) = changed {
        with(|s| {
            s.settings.own = own;
            s.refresh_own();
            s.redraw_cards(|_| true);
            s.save();
        });
    }
}

/// Another picture for something in the dock.
fn choose_icon(index: usize) {
    let kinds = ["ico", "png", "jpg", "jpeg", "bmp", "webp"];
    if let Some(file) = asking(|owner| ask::file(owner, "Choose an icon", "Icons and pictures", &kinds)) {
        report(with(|s| {
            if let Some(item) = s.settings.dock.items.get(index).cloned() {
                s.settings.dock.icons.insert(item, file);
            }
            s.redraw_gallery();
            s.save();
            s.place()
        }));
    }
}

/// For all screens, or for the one with this number.
fn choose_wallpaper(number: Option<u8>) {
    let kinds: Vec<_> = wallpaper::VIDEOS.into_iter().chain(wallpaper::PICTURES).collect();
    if let Some(file) =
        asking(|owner| ask::file(owner, "Choose a film or a picture", "Films and pictures", &kinds))
    {
        with(|s| {
            match number {
                None => s.settings.wallpaper = file,
                Some(screen) => {
                    s.settings.walls.retain(|wall| wall.screen != screen);
                    s.settings.walls.push(Wall { screen, wallpaper: file });
                }
            }
            s.refresh_wallpaper();
            s.redraw_gallery();
            s.save();
        });
    }
}

fn timer(id: usize) {
    match id {
        FRAME => {
            frame();
            return;
        }
        CLOCK => return tick_clock(),
        CAPTURE_AREA => return island::capture_area(),
        _ => {}
    }
    // If the state is in use, the timer stays and tries again.
    let done = with(|s| {
        stop_timer(id);
        match id {
            WAKE_NOTCH => s.notch_pane.dirty = true,
            PHOTO if s.has(Widget::Photo) => {
                if !s.hidden() {
                    s.photos.next();
                }
                set_timer(PHOTO, PHOTO_TIME);
            }
            NEXT_LINE => s.refresh_song(),
            NOTICE => (s.notice, s.notch_pane.dirty) = (None, true),
            COPIED => {
                s.take_copied();
            }
            DWELL if s.notch_pane.touch.pointer.is_some() => s.open_notch(),
            LEAVE if s.notch_pane.touch.pointer.is_none() && !s.island_stays() => s.rest_notch(),
            CAPTURE => s.capture(),
            GADGETS => s.look_for_gadgets(),
            LOAD if s.measures() => {
                if !s.hidden() || s.gallery.is_some() {
                    s.measure();
                    if s.gallery.as_ref().is_some_and(|gallery| gallery.studio.measures()) {
                        s.animate_gallery();
                    }
                    s.cards.iter_mut().filter(|c| c.kind.measures()).for_each(|c| c.pane.dirty = true);
                }
                if s.notch_measures() {
                    if s.hidden() {
                        s.measure();
                    }
                    s.notch_pane.dirty = true;
                }
                set_timer(LOAD, s.settings.measure.milliseconds());
            }
            REFRESH => {
                s.refresh_cover();
                s.sink();
                return s.refresh_taskbar();
            }
            DOCK_DWELL if s.dock_pane.touch.pointer.is_some() => {
                s.dock.called = true;
                s.refresh_dock();
            }
            DOCK_LEAVE if s.dock_pane.touch.pointer.is_none() => {
                s.dock.called = false;
                s.refresh_dock();
            }
            WAKE_GALLERY => s.animate_gallery(),
            WAKE_PLAYER => s.verse.player.dirty = true,
            WAKE_WORDS => s.verse.words.dirty = true,
            WAKE_FULL => s.verse.full.iter_mut().for_each(|full| full.dirty = true),
            LOOK_FULL => s.look_for_pointer(),
            VERSE_REST => s.rest_verse(),
            SETTLE => s.settle(),
            PLACE => return s.place(),
            FOCUS_DONE if s.focus.finish() => {
                s.next_round();
                s.refresh_focus();
                s.open_notch();
                s.turn_notch(Tab::Focus);
                set_timer(LEAVE, 6000);
                // SAFETY: plays the sound chosen in the Windows settings.
                let _ = unsafe { MessageBeep(MB_ICONASTERISK) };
            }
            _ => {
                if let Some(kind) = id.checked_sub(WAKE_CARD).and_then(|index| Widget::ALL.get(index)) {
                    s.redraw_cards(|other| other == *kind);
                }
            }
        }
        Ok(())
    });
    report(done);
}

/// The menu of the small icon and of the notch.
fn main_menu(at: POINT) -> Option<Choice> {
    let (settings, outside, items, scenes, music) = with(|s| {
        s.outside.switches = native::switches();
        s.refresh_mine();
        s.refresh_scenes();
        let scenes = s.scenes.iter().map(|scene| scene.name.clone()).collect();
        let items = s.settings.dock.items.iter().map(|item| s.dock.name(item)).collect();
        (s.settings.clone(), s.outside.clone(), items, scenes, s.menu_music())
    })?;
    let now = menu::Now { startup: tray::starts_with_windows(), outside: &outside, items, scenes, music };
    menu::main(MAIN.get(), at, &settings, &now)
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
                let file = with(|s| s.lift_file(kind, at)).flatten();
                if let Some(file) = file {
                    drag_out(hwnd, &file);
                    return LRESULT(0);
                }
                with(|s| {
                    s.drag();
                    s.drag_dock();
                    s.drag_verse();
                    match kind {
                        Kind::Gallery => s.drag_draft(at),
                        Kind::Dock => s.sort_dock(at),
                        _ => {}
                    }
                    s.pointer(kind, Some(at));
                    s.slide(kind, at);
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
                    s.grip = at;
                    s.grab(kind);
                    s.grab_verse(kind);
                    if kind == Kind::Gallery {
                        s.grab_draft(at);
                    }
                    s.slide(kind, at);
                });
            }
        }
        WM_LBUTTONUP => {
            if let Some((kind, at)) = place() {
                let choice = with(|s| {
                    s.drop_card();
                    s.drop_dock();
                    s.drop_sorted();
                    s.drop_verse();
                    s.drop_draft();
                    s.pointer(kind, Some(at));
                    let pane = s.pane(kind)?;
                    let pressed = pane.touch.pressed.take();
                    pane.dirty = true;
                    let (rect, action) = pane.touch.hit()?;
                    // A slider has followed the pointer already.
                    if pressed == Some(action) && !action.slides() { s.act(action, rect, at.0) } else { None }
                });
                // Last, because it clears what was pressed.
                // SAFETY: no arguments; harmless without a capture.
                let _ = unsafe { ReleaseCapture() };
                chosen(choice.flatten());
            }
        }
        // These come with places on the screen, but the notch is where the pointer is.
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let sideways = message == WM_MOUSEHWHEEL || w.0 & MK_SHIFT.0 as usize != 0;
            let amount = (w.0 >> 16) as i16;
            // Down with the Shift key is the same as to the right.
            let amount = if sideways && message == WM_MOUSEWHEEL { amount.saturating_neg() } else { amount };
            with(|s| s.kind(hwnd).map(|kind| s.wheel(kind, amount, sideways)));
        }
        WM_MBUTTONUP => {
            with(|s| {
                if s.kind(hwnd) == Some(Kind::Notch) {
                    s.media.command(Command::PlayPause);
                }
            });
        }
        WM_DROPFILES => {
            let files = pocket::dropped(HDROP(w.0 as *mut _));
            if with(|s| s.kind(hwnd)) == Some(Some(Kind::Dock)) {
                add_to_dock(dock::items(files));
                return LRESULT(0);
            }
            with(|s| {
                s.pocket.add_files(files);
                s.open_notch();
                s.turn_notch(Tab::Shelf);
                set_timer(LEAVE, 2500);
            });
        }
        WM_CLIPBOARDUPDATE => set_timer(COPIED, 60),
        VOLUME => {
            with(Shell::refresh_volume);
        }
        SPEAKERS => {
            with(|s| {
                s.mixer.look_again();
                (s.volume, s.notch_pane.dirty) = (s.mixer.volume(), true);
            });
        }
        BACKDROP => {
            with(|s| {
                s.backdrop.refresh(&s.gpu);
                s.redraw_all();
            });
        }
        WM_CAPTURECHANGED => {
            with(|s| {
                s.drop_card();
                s.drop_dock();
                s.drop_sorted();
                s.drop_verse();
                s.drop_draft();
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
            match with(|s| s.kind(hwnd)).flatten() {
                Some(Kind::Widget(kind)) => {
                    let known = with(|s| (s.settings.clone(), s.outside.clone()));
                    chosen(known.and_then(|(settings, outside)| {
                        menu::widget(MAIN.get(), at, kind, &settings, &outside)
                    }));
                }
                Some(Kind::Notch) => chosen(main_menu(at)),
                Some(Kind::Player | Kind::Words | Kind::Full) => {
                    let known = with(|s| {
                        s.refresh_mine();
                        (s.settings.clone(), s.outside.clone(), s.menu_music())
                    });
                    chosen(known.and_then(|(settings, outside, music)| {
                        menu::music(MAIN.get(), at, &settings, &outside, &music)
                    }));
                }
                Some(Kind::Dock) => {
                    let known = with(|s| {
                        // It stays while its menu is open.
                        s.dock.called = true;
                        let item = s.dock_pane.touch.hit().and_then(|(_, action)| match action {
                            Action::Dock(index) => Some(index),
                            _ => None,
                        });
                        (item, s.settings.clone(), s.outside.clone())
                    });
                    chosen(known.and_then(|(item, settings, outside)| {
                        menu::dock(MAIN.get(), at, item, &settings, &outside)
                    }));
                    set_timer(DOCK_LEAVE, 1500);
                }
                _ => {}
            }
        }
        WM_KEYDOWN | WM_CHAR | WM_KILLFOCUS if island::keyboard(hwnd, message, w.0) => {}
        TYPE => island::start_typing(),
        UNTYPE => island::stop_typing(),
        WM_KEYDOWN if with(|s| s.kind(hwnd)) == Some(Some(Kind::Gallery)) && gallery::key(w.0 as u16) => {}
        WM_CHAR if with(|s| s.kind(hwnd)) == Some(Some(Kind::Gallery)) => {
            if let Some(letter) = char::from_u32(w.0 as u32) {
                with(|s| s.type_in_gallery(letter));
            }
        }
        WM_HOTKEY if is_main => music::hotkey(w.0 as i32),
        // Clicks never take the keyboard away from the app in front.
        WM_MOUSEACTIVATE if !matches!(with(|s| s.kind(hwnd)), Some(Some(Kind::Gallery))) => {
            return LRESULT(MA_NOACTIVATE as isize);
        }
        // Menus run their own loop inside Windows; keep drawing meanwhile.
        WM_ENTERMENULOOP => {
            set_timer(FRAME, 16);
            with(|s| s.mind_menu(true));
        }
        WM_EXITMENULOOP => {
            stop_timer(FRAME);
            with(|s| s.mind_menu(false));
        }
        WM_TIMER => timer(w.0),
        TRAY => {
            if let Some(at) = tray::asks_for_menu(w, l) {
                chosen(main_menu(at));
            }
        }
        MEDIA => {
            if with(Shell::refresh_media).is_none() {
                set_timer(NEXT_LINE, 50);
            }
        }
        ARRIVED => {
            with(|s| {
                s.notch_pane.dirty = true;
                s.redraw_cards(|kind| kind.forecasts() || kind == Widget::Photo);
            });
        }
        SIGNS => {
            if with(Shell::refresh_signs).is_none() {
                post(SIGNS);
            }
        }
        DEVICES => {
            with(Shell::refresh_gadgets);
        }
        PACKED => {
            with(Shell::take_packed);
        }
        CAPTURED => {
            with(Shell::captured);
        }
        WAKE => {
            with(|s| s.notch_pane.dirty = true);
        }
        // Something was plugged in or has connected. Several of these come together.
        WM_DEVICECHANGE if is_main => set_timer(GADGETS, 900),
        ICONS => {
            with(|s| {
                s.dock_pane.dirty = true;
                s.redraw_gallery();
            });
        }
        RESET if is_main => {
            taskbar::heal();
            chosen(Some(Choice::WindowsBack));
            chosen(Some(Choice::Taskbar(TaskbarMode::Native)));
        }
        FRONT => {
            with(|s| {
                s.refresh_cover();
                s.sink();
            });
        }
        BAR_MOVED => report(with(Shell::refresh_taskbar)),
        WM_DISPLAYCHANGE | WM_DPICHANGED if is_main => set_timer(PLACE, 300),
        WM_SETTINGCHANGE if is_main => {
            with(Shell::refresh_design);
            // The taskbar may have moved, or hides now.
            set_timer(PLACE, 300);
        }
        NO_WALLPAPER => {
            let file = with(|s| {
                let file = std::mem::take(&mut s.settings.wallpaper);
                s.refresh_wallpaper();
                s.save();
                file
            });
            let text =
                HSTRING::from(format!("This wallpaper could not be shown:\n\n{}", file.unwrap_or_default()));
            // SAFETY: the strings outlive the call.
            unsafe { MessageBoxW(Some(hwnd), &text, TITLE, MB_OK | MB_ICONINFORMATION) };
        }
        WM_POWERBROADCAST if is_main => {
            tick_clock();
            if w.0 == PBT_POWERSETTINGCHANGE as usize && l.0 != 0 {
                // SAFETY: Windows sends this struct with this event.
                let (what, value) = unsafe {
                    let news = &*(l.0 as *const POWERBROADCAST_SETTING);
                    (news.PowerSetting, news.Data[0])
                };
                with(|s| match what {
                    GUID_SESSION_DISPLAY_STATUS => s.resting.0 = value == 0,
                    GUID_POWER_SAVING_STATUS => s.resting.1 = value == 1,
                    _ => {}
                });
            }
            with(Shell::refresh_wallpaper);
            return LRESULT(1);
        }
        GALLERY if is_main => gallery::open(),
        WM_CLOSE if !is_main => match with(|s| s.kind(hwnd)).flatten() {
            Some(Kind::Gallery) => gallery::close(),
            Some(Kind::Full) => music::chosen(Change::Full),
            _ => {}
        },
        WM_DESTROY if is_main => {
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
