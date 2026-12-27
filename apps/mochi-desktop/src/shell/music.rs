//! The windows of MusicVerse: a player and lyrics on the desktop, and both on the
//! whole screen when somebody asks for it.
//!
//! None of them takes the keyboard by itself, lies on the taskbar or stays in front
//! of a full-screen app. While nobody can see them, nothing is drawn.

use std::sync::Arc;

use mochi_design::tokens::Text;
use mochi_music::{Lyrics, Tapping, tapping};
use mochi_paint::Align;

use super::events::{asking, report, stop_timer};
use super::*;
use crate::ask::{self, Field};
use crate::media::{Command, lyrics_file};
use crate::menu::{self, Choice};
use crate::touch::Action;
use crate::verse::players::Keep as Player;
use crate::verse::visuals::calm;
use crate::verse::words::Words as Lines;
use crate::verse::{self, Change, Form, Keys, Quality, Saved, Show};

/// How long a player stays after the music has stopped, in milliseconds.
const REST_TIME: u32 = 20_000;
/// The name of the shortcut, only used between us and Windows.
const HOTKEY: i32 = 1;
/// Longer files are not lyrics.
const LARGEST: u64 = 512 * 1024;

pub(super) struct Verse {
    pub player: Pane,
    pub words: Pane,
    pub full: Option<Pane>,
    /// The whole screen has the keyboard.
    pub in_front: bool,
    /// Where they are, in pixels. `None` if they are off or have no room.
    pub player_at: Option<Rect>,
    pub words_at: Option<Rect>,
    /// The capsule grows upwards.
    upwards: bool,
    keep: Player,
    lines: Lines,
    /// Out of sight until it is asked for again.
    pub away: bool,
    /// The lyrics can be taken hold of.
    pub moving: bool,
    /// The music stopped some time ago.
    rested: bool,
    /// What is held, where the pointer is on it, and whether it moves.
    grip: Option<(Kind, (i32, i32), bool)>,
    tapping: Option<(String, Tapping)>,
    /// The person's own mixes.
    pub mine: Vec<(PathBuf, Saved)>,
    /// The lyrics as the library has them, and corrected by so many milliseconds.
    later: Option<(Arc<Lyrics>, i32, Arc<Lyrics>)>,
    keys: Keys,
    started: Instant,
    /// The part of the player's window that exists.
    reach: Rect,
}

impl Verse {
    pub fn new(player: HWND, words: HWND) -> Self {
        Self {
            player: Pane::new(player),
            words: Pane::new(words),
            full: None,
            in_front: false,
            player_at: None,
            words_at: None,
            upwards: false,
            keep: Player::default(),
            lines: Lines::default(),
            away: false,
            moving: false,
            rested: true,
            grip: None,
            tapping: None,
            mine: Vec::new(),
            later: None,
            keys: Keys::Off,
            started: Instant::now(),
            reach: Rect::default(),
        }
    }

    pub fn dirty(&mut self) {
        (self.player.dirty, self.words.dirty) = (true, true);
        if let Some(full) = &mut self.full {
            full.dirty = true;
        }
    }

    pub fn forget(&mut self) {
        self.keep.forget();
        self.lines.forget();
        (self.player.surface, self.words.surface) = (None, None);
        if let Some(full) = &mut self.full {
            full.surface = None;
        }
    }

    pub fn is_tapping(&self) -> bool {
        self.tapping.is_some()
    }
}

/// Where the own mixes are kept.
fn mixes(file: &std::path::Path) -> PathBuf {
    file.with_file_name("music-themes")
}

fn lyrics_folder(file: &std::path::Path) -> PathBuf {
    file.with_file_name("lyrics")
}

/// Whether clicks go to what lies behind the window.
fn let_clicks_through(hwnd: HWND, through: bool) {
    // SAFETY: our own live window.
    unsafe {
        let old = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let both = (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as isize;
        let new = if through { old | both } else { old & !both };
        if new != old {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new);
        }
    }
}

fn again(next: Next, wait: Option<f32>) -> Next {
    match (next, wait) {
        (Next::Frame, Some(wait)) => Next::After(wait),
        (next, _) => next,
    }
}

impl Shell {
    fn verse_screen(&self) -> Option<&Screen> {
        self.outside.screen(&self.settings.verse.screen)
    }

    /// Windows of other apps leave nothing of the overlays to see.
    pub(super) fn verse_hidden(&self) -> bool {
        let Some(screen) = self.verse_screen() else { return true };
        let cover = apps::cover(&self.fronts, screen.whole, screen.free.y, 0.0);
        self.resting.0 || cover.full || (cover.desktop && !self.settings.verse.front)
    }

    /// The overlays make room for everything else: they are the last to get a place.
    pub(super) fn place_verse(&mut self) -> Result<Vec<String>> {
        self.follow_keys();
        let (options, mut crowded) = (self.settings.verse.clone(), Vec::new());
        (self.verse.player_at, self.verse.words_at) = (None, None);
        let screen = self.verse_screen().cloned();
        let Some(screen) = screen.filter(|_| options.on && !self.settings.gaming) else {
            self.close_full();
            self.verse.moving = false;
            self.verse.tapping = None;
            self.show_verse();
            self.verse.forget();
            return Ok(crowded);
        };
        let (mix, free) = (options.mix, screen.free);
        let scale = screen.scale * mix.size.scale();
        let cards = self.cards.iter().filter(|card| card.fits).map(|card| layout::rect(card.rect));
        let mut taken: Vec<Rect> =
            self.notch_place().into_iter().chain(self.dock_place()).chain(cards).collect();
        let verse = &mut self.verse;
        if mix.player != Form::None {
            let moved = options.player_moved;
            match verse::arrange(mix.player.size(), mix.player_at, moved, &taken, free, scale) {
                Some((rect, scale)) => {
                    let margin = (widgets::MARGIN * scale).round();
                    let r = rect.inset(-margin);
                    verse.player.dpi = scale * 96.0;
                    let (at, size) = ((r.x as i32, r.y as i32), (r.w as i32, r.h as i32));
                    verse.player.put(&self.gpu, at, size, None)?;
                    verse.upwards = rect.y + rect.h / 2.0 > free.y + free.h / 2.0;
                    verse.player_at = Some(rect);
                    taken.push(rect);
                }
                None => crowded.push("the music player".to_owned()),
            }
        }
        if mix.lyrics || verse::has_visuals(&mix) {
            let moved = options.lyrics_moved;
            match verse::arrange(mix.look.size(), mix.lyrics_at, moved, &taken, free, scale) {
                Some((rect, scale)) => {
                    verse.words.dpi = scale * 96.0;
                    let (at, size) = ((rect.x as i32, rect.y as i32), (rect.w as i32, rect.h as i32));
                    verse.words.put(&self.gpu, at, size, None)?;
                    verse.words_at = Some(rect);
                }
                None => crowded.push("the large lyrics".to_owned()),
            }
        }
        if let Some(full) = &mut verse.full {
            let r = screen.whole;
            full.dpi = screen.scale * 96.0;
            full.put(&self.gpu, (r.x as i32, r.y as i32), (r.w as i32, r.h as i32), None)?;
        }
        verse.dirty();
        self.raise_verse();
        self.show_verse();
        Ok(crowded)
    }

    /// In front of other windows, or on the desktop.
    fn raise_verse(&self) {
        let front = self.settings.verse.front;
        for hwnd in [self.verse.player.hwnd, self.verse.words.hwnd] {
            // SAFETY: our own live windows.
            unsafe {
                let is = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0;
                if is != front {
                    let order = if front { HWND_TOPMOST } else { HWND_NOTOPMOST };
                    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
                    let _ = SetWindowPos(hwnd, Some(order), 0, 0, 0, 0, flags);
                }
            }
        }
        self.sink();
    }

    /// Shows what should be seen now, and nothing else.
    pub(super) fn show_verse(&mut self) {
        let options = &self.settings.verse;
        let full_screen = self
            .verse_screen()
            .is_none_or(|screen| apps::cover(&self.fronts, screen.whole, screen.free.y, 0.0).full);
        let music = self.playing.is_some() && !self.verse.rested;
        let may = options.on
            && !self.verse.away
            && !self.settings.gaming
            && !full_screen
            && self.verse.full.is_none();
        let sings = options.mix.lyrics && matches!(self.words, Words::Found(_));
        let busy = self.verse.moving || self.verse.is_tapping();
        let words = busy || (music && (sings || verse::has_visuals(&options.mix)));
        let player = may && (music || !options.only_playing) && self.verse.player_at.is_some();
        let words = may && words && self.verse.words_at.is_some();
        self.verse.player.show(player);
        self.verse.words.show(words);
        let_clicks_through(self.verse.words.hwnd, !busy);
        self.refresh_sound();
    }

    /// Something on the desktop moves with the sound, and the person agreed to listen.
    pub(super) fn verse_listens(&self) -> bool {
        let seen = self.verse.player.shown || self.verse.words.shown;
        let seen = (seen && !self.verse_hidden()) || self.verse.in_front;
        seen && self.settings.verse.dances() && self.playing.as_ref().is_some_and(|p| p.playing)
    }

    /// The music has started, stopped or changed.
    pub(super) fn verse_music(&mut self, before: bool) {
        let now = self.playing.as_ref().is_some_and(|p| p.playing);
        if now {
            stop_timer(VERSE_REST);
            self.verse.rested = false;
        } else if self.playing.is_none() {
            self.verse.rested = true;
        } else if before {
            set_timer(VERSE_REST, REST_TIME);
        }
        let song = self.playing.as_ref().map(|p| verse::song_name(&p.track));
        if self.verse.tapping.as_ref().is_some_and(|(of, _)| Some(of) != song.as_ref()) {
            // Half of the lines would be worth nothing.
            self.verse.tapping = None;
        }
        self.verse.dirty();
        self.show_verse();
    }

    pub(super) fn rest_verse(&mut self) {
        self.verse.rested = !self.playing.as_ref().is_some_and(|p| p.playing);
        self.show_verse();
        set_timer(SETTLE, 3000);
    }

    /// The lyrics with the person's correction for this song.
    pub(super) fn correct_words(&mut self) {
        let Words::Found(found) = &self.words else { return };
        let by = self.playing.as_ref().map_or(0, |p| self.settings.verse.later(&verse::song_name(&p.track)));
        if by == 0 {
            self.verse.later = None;
            return;
        }
        let known = self.verse.later.as_ref().filter(|(of, was, _)| *was == by && Arc::ptr_eq(of, found));
        let corrected = known.map_or_else(
            || Arc::new(found.shifted(f64::from(by) / 1000.0)),
            |(_, _, corrected)| corrected.clone(),
        );
        self.verse.later = Some((found.clone(), by, corrected.clone()));
        self.words = Words::Found(corrected);
    }

    /// Draws the overlays. Returns true if another frame should follow at once.
    pub(super) fn draw_verse(&mut self, elapsed: f32) -> Result<bool> {
        let hidden = self.verse_hidden();
        let verse = &self.verse;
        let desktop = !hidden
            && ((verse.player.shown && verse.player.dirty) || (verse.words.shown && verse.words.dirty));
        let whole = (verse.in_front || !hidden) && verse.full.as_ref().is_some_and(|f| f.shown && f.dirty);
        if !desktop && !whole {
            return Ok(false);
        }
        let options = &self.settings.verse;
        let battery = options.calm && self.battery.is_some_and(|b| !b.charging);
        let quality = if battery { Quality::Low } else { options.quality };
        let still = self.design.animation == 0.0 || (options.calm && self.resting.1);
        let playing = self.playing.as_ref().is_some_and(|p| p.playing);
        let time = self.verse.started.elapsed().as_secs_f32();
        let bands =
            if self.verse_listens() { self.sound.bands() } else { calm(if still { 3.0 } else { time }) };
        let lyrics = if let Words::Found(lyrics) = &self.words { Some(lyrics) } else { None };
        let show = Show {
            res: &self.res,
            design: &self.design,
            mix: &options.mix,
            playing: self.playing.as_ref(),
            lyrics,
            now: self.playing.as_ref().map_or(0.0, Playing::position),
            time,
            volume: self.volume,
            bands: &bands,
            still,
            detail: quality.detail(),
            elapsed,
        };
        // Only the wallpaper of the main screen is known.
        let main = self.verse_screen().is_some_and(|screen| screen.main);
        let corner = |at: Option<Rect>, margin: f32| {
            at.map_or((0, 0), |r| ((r.x - margin) as i32, (r.y - margin) as i32))
        };
        let scale = self.verse.player.dpi / 96.0;
        let margin = (widgets::MARGIN * scale).round();
        let player_whole = self.around(corner(self.verse.player_at, margin), scale);
        let words_scale = self.verse.words.dpi / 96.0;
        let words_whole = self.around(corner(self.verse.words_at, 0.0), words_scale);
        let (gpu, res, design) = (&self.gpu, &self.res, &self.design);
        let verse = &mut self.verse;
        let mut more = false;
        let mut wake = |next: Next, pane: &mut Pane, timer: usize, wait: Option<f32>| match again(next, wait)
        {
            Next::Frame => (pane.dirty, more) = (true, true),
            Next::After(seconds) => set_timer(timer, (seconds * 1000.0).ceil() as u32),
            Next::Never => {}
        };

        if whole && let Some(full) = &mut verse.full {
            let area = Rect::new(
                0.0,
                0.0,
                full.size.0 as f32 * 96.0 / full.dpi,
                full.size.1 as f32 * 96.0 / full.dpi,
            );
            let (keep, lines) = (&mut verse.keep, &mut verse.lines);
            let mut next = Next::Never;
            full.draw(gpu, res, design, |canvas, touch| {
                next = show.full(canvas, area, keep, lines, touch);
            })?;
            wake(next, full, WAKE_FULL, quality.wait());
        }
        if let Some(rect) = verse.player_at.filter(|_| desktop && verse.player.shown && verse.player.dirty) {
            let area = Rect::new(margin / scale, margin / scale, rect.w / scale, rect.h / scale);
            let behind = self.backdrop.behind(player_whole).filter(|_| main);
            let (keep, upwards) = (&mut verse.keep, verse.upwards);
            let mut next = Next::Never;
            verse.player.draw(gpu, res, design, |canvas, touch| {
                next = show.player(canvas, behind.as_ref(), area, upwards, keep, touch);
            })?;
            let form = options.mix.player;
            let opens = verse.keep.opens(form, verse.player.touch.pointer.is_some());
            wake(next, &mut verse.player, WAKE_PLAYER, quality.wait().filter(|_| !opens));
            // Only what can be seen of the capsule takes clicks.
            let reach = verse.keep.reach(form, area, upwards).inset(-widgets::MARGIN);
            let reach = Rect::new(reach.x * scale, reach.y * scale, reach.w * scale, reach.h * scale);
            if reach != verse.reach {
                verse.reach = reach;
                shape(verse.player.hwnd, &[reach]);
            }
        }
        if let Some(rect) = verse.words_at.filter(|_| desktop && verse.words.shown && verse.words.dirty) {
            let area = Rect::new(0.0, 0.0, rect.w / words_scale, rect.h / words_scale);
            let behind = self.backdrop.behind(words_whole).filter(|_| main);
            let (keep, lines) = (&mut verse.keep, &mut verse.lines);
            let (tapping, moving) = (&verse.tapping, verse.moving);
            let mut next = Next::Never;
            verse.words.draw(gpu, res, design, |canvas, touch| {
                touch.targets.clear();
                if let Some((_, tapping)) = tapping {
                    draw_tapping(canvas, design, area, tapping, touch);
                    return;
                }
                next = show.words(canvas, behind.as_ref(), area, keep, lines);
                if moving {
                    draw_moving(canvas, design, area, touch);
                }
            })?;
            wake(next, &mut verse.words, WAKE_WORDS, quality.wait());
        }
        Ok(more && (playing || self.verse.player.touch.pointer.is_some() || self.verse.player.dirty))
    }

    /// Takes hold of the player, or of the lyrics if they may be moved.
    pub(super) fn grab_verse(&mut self, kind: Kind) {
        let (pane, place) = match kind {
            Kind::Player => (&self.verse.player, self.verse.player_at),
            Kind::Words if self.verse.moving => (&self.verse.words, self.verse.words_at),
            _ => return,
        };
        let mut at = POINT::default();
        if pane.touch.pressed.is_some() || (kind == Kind::Player && self.settings.widgets_locked) {
            return;
        }
        // SAFETY: the out pointer is to a local.
        if let Some(rect) = place.filter(|_| unsafe { GetCursorPos(&mut at) }.is_ok()) {
            self.verse.grip = Some((kind, (at.x - rect.x as i32, at.y - rect.y as i32), false));
        }
    }

    pub(super) fn drag_verse(&mut self) {
        let Some((kind, grip, moving)) = self.verse.grip else { return };
        let Some(free) = self.verse_screen().map(|screen| screen.free) else { return };
        let mut at = POINT::default();
        // SAFETY: the out pointer is to a local.
        if unsafe { GetCursorPos(&mut at) }.is_err() {
            return;
        }
        let verse = &mut self.verse;
        let (pane, place) = match kind {
            Kind::Player => (&mut verse.player, &mut verse.player_at),
            _ => (&mut verse.words, &mut verse.words_at),
        };
        let Some(rect) = place else { return };
        let (x, y) = ((at.x - grip.0) as f32, (at.y - grip.1) as f32);
        // A click is not a move.
        if !moving && (x - rect.x).hypot(y - rect.y) < 6.0 * pane.dpi / 96.0 {
            return;
        }
        verse.grip = Some((kind, grip, true));
        rect.x = x.clamp(free.x, (free.right() - rect.w).max(free.x));
        rect.y = y.clamp(free.y, (free.bottom() - rect.h).max(free.y));
        let margin = if kind == Kind::Player { (widgets::MARGIN * pane.dpi / 96.0).round() } else { 0.0 };
        let (x, y) = ((rect.x - margin) as i32, (rect.y - margin) as i32);
        let flags = SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE;
        // SAFETY: our own live window.
        let _ = unsafe { SetWindowPos(pane.hwnd, None, x, y, 0, 0, flags) };
        // Another part of the wallpaper lies behind it now.
        pane.dirty = true;
    }

    /// Lets go, and keeps the nearest place that is free.
    pub(super) fn drop_verse(&mut self) {
        let Some((kind, _, true)) = self.verse.grip.take() else { return };
        let whole = |r: Rect| (r.x.round() as i32, r.y.round() as i32);
        if kind == Kind::Player {
            self.settings.verse.player_moved = self.verse.player_at.map(whole);
        } else {
            self.settings.verse.lyrics_moved = self.verse.words_at.map(whole);
        }
        report(Some(self.place_verse().map(|_| ())));
        // Where it really is now.
        if kind == Kind::Player {
            self.settings.verse.player_moved = self.verse.player_at.map(whole);
        } else {
            self.settings.verse.lyrics_moved = self.verse.words_at.map(whole);
        }
        self.save();
    }

    /// Asks Windows for the shortcut, but only while there is something to hide.
    fn follow_keys(&mut self) {
        let options = &self.settings.verse;
        let wanted = if options.on { options.keys } else { Keys::Off };
        if wanted == self.verse.keys {
            return;
        }
        self.verse.keys = wanted;
        // SAFETY: our own window, on its own thread.
        let free = unsafe {
            let _ = UnregisterHotKey(Some(MAIN.get()), HOTKEY);
            let (with, key) = match wanted {
                Keys::Off => return,
                Keys::AltM => (MOD_CONTROL | MOD_ALT, b'M'),
                Keys::ShiftM => (MOD_CONTROL | MOD_SHIFT, b'M'),
                Keys::AltL => (MOD_CONTROL | MOD_ALT, b'L'),
            };
            RegisterHotKey(Some(MAIN.get()), HOTKEY, with | MOD_NOREPEAT, key.into()).is_ok()
        };
        if !free {
            let text = format!("{} belongs to another app. Choose another shortcut.", wanted.label());
            tray::say(MAIN.get(), "The shortcut does not work", &text);
        }
    }

    /// What the menu and the gallery say about it besides the settings.
    pub(super) fn menu_music(&self) -> menu::Music {
        let song = self.playing.as_ref().map(|playing| {
            let by = self.settings.verse.later(&verse::song_name(&playing.track));
            (matches!(self.words, Words::Found(_)), by)
        });
        let mine = self.verse.mine.iter().map(|(_, saved)| (saved.name.clone(), saved.mix)).collect();
        menu::Music { song, mine, away: self.verse.away }
    }

    /// Reads the list of own mixes again.
    pub(super) fn refresh_mine(&mut self) {
        self.verse.mine = verse::mine(&mixes(&self.file));
    }

    /// Everything about MusicVerse that needs no window for an answer.
    pub(super) fn change_music(&mut self, change: Change) -> Result<()> {
        if self.settings.verse.apply(change) {
            // Whoever switches it on wants to see it.
            if matches!(change, Change::On | Change::Preset(_)) {
                self.verse.away = false;
            }
            self.refresh_backdrop();
            return self.place();
        }
        let song = self.playing.as_ref().map(|p| verse::song_name(&p.track));
        match change {
            Change::Hide => {
                self.verse.away = !self.verse.away;
                if self.verse.away {
                    self.close_full();
                }
                self.show_verse();
            }
            Change::MoveLyrics => {
                self.verse.moving = !self.verse.moving;
                self.verse.words.dirty = true;
                self.show_verse();
            }
            Change::Screen(index) => {
                if let Some(screen) = self.outside.screens.get(index) {
                    self.settings.verse.screen = screen.name.clone();
                    (self.settings.verse.player_moved, self.settings.verse.lyrics_moved) = (None, None);
                }
                self.place()?;
            }
            Change::Mine(index) => {
                if let Some((_, saved)) = self.verse.mine.get(index) {
                    self.settings.verse.use_mix(saved.mix);
                    self.verse.away = false;
                }
                self.refresh_backdrop();
                self.place()?;
            }
            Change::Later(by) => {
                if let Some(song) = song {
                    let by = self.settings.verse.later(&song) + by;
                    self.settings.verse.set_later(&song, by);
                }
                self.refresh_media();
            }
            Change::InTime => {
                if let Some(song) = song {
                    self.settings.verse.set_later(&song, 0);
                }
                self.refresh_media();
            }
            Change::TapStart => {
                if let (Some(song), Words::Found(lyrics)) = (song, &self.words) {
                    self.verse.tapping = Some((song, Tapping::new(lyrics)));
                    self.verse.away = false;
                    if !self.settings.verse.on {
                        self.settings.verse.on = true;
                    }
                    self.settings.verse.mix.lyrics = true;
                    // From the start, so every line can be heard coming.
                    self.media.command(Command::Seek(0.0));
                    self.place()?;
                }
            }
            Change::Tap => {
                let now = self.playing.as_ref().map_or(0.0, Playing::position);
                if let Some((_, tapping)) = &mut self.verse.tapping {
                    tapping.tap(now);
                    self.verse.words.dirty = true;
                    if tapping.next().is_none() {
                        self.finish_tapping();
                    }
                }
            }
            Change::TapBack => {
                if let Some((_, tapping)) = &mut self.verse.tapping {
                    tapping.back();
                    self.verse.words.dirty = true;
                }
            }
            Change::TapStop => {
                self.verse.tapping = None;
                self.show_verse();
                self.verse.dirty();
            }
            _ => {}
        }
        Ok(())
    }

    /// Every line has its time now: keep it.
    fn finish_tapping(&mut self) {
        let done = self.verse.tapping.take().and_then(|(_, tapping)| tapping.finish());
        if let Some((text, playing)) = done.zip(self.playing.as_ref()) {
            let file = lyrics_file(&lyrics_folder(&self.file), &playing.track);
            match keep_lyrics(&file, &text) {
                Ok(()) => tray::say(MAIN.get(), "The lyrics are in time", "They are kept for this song."),
                Err(error) => tray::say(MAIN.get(), "The lyrics could not be kept", &error.to_string()),
            }
            // Corrections were for the old times.
            let song = verse::song_name(&playing.track);
            self.settings.verse.set_later(&song, 0);
            self.save();
            self.media.retry();
        }
        self.show_verse();
        self.verse.dirty();
    }

    /// Closes the player that fills the screen.
    pub(super) fn close_full(&mut self) {
        stop_timer(WAKE_FULL);
        self.verse.in_front = false;
        if let Some(full) = self.verse.full.take() {
            let hwnd = full.hwnd;
            drop(full);
            // SAFETY: our own window, and nothing draws in it any more.
            let _ = unsafe { DestroyWindow(hwnd) };
            self.lines_changed();
        }
    }

    fn lines_changed(&mut self) {
        self.verse.lines.forget();
        self.verse.dirty();
        self.refresh_cover();
        self.show();
        set_timer(SETTLE, 3000);
    }
}

/// Writes lyrics for a song. What was there before stays beside it.
fn keep_lyrics(file: &std::path::Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = file.parent() {
        std::fs::create_dir_all(folder)?;
    }
    if file.exists() {
        std::fs::copy(file, file.with_extension("lrc.before"))?;
    }
    std::fs::write(file, text)
}

fn read_lyrics(file: &std::path::Path, duration: f64) -> std::result::Result<String, String> {
    let size = std::fs::metadata(file).map_err(|error| error.to_string())?.len();
    if size > LARGEST {
        return Err("The file is too large for lyrics.".into());
    }
    let bytes = std::fs::read(file).map_err(|error| error.to_string())?;
    // Old files are not always in today's encoding; a few wrong letters are better than none.
    let text = String::from_utf8_lossy(&bytes);
    tapping::to_lrc(text.trim_start_matches('\u{feff}'), duration)
        .ok_or_else(|| "There are no words in it.".into())
}

/// Fills the screen with the music, or stops doing so.
fn toggle_full() {
    let open = with(|s| {
        s.verse.away = false;
        s.verse.full.is_some()
    });
    match open {
        None => {}
        Some(true) => {
            with(Shell::close_full);
        }
        Some(false) => {
            if let Err(error) = open_full() {
                eprintln!("mochi-desktop: the full screen could not be shown: {error}");
            }
        }
    }
}

fn open_full() -> Result<()> {
    let extra = WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW;
    // SAFETY: the class is registered and the title is static.
    let hwnd = unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let title = w!("MOCHI MusicVerse");
        CreateWindowExW(extra, CLASS, title, WS_POPUP, 0, 0, 1, 1, None, None, Some(instance), None)?
    };
    let ready = with(|s| {
        s.settings.verse.on = true;
        s.verse.lines.forget();
        s.verse.full = Some(Pane::new(hwnd));
        s.place()?;
        s.save();
        // Set by hand: showing it activates it, and that comes back as a message.
        if let Some(full) = &mut s.verse.full {
            (full.shown, full.dirty) = (true, true);
        }
        Ok(())
    });
    if !matches!(ready, Some(Ok(()))) {
        with(|s| s.verse.full = None);
        // SAFETY: our own window, which nothing uses.
        let _ = unsafe { DestroyWindow(hwnd) };
        return ready.unwrap_or_else(|| Err(E_FAIL.into()));
    }
    frame();
    // SAFETY: our own live window. The person has just asked for it, so it may
    // have the keyboard: Escape closes it.
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
    }
    Ok(())
}

/// Keys for the player that fills the screen. Returns false for all others.
pub(super) fn key(code: u16) -> bool {
    let command = match VIRTUAL_KEY(code) {
        VK_ESCAPE => {
            toggle_full();
            return true;
        }
        VK_SPACE => Command::PlayPause,
        VK_LEFT => Command::Previous,
        VK_RIGHT => Command::Next,
        _ => return false,
    };
    with(|s| s.media.command(command));
    true
}

fn tell(title: &str, text: &str) {
    let (title, text) = (HSTRING::from(title), HSTRING::from(text));
    // SAFETY: the strings outlive the call.
    unsafe { MessageBoxW(Some(MAIN.get()), &text, &title, MB_OK | MB_ICONINFORMATION) };
}

/// Does what the person chose. What needs an answer first waits here, outside the state.
pub(super) fn chosen(change: Change) {
    match change {
        Change::Full => toggle_full(),
        Change::Save => save_mix(),
        Change::Bring => bring_mix(),
        Change::Forget(index) => forget_mix(index),
        Change::Folder => {
            if let Some(folder) = with(|s| mixes(&s.file)) {
                let _ = std::fs::create_dir_all(&folder);
                apps::open(&folder.to_string_lossy());
            }
        }
        Change::LyricsFile => bring_lyrics(),
        Change::LyricsEdit => edit_lyrics(),
        Change::LyricsRead => read_again(),
        _ => {
            report(with(|s| {
                s.change_music(change)?;
                s.redraw_gallery();
                s.save();
                Ok(())
            }));
        }
    }
}

fn save_mix() {
    let mut fields = [("Name of your theme", Field::Line("My theme".into()))];
    let note = "It is kept as a small file that you can also give to somebody else.";
    if asking(|owner| ask::form(owner, "Save this theme", &mut fields, note).then_some(())).is_none() {
        return;
    }
    let [(_, Field::Line(name))] = fields else { return };
    let kept = with(|s| {
        let name = name.trim().chars().filter(|c| !c.is_control()).take(40).collect::<String>();
        if name.is_empty() {
            return Err("It needs a name.".to_owned());
        }
        let saved = Saved { name, mix: s.settings.verse.mix };
        saved.write(&mixes(&s.file)).map_err(|error| error.to_string())?;
        s.refresh_mine();
        s.redraw_gallery();
        Ok(())
    });
    if let Some(Err(error)) = kept {
        tell("The theme was not saved", &error);
    }
}

fn bring_mix() {
    let Some(file) = asking(|owner| ask::file(owner, "Choose a MusicVerse theme", "Themes", &["toml"]))
    else {
        return;
    };
    let brought = Saved::read(std::path::Path::new(&file)).and_then(|saved| {
        with(|s| {
            saved.write(&mixes(&s.file)).map_err(|error| error.to_string())?;
            s.settings.verse.use_mix(saved.mix);
            s.verse.away = false;
            s.refresh_mine();
            s.refresh_backdrop();
            s.redraw_gallery();
            s.save();
            s.place().map_err(|error| error.to_string())
        })
        .unwrap_or(Ok(()))
    });
    if let Err(error) = brought {
        tell("This file could not be used", &error);
    }
}

fn forget_mix(index: usize) {
    let Some((file, saved)) = with(|s| s.verse.mine.get(index).cloned()).flatten() else { return };
    let text = HSTRING::from(format!("Delete your theme \"{}\"? This cannot be undone.", saved.name));
    let answer = asking(|owner| {
        let kind = MB_OKCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2;
        // SAFETY: the strings outlive the call.
        (unsafe { MessageBoxW(Some(owner), &text, TITLE, kind) } == IDOK).then_some(())
    });
    if answer.is_some() {
        if let Err(error) = std::fs::remove_file(&file) {
            tell("The theme was not deleted", &error.to_string());
        }
        with(|s| {
            s.refresh_mine();
            s.redraw_gallery();
        });
    }
}

/// The song that plays, and where its own lyrics are or would be.
fn this_song() -> Option<(PathBuf, f64)> {
    let song = with(|s| {
        let track = &s.playing.as_ref()?.track;
        Some((lyrics_file(&lyrics_folder(&s.file), track), track.duration))
    });
    let song = song.flatten();
    if song.is_none() {
        tell("No song", "Play the song first, so MOCHI knows which one the lyrics belong to.");
    }
    song
}

fn bring_lyrics() {
    let Some((place, duration)) = this_song() else { return };
    let title = "Choose the lyrics of this song";
    let Some(file) = asking(|owner| ask::file(owner, title, "Lyrics", &["lrc", "txt"])) else { return };
    let kept = read_lyrics(std::path::Path::new(&file), duration)
        .and_then(|text| keep_lyrics(&place, &text).map_err(|error| error.to_string()));
    match kept {
        Ok(()) => {
            with(|s| s.media.retry());
        }
        Err(error) => tell("These lyrics could not be used", &error),
    }
}

/// Opens the lyrics of the song in the text editor of Windows.
fn edit_lyrics() {
    let Some((place, _)) = this_song() else { return };
    if !place.exists() {
        let text = with(|s| match &s.words {
            Words::Found(lyrics) => lyrics.write(),
            _ => "Write one line of the song on each line.\n".to_owned(),
        });
        if let Err(error) = keep_lyrics(&place, &text.unwrap_or_default()) {
            return tell("The lyrics could not be opened", &error.to_string());
        }
    }
    if !apps::open_with("notepad.exe", &place) {
        tell("The lyrics could not be opened", &place.to_string_lossy());
    }
}

/// Takes over what was changed in the text editor.
fn read_again() {
    let Some((place, duration)) = this_song() else { return };
    if place.exists() {
        match read_lyrics(&place, duration) {
            Ok(text) => {
                // Words without times get some now.
                if std::fs::read_to_string(&place).is_ok_and(|old| old != text)
                    && let Err(error) = std::fs::write(&place, text)
                {
                    return tell("The lyrics could not be kept", &error.to_string());
                }
            }
            Err(error) => return tell("These lyrics could not be used", &error),
        }
    }
    with(|s| s.media.retry());
}

fn draw_moving(canvas: &Canvas, design: &Design, area: Rect, touch: &mut Touch) {
    let color = &design.theme.color;
    canvas.fill(area, 18.0, color.accent.fade(0.18));
    canvas.outline(area.inset(1.5), 18.0, 3.0, design.accent_ink);
    let words = Rect::new(area.x + 18.0, area.y + 12.0, area.w - 130.0, 28.0);
    canvas.fill(Rect { w: 236.0, ..words }, 14.0, color.surface_raised);
    let inner = Rect { x: words.x + 14.0, w: 220.0, ..words };
    canvas.text(inner, "Drag the lyrics where you like", Text::Label, color.text, Align::Left);
    let done = Rect::new(area.right() - 92.0, area.y + 10.0, 78.0, 32.0);
    let choice = Choice::Music(Change::MoveLyrics);
    chip(canvas, design, touch, done, "Done", choice);
}

fn chip(canvas: &Canvas, design: &Design, touch: &mut Touch, rect: Rect, label: &str, choice: Choice) {
    let state = touch.target(rect, Action::Choose(choice));
    let color = design.theme.color.accent.mix(design.on_accent, 0.12 * state.hover + 0.1 * state.press);
    canvas.fill(rect, rect.h / 2.0, color);
    canvas.text(rect, label, Text::Label, design.on_accent, Align::Center);
}

/// The next lines and a large button to press when each of them starts.
fn draw_tapping(canvas: &Canvas, design: &Design, area: Rect, tapping: &Tapping, touch: &mut Touch) {
    let color = &design.theme.color;
    canvas.fill(area, 22.0, color.surface_raised);
    canvas.outline(area, 22.0, 1.0, color.border_strong);
    let row = |y: f32, h: f32| Rect::new(area.x + 22.0, area.y + y, area.w - 44.0, h);
    let about = format!("Press when this line starts ({} of {})", tapping.done() + 1, tapping.lines.len());
    canvas.text(row(12.0, 20.0), &about, Text::Body, color.text_secondary, Align::Center);
    canvas.text(row(38.0, 36.0), tapping.next().unwrap_or_default(), Text::Title, color.text, Align::Center);
    let y = area.bottom() - 52.0;
    let middle = area.x + area.w / 2.0;
    let chips = [
        (middle - 60.0, 120.0, "Now", Change::Tap),
        (middle - 172.0, 100.0, "One back", Change::TapBack),
        (middle + 72.0, 100.0, "Stop", Change::TapStop),
    ];
    for (x, w, label, change) in chips {
        chip(canvas, design, touch, Rect::new(x, y, w, 38.0), label, Choice::Music(change));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyrics_from_files_are_checked_and_the_old_ones_stay() {
        let folder = std::env::temp_dir().join(format!("mochi-lyrics-{}", std::process::id()));
        let place = folder.join("song.lrc");
        keep_lyrics(&place, "[00:01.00]first").expect("writes");
        keep_lyrics(&place, "\u{feff}one line\nand another").expect("writes");
        let before = std::fs::read_to_string(place.with_extension("lrc.before")).expect("is there");
        assert_eq!(before, "[00:01.00]first");
        let text = read_lyrics(&place, 60.0).expect("words");
        assert_eq!(Lyrics::parse(&text, 60.0).lines.len(), 2);
        std::fs::write(&place, " \n\n").expect("writes");
        assert!(read_lyrics(&place, 60.0).is_err());
        std::fs::write(&place, vec![b'a'; LARGEST as usize + 1]).expect("writes");
        assert!(read_lyrics(&place, 60.0).is_err());
        std::fs::write(&place, [0xff, 0xfe, b'h', b'i']).expect("writes");
        assert!(read_lyrics(&place, 60.0).is_ok());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_quality_only_slows_down_what_would_run_freely() {
        assert_eq!(again(Next::Frame, Some(0.05)), Next::After(0.05));
        assert_eq!(again(Next::Frame, None), Next::Frame);
        assert_eq!(again(Next::After(2.0), Some(0.05)), Next::After(2.0));
        assert_eq!(again(Next::Never, Some(0.05)), Next::Never);
    }
}
