//! What the open notch does: typing, timers, copied things, tools and devices.

use std::sync::{Arc, Mutex, PoisonError};

use windows::Win32::Graphics::Dwm::DwmFlush;

use super::events::stop_timer;
use super::*;
use crate::brain::{Kind as Text, Round, tidy};
use crate::capture::{self, Shot};
use crate::dock::Quick;
use crate::facts::Watch;
use crate::gadgets::{Gadget, Gadgets, arrived};
use crate::notch::{Extra, Field, Part};
use crate::pocket::{self, Copied, Packer};
use crate::settings::Task;
use crate::signs::{self, Signs};
use crate::touch::Action;

/// The size of the apps in the notch, in DIPs.
const ICON: f32 = 28.0;

/// Everything of the notch that is not the notch itself.
pub(super) struct Island {
    pub round: Round,
    pub watch: Watch,
    pub quick: Quick,
    pub packer: Packer,
    /// Whether the microphone is off. Read when the notch opens.
    pub silent: Option<bool>,
    signs: Signs,
    gadgets: Gadgets,
    /// The last list, to see who has come.
    list: Vec<Gadget>,
    /// The first list is no news.
    known: bool,
    /// The app that had the keyboard before somebody typed in the notch.
    typist: Option<HWND>,
    /// Whether the last picture of the screen could be saved.
    saved: Arc<Mutex<Option<bool>>>,
}

impl Island {
    pub fn new(main: HWND, settings: &Settings) -> Self {
        let bell = Bell::new(main, DEVICES);
        signs::follow(Bell::new(main, SIGNS));
        Self {
            round: Round {
                focus: settings.focus_minutes.into(),
                pause: settings.break_minutes.into(),
                ..Round::default()
            },
            watch: Watch::default(),
            quick: Quick::new(Bell::new(main, WAKE)),
            packer: Packer::new(Bell::new(main, PACKED)),
            silent: None,
            signs: Signs::default(),
            gadgets: Gadgets::new(bell),
            list: Vec::new(),
            known: false,
            typist: None,
            saved: Arc::default(),
        }
    }

    pub fn extra(&self, settings: &Settings) -> Extra<'_> {
        Extra {
            gadgets: &self.list,
            signs: settings.notch_signs.then_some(&self.signs),
            round: self.round,
            watch: self.watch,
            quick: Some(&self.quick),
            silent: self.silent,
        }
    }
}

impl Shell {
    /// The notch has just opened: get what it shows, and nothing before.
    pub(super) fn wake_island(&mut self) {
        self.island.gadgets.look();
        self.island.silent = self.mixer.microphone();
        let scale = self.notch_pane.dpi / 96.0;
        self.island.quick.follow(&self.settings.dock, notch::APPS, (ICON * scale).round() as i32);
    }

    pub(super) fn refresh_signs(&mut self) {
        let signs = Signs::read();
        if self.island.signs != signs {
            (self.island.signs, self.notch_pane.dirty) = (signs, true);
        }
    }

    pub(super) fn look_for_gadgets(&self) {
        if self.has_notch() {
            self.island.gadgets.look();
        }
    }

    pub(super) fn refresh_gadgets(&mut self) {
        let list = self.island.gadgets.now();
        let new = arrived(&self.island.list, &list).filter(|_| self.island.known);
        (self.island.list, self.island.known, self.notch_pane.dirty) = (list, true, true);
        if let Some(gadget) = new {
            self.tell(Notice::Arrived(gadget));
        }
    }

    /// The time is up. What comes next is ready, and starts when the person wants.
    pub(super) fn next_round(&mut self) {
        self.island.round.next();
        self.focus = Focus::of(self.island.round.minutes());
        self.show_part();
    }

    /// The page with the timer shows the part that is in use.
    pub(super) fn show_part(&mut self) {
        let island = &self.island;
        let watching = island.watch.started() && !self.focus.started();
        self.notch.pages.part = match () {
            () if watching => Part::Watch,
            () if island.round.resting() => Part::Rest,
            () => Part::Focus,
        };
    }

    /// Does what a click on the pages asks for. Returns false if it is for somebody else.
    pub(super) fn island_action(&mut self, action: Action) -> bool {
        match action {
            Action::Span(part) => {
                self.notch.pages.part = part;
                let resting = part == Part::Rest;
                if part != Part::Watch && self.island.round.resting() != resting {
                    self.island.round = self.island.round.at(resting);
                    self.focus = Focus::of(self.island.round.minutes());
                    self.refresh_focus();
                }
            }
            Action::WatchToggle => self.island.watch.toggle(),
            Action::WatchReset => self.island.watch = Watch::default(),
            Action::FocusFor(minutes) => {
                let round = &mut self.island.round;
                if round.resting() {
                    (round.pause, self.settings.break_minutes) = (minutes.into(), minutes);
                } else {
                    (round.focus, self.settings.focus_minutes) = (minutes.into(), minutes);
                }
                self.focus = Focus::of(minutes);
                self.refresh_focus();
                self.save();
            }
            Action::ForgetTask(index) => {
                if index < self.settings.own.tasks.len() {
                    self.settings.own.tasks.remove(index);
                }
                self.tasks_changed();
            }
            Action::ClearTasks => {
                self.settings.own.tasks.retain(|task| !task.done);
                self.tasks_changed();
            }
            Action::Filter(filter) => {
                let pages = &mut self.notch.pages;
                (pages.filter, pages.scroll, pages.chosen) = (filter, 0, 0);
            }
            Action::CopyAgain(index) => {
                if let Some(clip) = self.pocket.clips.get(index)
                    && let Err(error) = pocket::copy_again(MAIN.get(), clip)
                {
                    eprintln!("mochi-desktop: it could not be copied: {error}");
                }
            }
            Action::PinClip(index) => {
                self.pocket.pin(index);
                self.settings.own.pins = self.pocket.pins();
                self.save();
            }
            Action::ForgetClip(index) => {
                if index < self.pocket.clips.len() {
                    self.pocket.clips.remove(index);
                }
                self.settings.own.pins = self.pocket.pins();
                self.save();
            }
            Action::Type(field) => {
                self.notch.pages.typing = Some(field);
                self.notch.pages.chosen = 0;
                events::post(TYPE);
            }
            Action::Untype(field) => {
                let pages = &mut self.notch.pages;
                match field {
                    Field::Task => pages.draft.clear(),
                    Field::Search => pages.query.clear(),
                }
                (pages.scroll, pages.chosen) = (0, 0);
            }
            Action::Hold => self.notch.held = !self.notch.held,
            Action::Capture => {
                // The notch itself does not belong into the picture.
                self.hide_from_pictures(true);
                set_timer(CAPTURE, 90);
            }
            Action::CaptureArea => {
                self.close_notch();
                set_timer(CAPTURE_AREA, 420);
            }
            Action::Microphone => {
                self.mixer.toggle_microphone();
                self.island.silent = self.mixer.microphone();
            }
            _ => return false,
        }
        self.notch_pane.dirty = true;
        true
    }

    fn tasks_changed(&mut self) {
        self.redraw_cards(|kind| kind == Widget::Tasks);
        self.save();
    }

    fn close_notch(&mut self) {
        (self.notch.held, self.notch.pages.typing) = (false, None);
        self.rest_notch();
    }

    /// Somebody uses it, so it does not close by itself.
    pub(super) fn island_stays(&self) -> bool {
        self.notch.held || self.notch.pages.typing.is_some()
    }

    /// Moves through a list under the pointer. Returns false if there is none.
    pub(super) fn scroll_island(&mut self, on: Option<Action>, turns: f32) -> bool {
        let (count, seen) = match on {
            Some(Action::CopyAgain(_) | Action::PinClip(_) | Action::OpenClip(_) | Action::ForgetClip(_)) => {
                (self.clips().len(), notch::CLIPS)
            }
            Some(Action::Task(_) | Action::ForgetTask(_)) => (self.settings.own.tasks.len(), notch::TASKS),
            _ => return false,
        };
        if turns != 0.0 {
            self.notch.pages.scroll_by(if turns > 0.0 { -1 } else { 1 }, count, seen);
            self.notch_pane.dirty = true;
        }
        true
    }

    /// The places of the copied things that are in the list now.
    fn clips(&self) -> Vec<usize> {
        self.pocket.found(self.notch.pages.filter, &self.notch.pages.query)
    }

    /// Takes a key while somebody types in the notch.
    fn island_key(&mut self, key: VIRTUAL_KEY) {
        let Some(field) = self.notch.pages.typing else { return };
        self.notch_pane.dirty = true;
        match (key, field) {
            (VK_ESCAPE, _) => events::post(UNTYPE),
            (VK_RETURN, Field::Task) => {
                let text = tidy(&std::mem::take(&mut self.notch.pages.draft));
                if text.is_empty() {
                    return events::post(UNTYPE);
                }
                self.settings.own.tasks.push(Task { text, done: false });
                // The new one is in sight.
                let count = self.settings.own.tasks.len();
                self.notch.pages.scroll_by(isize::MAX, count, notch::TASKS);
                self.tasks_changed();
            }
            (VK_RETURN, Field::Search) => {
                if let Some(index) = self.clips().get(self.notch.pages.chosen).copied() {
                    self.island_action(Action::CopyAgain(index));
                    events::post(UNTYPE);
                }
            }
            (VK_UP | VK_DOWN, Field::Search) => {
                let count = self.clips().len();
                self.notch.pages.choose(if key == VK_UP { -1 } else { 1 }, count, notch::CLIPS);
            }
            _ => {}
        }
    }

    fn island_letter(&mut self, letter: char) {
        /// Ctrl and V.
        const PASTE: char = '\u{16}';
        if letter == PASTE {
            if let Some(Copied::Text(text)) = pocket::copied(MAIN.get()) {
                for letter in text.chars().map(|c| if c.is_control() { ' ' } else { c }) {
                    self.notch.pages.typed(letter);
                }
            }
        } else {
            self.notch.pages.typed(letter);
        }
        self.notch_pane.dirty = true;
    }

    /// The keyboard has gone to another window.
    fn typing_ended(&mut self) {
        (self.notch.pages.typing, self.notch_pane.dirty) = (None, true);
        if self.notch_pane.touch.pointer.is_none() {
            set_timer(LEAVE, 350);
        }
    }

    /// Something new is on the clipboard.
    pub(super) fn take_copied(&mut self) {
        if self.settings.notch_texts {
            match pocket::copied(MAIN.get()) {
                Some(Copied::Text(text)) => self.pocket.add_text(text),
                Some(Copied::Picture(file)) => self.island.packer.pack(file),
                None => {}
            }
        }
        self.tell(Notice::Copied);
    }

    pub(super) fn take_packed(&mut self) {
        // It may have been switched off meanwhile.
        for shot in self.island.packer.take().into_iter().filter(|_| self.settings.notch_texts) {
            self.pocket.add_picture(shot);
        }
        self.notch_pane.dirty = true;
    }

    fn hide_from_pictures(&self, hidden: bool) {
        let how = if hidden { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE };
        // SAFETY: our own live window.
        if let Err(error) = unsafe { SetWindowDisplayAffinity(self.notch_pane.hwnd, how) } {
            eprintln!("mochi-desktop: the notch stays in the picture: {error}");
        }
    }

    /// Takes the picture, puts it on the clipboard, and writes the file elsewhere.
    pub(super) fn capture(&mut self) {
        // SAFETY: no arguments. One frame of the desktop without the notch.
        let _ = unsafe { DwmFlush() };
        let place = self.notch_screen().map(|screen| layout::frame(screen.whole));
        let shot = place.and_then(capture::take);
        self.hide_from_pictures(false);
        let Some(shot) = shot else {
            return self.tell_at_once(Notice::Sorry("No picture of this screen"));
        };
        let Shot { width, height, pixels } = &shot;
        if let Err(error) = pocket::copy_pixels(MAIN.get(), *width, *height, pixels) {
            eprintln!("mochi-desktop: the picture was not copied: {error}");
        }
        let (saved, bell, now) = (self.island.saved.clone(), Bell::new(MAIN.get(), CAPTURED), Now::read());
        std::thread::spawn(move || {
            let file = capture::save(&shot, &now);
            if let Err(error) = &file {
                eprintln!("mochi-desktop: the picture was not saved: {error}");
            }
            *saved.lock().unwrap_or_else(PoisonError::into_inner) = Some(file.is_ok());
            bell.ring();
        });
    }

    pub(super) fn captured(&mut self) {
        let saved = self.island.saved.lock().unwrap_or_else(PoisonError::into_inner).take();
        match saved {
            Some(true) => self.tell_at_once(Notice::Captured),
            Some(false) => self.tell_at_once(Notice::Sorry("The picture was not saved")),
            None => {}
        }
    }

    /// Somebody waits for this answer, so the notch closes to show it.
    fn tell_at_once(&mut self, notice: Notice) {
        self.close_notch();
        self.notice = Some(notice);
        self.notch_pane.dirty = true;
        set_timer(NOTICE, NOTICE_TIME + 600);
    }

    /// The address that a click opens: only of the web, or a mail to somebody.
    pub(super) fn address(&self, index: usize) -> Option<String> {
        let clip = self.pocket.clips.get(index)?;
        let text = clip.words()?.trim();
        match clip.kind {
            Text::Link => Some(text.to_owned()),
            Text::Mail => Some(format!("mailto:{text}")),
            _ => None,
        }
    }
}

/// The keyboard goes to the notch. Only after a click into one of its fields.
pub(super) fn start_typing() {
    // SAFETY: plain query.
    let before = unsafe { GetForegroundWindow() };
    let hwnd = with(|s| {
        s.notch.pages.typing?;
        let own = s.notch_pane.hwnd;
        if before != own {
            s.island.typist = (!before.is_invalid()).then_some(before);
        }
        Some(own)
    });
    if let Some(Some(hwnd)) = hwnd {
        // SAFETY: our own live window. Windows allows it because it was just clicked.
        unsafe {
            let _ = SetForegroundWindow(hwnd);
            let _ = SetFocus(Some(hwnd));
        }
    }
}

/// The keyboard goes back to where it was.
pub(super) fn stop_typing() {
    let state = with(|s| {
        s.typing_ended();
        (s.notch_pane.hwnd, s.island.typist.take())
    });
    if let Some((own, Some(before))) = state {
        // SAFETY: a window that is gone meanwhile is an error.
        unsafe {
            if GetForegroundWindow() == own {
                let _ = SetForegroundWindow(before);
            }
        }
    }
}

/// Keys and letters for the notch. Returns false for everything else.
pub(super) fn keyboard(hwnd: HWND, message: u32, code: usize) -> bool {
    if with(|s| s.kind(hwnd)) != Some(Some(Kind::Notch)) {
        return false;
    }
    match message {
        WM_KEYDOWN => {
            with(|s| s.island_key(VIRTUAL_KEY(code as u16)));
        }
        WM_CHAR => {
            // Letters outside of the first plane come in two halves.
            thread_local!(static HALF: Cell<u16> = const { Cell::new(0) });
            let unit = code as u16;
            if (0xD800..0xDC00).contains(&unit) {
                HALF.set(unit);
                return true;
            }
            let pair = [HALF.replace(0), unit];
            let units = if (0xDC00..0xE000).contains(&unit) { &pair[..] } else { &pair[1..] };
            for letter in char::decode_utf16(units.iter().copied()).flatten() {
                with(|s| s.island_letter(letter));
            }
        }
        WM_KILLFOCUS => {
            // The first time the notch gets the keyboard, Windows also tells it that the
            // notch itself takes it away.
            if code != hwnd.0 as usize && with(|s| s.notch.pages.typing.is_some()) == Some(true) {
                with(Shell::typing_ended);
            }
        }
        _ => return false,
    }
    true
}

/// The own tool of Windows for a part of the screen. It copies and saves by itself.
pub(super) fn capture_area() {
    stop_timer(CAPTURE_AREA);
    if !apps::open("ms-screenclip:") {
        with(|s| s.tell_at_once(Notice::Sorry("The Snipping Tool is missing")));
    }
}
