//! The windows of MusicVerse: a player and lyrics on the desktop, and both on the
//! whole screen when somebody asks for it.
//!
//! None of them takes the keyboard by itself, lies on the taskbar or stays in front
//! of a full-screen app. While nobody can see them, nothing is drawn.

use std::sync::Arc;

use mochi_design::tokens::Text;
use mochi_music::{Lyrics, Sync, sheet};
use mochi_paint::Align;

use super::events::{asking, report, stop_timer};
use super::*;
use crate::ask::{self, Field};
use crate::media::{Command, lyrics_file};
use crate::menu::{self, Choice};
use crate::studio::Page;
use crate::studio::easel::{Easel, Source};
use crate::studio::music::Part as Tab;
use crate::touch::Action;
use crate::verse::desk;
use crate::verse::players::Keep as Player;
use crate::verse::visuals::SILENCE;
use crate::verse::words::Words as Lines;
use crate::verse::{self, Change, Desk, Keys, MOST_DELAY, Quality, Saved, Show, Work};

/// How long a player stays after the music has stopped, in milliseconds.
const REST_TIME: u32 = 20_000;
/// The names of the shortcuts, only used between us and Windows: hide, and turn lyrics
/// without times down and up.
const HOTKEY: i32 = 1;
const PAGE_DOWN: i32 = 2;
const PAGE_UP: i32 = 3;
/// What those are called.
const PAGE_KEYS: &str = "Ctrl + Alt + Page Down";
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
    /// The lyrics that somebody works on.
    pub desk: Option<desk::Desk>,
    /// Whether the keys for turning lyrics are ours now.
    pages: bool,
    /// The person's own mixes.
    pub mine: Vec<(PathBuf, Saved)>,
    /// The lyrics that are shown, and the page of those without times.
    read: Option<(Arc<Lyrics>, usize)>,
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
            desk: None,
            pages: false,
            mine: Vec::new(),
            read: None,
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
}

/// Where the own mixes are kept.
pub(super) fn mixes(file: &std::path::Path) -> PathBuf {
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
        let piece = options.piece();
        if mix.show_player && piece.is_none() {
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
        if piece.is_some() || mix.lyrics || verse::has_visuals(&mix) {
            let (spot, moved) = (mix.lyrics_at, options.lyrics_moved);
            let place = match piece {
                Some(piece) => verse::place_piece(piece, spot, moved, &taken, free, (scale, screen.scale)),
                None => verse::arrange(mix.look.size(), spot, moved, &taken, free, scale),
            };
            match place {
                Some((rect, scale)) => {
                    verse.words.dpi = scale * 96.0;
                    let (at, size) = ((rect.x as i32, rect.y as i32), (rect.w as i32, rect.h as i32));
                    verse.words.put(&self.gpu, at, size, None)?;
                    verse.words_at = Some(rect);
                }
                None if piece.is_some() => crowded.push("the composition".to_owned()),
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
        let sings = options.sings() && matches!(self.words, Words::Found(_));
        let whole = options.piece().is_some();
        let busy = self.verse.moving;
        let words = busy || (music && (whole || sings || verse::has_visuals(&options.mix)));
        let player = may
            && options.mix.show_player
            && (music || !options.only_playing)
            && self.verse.player_at.is_some();
        let words = may && words && self.verse.words_at.is_some();
        self.verse.player.show(player);
        self.verse.words.show(words);
        if !words && self.verse.full.is_none() {
            self.verse.keep.stage.forget();
        }
        let_clicks_through(self.verse.words.hwnd, !busy);
        self.follow_pages((words && sings) || self.verse.in_front);
        self.refresh_sound();
    }

    /// Something on the desktop moves with the sound, and the person agreed to listen.
    pub(super) fn verse_listens(&self) -> bool {
        let seen = self.verse.player.shown || self.verse.words.shown;
        let seen = (seen && !self.verse_hidden()) || self.verse.in_front;
        let seen = (seen && self.settings.verse.dances()) || self.easel_listens();
        seen && self.playing.as_ref().is_some_and(Playing::runs)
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
        self.verse.dirty();
        self.show_verse();
    }

    pub(super) fn rest_verse(&mut self) {
        self.verse.rested = !self.playing.as_ref().is_some_and(|p| p.playing);
        self.show_verse();
        set_timer(SETTLE, 3000);
    }

    /// Tells the song how the person corrected its lyrics, and which page is open.
    pub(super) fn correct_words(&mut self) {
        let Some(playing) = &mut self.playing else { return };
        let options = &self.settings.verse;
        let by = options.later(&verse::song_name(&playing.track)) + options.delay;
        playing.later = f64::from(by) / 1000.0;
        // Other words start on their first page.
        let now = if let Words::Found(lyrics) = &self.words { Some(lyrics.clone()) } else { None };
        let same = match (&now, &self.verse.read) {
            (Some(now), Some((old, _))) => Arc::ptr_eq(now, old),
            _ => false,
        };
        if !same {
            self.verse.read = now.map(|lyrics| (lyrics, 0));
        }
        playing.page = self.verse.read.as_ref().map_or(0, |(_, page)| *page);
    }

    /// Whether there are lyrics, but nobody knows when they are sung.
    pub(super) fn is_untimed(&self) -> bool {
        matches!(&self.words, Words::Found(lyrics) if lyrics.sync == Sync::None)
    }

    /// Turns lyrics without times by some lines.
    pub(super) fn turn(&mut self, by: isize) {
        let page = self.verse.read.as_ref().map_or(0, |(_, page)| *page);
        self.turn_to(page.saturating_add_signed(by));
    }

    pub(super) fn turn_to(&mut self, line: usize) {
        if let Some((lyrics, page)) = &mut self.verse.read {
            *page = line.min(lyrics.lines.len().saturating_sub(1));
            self.correct_words();
            self.notch_pane.dirty = true;
            self.redraw_cards(Widget::sings);
            self.verse.dirty();
        }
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
        let time = self.verse.started.elapsed().as_secs_f32();
        // Without permission, or without sound, everything that follows it stands still.
        let listens = self.verse_listens();
        let bands = if listens { self.sound.bands() } else { SILENCE };
        let heard = if listens { self.sound.heard() } else { None };
        let lyrics = if let Words::Found(lyrics) = &self.words { Some(lyrics) } else { None };
        let show = Show {
            res: &self.res,
            design: &self.design,
            mix: &options.mix,
            piece: options.piece(),
            heard: heard.as_deref(),
            playing: self.playing.as_ref(),
            lyrics,
            now: self.playing.as_ref().map_or(0.0, Playing::sung),
            page: self.playing.as_ref().map_or(0, |playing| playing.page),
            keys: if self.verse.pages { PAGE_KEYS } else { "" },
            time,
            volume: self.volume,
            bands: &bands,
            listens,
            still,
            quality,
            elapsed,
        };
        let number = self.verse_screen().filter(|screen| !screen.main).map(Screen::number);
        let known = self.knows_wall(number);
        let corner = |at: Option<Rect>, margin: f32| {
            at.map_or((0, 0), |r| ((r.x - margin) as i32, (r.y - margin) as i32))
        };
        let scale = self.verse.player.dpi / 96.0;
        let margin = (widgets::MARGIN * scale).round();
        let player_whole = self.around(number, corner(self.verse.player_at, margin), scale);
        let words_scale = self.verse.words.dpi / 96.0;
        let words_whole = self.around(number, corner(self.verse.words_at, 0.0), words_scale);
        let (gpu, res, design) = (&self.gpu, &self.res, &self.design);
        let verse = &mut self.verse;
        let mut more = false;
        let mut wake = |next: Next, pane: &mut Pane, timer: usize| match next {
            Next::Frame => (pane.dirty, more) = (true, true),
            // Windows keeps such a time only to about 15 ms. A line starts to come a
            // little before its time, so that does not make it late.
            Next::After(seconds) => set_timer(timer, (seconds * 1000.0).floor().max(1.0) as u32),
            Next::Never => stop_timer(timer),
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
            wake(next, full, WAKE_FULL);
        }
        if let Some(rect) = verse.player_at.filter(|_| desktop && verse.player.shown && verse.player.dirty) {
            let area = Rect::new(margin / scale, margin / scale, rect.w / scale, rect.h / scale);
            let behind = self.backdrop.behind(player_whole).filter(|_| known);
            let (keep, upwards) = (&mut verse.keep, verse.upwards);
            let mut next = Next::Never;
            verse.player.draw(gpu, res, design, |canvas, touch| {
                next = show.player(canvas, behind.as_ref(), area, upwards, keep, touch);
            })?;
            let form = options.mix.player;
            wake(next, &mut verse.player, WAKE_PLAYER);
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
            let behind = self.backdrop.behind(words_whole).filter(|_| known);
            let (keep, lines) = (&mut verse.keep, &mut verse.lines);
            let moving = verse.moving;
            let mut next = Next::Never;
            verse.words.draw(gpu, res, design, |canvas, touch| {
                touch.targets.clear();
                next = match show.piece {
                    Some(piece) => show.piece(piece, canvas, behind.as_ref(), area, keep),
                    None => show.words(canvas, behind.as_ref(), area, keep, lines),
                };
                if moving {
                    draw_moving(canvas, design, area, touch);
                }
            })?;
            wake(next, &mut verse.words, WAKE_WORDS);
        }
        Ok(more)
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

    /// Keys that turn lyrics without times, but only while such lyrics are shown.
    fn follow_pages(&mut self, seen: bool) {
        let wanted = seen && self.is_untimed();
        if wanted == self.verse.pages {
            return;
        }
        let main = Some(MAIN.get());
        let with = MOD_CONTROL | MOD_ALT;
        // SAFETY: our own window, on its own thread.
        self.verse.pages = unsafe {
            if wanted {
                RegisterHotKey(main, PAGE_DOWN, with, VK_NEXT.0.into()).is_ok()
                    && RegisterHotKey(main, PAGE_UP, with, VK_PRIOR.0.into()).is_ok()
            } else {
                let _ = UnregisterHotKey(main, PAGE_DOWN);
                let _ = UnregisterHotKey(main, PAGE_UP);
                false
            }
        };
        self.verse.dirty();
    }

    /// What the menu and the gallery say about it besides the settings.
    pub(super) fn menu_music(&self) -> menu::Music {
        let song = self.playing.as_ref().map(|playing| {
            let by = self.settings.verse.later(&verse::song_name(&playing.track));
            let sync = if let Words::Found(lyrics) = &self.words { Some(lyrics.sync) } else { None };
            (sync, by)
        });
        let mine = self.verse.mine.iter().map(|(_, saved)| saved.clone()).collect();
        menu::Music { song, mine, away: self.verse.away }
    }

    /// Reads the list of own mixes again.
    pub(super) fn refresh_mine(&mut self) {
        let easel = self.gallery.as_mut().map(|gallery| &mut gallery.studio.easel);
        // The canvas counts them too. It must never save into another one.
        let name = easel.as_ref().and_then(|easel| match easel.source {
            Source::Mine(index) => self.verse.mine.get(index).map(|(_, saved)| saved.name.clone()),
            _ => None,
        });
        self.verse.mine = verse::mine(&mixes(&self.file));
        if let Some((easel, name)) = easel.zip(name) {
            easel.belongs_to(self.verse.mine.iter().position(|(_, saved)| saved.name == name));
        }
    }

    /// Everything about MusicVerse that needs no window for an answer.
    pub(super) fn change_music(&mut self, change: Change) -> Result<()> {
        if self.settings.verse.apply(change) {
            // Whoever switches it on wants to see it.
            if matches!(change, Change::On | Change::Preset(_) | Change::Stage(_) | Change::Staged) {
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
                    self.settings.verse.use_saved(saved);
                    self.verse.away = false;
                }
                self.refresh_backdrop();
                self.place()?;
            }
            Change::LaterTo(by) => {
                if let Some(song) = song {
                    self.settings.verse.set_later(&song, by);
                }
                self.refresh_media();
            }
            Change::Turn(by) => self.turn(by.into()),
            Change::Desk(work) => self.work(work),
            _ => {}
        }
        Ok(())
    }

    /// The sliders for the correction, from 0 to 1.
    pub(super) fn slide_words(&mut self, action: Action, part: f32) {
        let by = ((part.clamp(0.0, 1.0) * 2.0 - 1.0) * MOST_DELAY as f32 / 10.0).round() as i32 * 10;
        // The middle is easy to miss, and is what most people want.
        let by = if by.abs() < 40 { 0 } else { by };
        let change = if action == Action::Later { Change::LaterTo(by) } else { Change::Delay(by) };
        if let Err(error) = self.change_music(change) {
            eprintln!("mochi-desktop: the correction was not shown: {error}");
        }
        self.refresh_media();
        self.animate_gallery();
        self.save();
    }

    /// Whether the song that plays is the one on the desk.
    fn on_desk(&self) -> bool {
        let track = self.playing.as_ref().map(|playing| &playing.track);
        self.verse.desk.as_ref().zip(track).is_some_and(|(desk, track)| desk.is_for(track))
    }

    /// What somebody hears now, as a time in the lyrics.
    fn heard(&self) -> f64 {
        let delay = f64::from(self.settings.verse.delay) / 1000.0;
        self.playing.as_ref().map_or(0.0, |playing| (playing.position() - delay).max(0.0))
    }

    /// Everything on the desk that needs no other window.
    fn work(&mut self, work: Desk) {
        let (now, here) = (self.heard(), self.on_desk());
        let delay = f64::from(self.settings.verse.delay) / 1000.0;
        let Some(desk) = &mut self.verse.desk else { return };
        desk.note.clear();
        let sheet = &mut desk.sheet;
        match work {
            Desk::Tap if here => {
                sheet.tap(now);
                desk.follow();
            }
            Desk::Now(index) if here => sheet.set_time(index, Some(now)),
            Desk::Tap | Desk::Now(_) => {
                desk.note = format!("Play \"{}\" first: another song has other times.", desk.track.title);
            }
            Desk::Row(index) => sheet.choose(index),
            Desk::Nudge(index, by) => sheet.nudge(index, f64::from(by) / 1000.0),
            Desk::Clear(index) => sheet.set_time(index, None),
            Desk::Remove(index) => sheet.remove(index),
            Desk::Up(index) => {
                sheet.move_row(index, false);
                desk.follow();
            }
            Desk::Down(index) => {
                sheet.move_row(index, true);
                desk.follow();
            }
            Desk::Shift(by) => sheet.shift(f64::from(by) / 1000.0),
            Desk::Undo => {
                sheet.undo();
                desk.follow();
            }
            Desk::Redo => {
                sheet.redo();
                desk.follow();
            }
            Desk::Scroll(by) => desk.scroll(by as isize),
            Desk::Discard => {
                desk.discard();
                desk.note = "Everything is as it was when you opened it.".to_owned();
            }
            Desk::Restore => {
                desk.note = match desk.restore() {
                    Ok(true) => "This is the version before. Save it to use it.".to_owned(),
                    Ok(false) => "The version before has no words.".to_owned(),
                    Err(error) => format!("The version before could not be read: {error}"),
                };
            }
            Desk::Play(index) => {
                let time = sheet.rows().get(index).and_then(|row| row.time);
                sheet.choose(index);
                if let Some(time) = time.filter(|_| here) {
                    // A little before it, so that the line can be heard coming.
                    self.media.command(Command::Seek((time + delay - 2.0).max(0.0)));
                }
            }
            Desk::Save => match desk.save() {
                Ok(()) => {
                    desk.note = "Saved. The version before is kept beside it.".to_owned();
                    let song = verse::song_name(&desk.track);
                    // The correction is part of the times now.
                    self.settings.verse.set_later(&song, 0);
                    self.save();
                    self.media.retry();
                }
                Err(error) => desk.note = format!("It could not be saved: {error}"),
            },
            Desk::Open
            | Desk::Close
            | Desk::Import
            | Desk::New
            | Desk::Text(_)
            | Desk::Time(_)
            | Desk::Add(_) => {}
        }
        self.animate_gallery();
    }

    pub(super) fn scroll_desk(&mut self, by: isize) {
        if let Some(desk) = &mut self.verse.desk {
            desk.scroll(by);
            self.animate_gallery();
        }
    }

    /// Whether the editor can be seen.
    pub(super) fn desk_is_open(&self) -> bool {
        let studio = self.gallery.as_ref().map(|gallery| &gallery.studio);
        self.verse.desk.is_some()
            && studio.is_some_and(|studio| studio.page == Page::Music && studio.verse.part == Tab::Timing)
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

/// Reads a file with lyrics, of any kind.
fn read_lyrics(file: &std::path::Path) -> std::result::Result<String, String> {
    let size = std::fs::metadata(file).map_err(|error| error.to_string())?.len();
    if size > LARGEST {
        return Err("The file is too large for lyrics.".into());
    }
    let bytes = std::fs::read(file).map_err(|error| error.to_string())?;
    // Old files are not always in today's encoding; a few wrong letters are better than none.
    let text = String::from_utf8_lossy(&bytes).into_owned();
    if Lyrics::parse(&text, 0.0).lines.is_empty() {
        Err("There are no words in it.".into())
    } else {
        Ok(text)
    }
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
        VK_UP | VK_DOWN => {
            let by = if code == VK_UP.0 { -1 } else { 1 };
            with(|s| s.turn(by));
            return true;
        }
        _ => return false,
    };
    with(|s| s.media.command(command));
    true
}

pub(super) fn hotkey(id: i32) {
    match id {
        PAGE_DOWN | PAGE_UP => {
            with(|s| s.turn(if id == PAGE_UP { -1 } else { 1 }));
        }
        _ => chosen(Change::Hide),
    }
}

/// Keys for the timing editor. Returns false for those it does not know, and while it
/// is not open.
pub(super) fn desk_key(code: VIRTUAL_KEY) -> bool {
    if with(|s| s.desk_is_open()) != Some(true) {
        return false;
    }
    // SAFETY: plain query.
    let held = unsafe { GetKeyState(VK_CONTROL.0.into()) } < 0;
    let at = with(|s| s.verse.desk.as_ref().map(|desk| desk.sheet.at())).flatten().unwrap_or(0);
    let work = match (held, code) {
        (false, VK_SPACE) => Desk::Tap,
        (false, VK_UP) => Desk::Row(at.saturating_sub(1)),
        (false, VK_DOWN) => Desk::Row(at + 1),
        (false, VK_PRIOR) => Desk::Scroll(-(desk::ROWS as i32)),
        (false, VK_NEXT) => Desk::Scroll(desk::ROWS as i32),
        (false, VK_OEM_MINUS | VK_SUBTRACT) => Desk::Nudge(at, -50),
        (false, VK_OEM_PLUS | VK_ADD) => Desk::Nudge(at, 50),
        (false, VK_F2) => Desk::Text(at),
        (true, VK_Z) => Desk::Undo,
        (true, VK_Y) => Desk::Redo,
        (true, VK_S) => Desk::Save,
        _ => return false,
    };
    chosen(Change::Desk(work));
    with(|s| {
        if let Some(desk) = s.verse.desk.as_mut().filter(|_| matches!(work, Desk::Row(_))) {
            desk.follow();
        }
    });
    true
}

pub(super) fn tell(title: &str, text: &str) {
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
        Change::Rename(index) => rename_mix(index),
        Change::Copy(index) => copy_mix(index),
        Change::Export => export_mix(),
        Change::Work(work) => work_on(work),
        Change::Desk(Desk::Open) => open_desk(None),
        Change::Desk(Desk::Close) => {
            if may_replace(w!("The lyrics in the editor are not saved. Close it anyway?")) {
                with(|s| {
                    s.verse.desk = None;
                    s.animate_gallery();
                });
            }
        }
        Change::Desk(Desk::Import) => import_lyrics(),
        Change::Desk(Desk::New) => new_lyrics(),
        Change::Desk(Desk::Text(index)) => type_text(index, false),
        Change::Desk(Desk::Add(index)) => type_text(index, true),
        Change::Desk(Desk::Time(index)) => type_time(index),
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

/// Asks for one thing in one row. `None` if it was cancelled or is empty.
pub(super) fn ask_line(title: &str, name: &str, text: &str, note: &str) -> Option<String> {
    let mut fields = [(name, Field::Line(text.to_owned()))];
    asking(|owner| ask::form(owner, title, &mut fields, note).then_some(()))?;
    let [(_, Field::Line(text))] = fields else { return None };
    let text = text.chars().filter(|c| !c.is_control()).collect::<String>().trim().to_owned();
    (!text.is_empty()).then_some(text)
}

/// Writes a theme, and says so if that does not work.
fn keep_mix(saved: &Saved) -> bool {
    let kept = with(|s| {
        saved.write(&mixes(&s.file)).map_err(|error| error.to_string())?;
        s.refresh_mine();
        s.redraw_gallery();
        Ok::<(), String>(())
    });
    if let Some(Err(error)) = kept {
        tell("The theme was not saved", &error);
        return false;
    }
    true
}

/// A name that no other theme has yet.
fn free_name(name: &str) -> String {
    let taken = with(|s| s.verse.mine.iter().map(|(_, saved)| saved.name.clone()).collect::<Vec<_>>());
    let taken = taken.unwrap_or_default();
    let numbers = (2..).map(|number| format!("{name} {number}"));
    std::iter::once(name.to_owned()).chain(numbers).find(|name| !taken.contains(name)).unwrap_or_default()
}

fn save_mix() {
    let note = "It is kept as a small file that you can also give to somebody else.";
    let name = ask_line("Save this theme", "Name of your theme", &free_name("My theme"), note);
    let now = with(|s| (s.settings.verse.mix, s.settings.verse.piece().cloned()));
    if let Some((name, (mix, stage))) = name.zip(now) {
        keep_mix(&Saved { name: name.chars().take(40).collect(), mix, stage });
    }
}

/// The canvas in the gallery.
fn on_easel<T>(work: impl FnOnce(&mut Easel) -> T) -> Option<T> {
    with(|s| s.gallery.as_mut().map(|gallery| work(&mut gallery.studio.easel))).flatten()
}

/// Does what the canvas cannot do alone.
fn work_on(work: Work) {
    let Some(Some(piece)) = on_easel(|easel| easel.draft.clone()) else { return };
    let mix = with(|s| s.settings.verse.mix).unwrap_or_default();
    match work {
        Work::Use => {
            on_easel(Easel::settle);
            report(with(|s| {
                s.settings.verse.use_piece(piece);
                s.verse.away = false;
                s.refresh_backdrop();
                s.redraw_gallery();
                s.save();
                s.place()
            }));
        }
        Work::Save => {
            let mine = on_easel(|easel| easel.source);
            let saved = mine.and_then(|source| match source {
                Source::Mine(index) => with(|s| s.verse.mine.get(index).cloned()).flatten(),
                _ => None,
            });
            let Some((_, saved)) = saved else { return work_on(Work::SaveAs) };
            if keep_mix(&Saved { stage: Some(piece), ..saved }) {
                on_easel(Easel::settle);
            }
        }
        Work::SaveAs => {
            let note = "It is kept as a small file that you can also give to somebody else.";
            let suggested = free_name(piece.from.label());
            let Some(name) = ask_line("Save this composition", "Name", &suggested, note) else { return };
            let name = free_name(&name.chars().take(40).collect::<String>());
            if keep_mix(&Saved { name: name.clone(), mix, stage: Some(piece) }) {
                let index = with(|s| s.verse.mine.iter().position(|(_, saved)| saved.name == name)).flatten();
                on_easel(|easel| {
                    easel.source = index.map_or(easel.source, Source::Mine);
                    easel.settle();
                });
            }
        }
        Work::Export => export(Saved { name: piece.from.label().to_owned(), mix, stage: Some(piece) }),
        Work::Words => {
            let Some(Some(old)) = on_easel(|easel| easel.words()) else { return };
            if let Some(words) = ask_line("Words on the canvas", "Words", &old, "") {
                on_easel(|easel| easel.write(words));
            }
        }
    }
    with(Shell::animate_gallery);
}

fn rename_mix(index: usize) {
    let Some((file, saved)) = with(|s| s.verse.mine.get(index).cloned()).flatten() else { return };
    let Some(name) = ask_line("Rename this theme", "New name", &saved.name, "") else { return };
    let name: String = name.chars().take(40).collect();
    let new = free_name(&name);
    if name != saved.name && keep_mix(&Saved { name: new.clone(), ..saved.clone() }) {
        // Only when the new one is there.
        let _ = std::fs::remove_file(file);
        with(|s| {
            let place = |s: &Shell, name: &str| s.verse.mine.iter().position(|(_, saved)| saved.name == name);
            let old = place(s, &saved.name);
            let new = place(s, &new);
            if let Some(gallery) = &mut s.gallery {
                let easel = &mut gallery.studio.easel;
                if matches!(easel.source, Source::Mine(index) if Some(index) == old) {
                    easel.belongs_to(new);
                }
            }
            s.refresh_mine();
            s.redraw_gallery();
        });
    }
}

fn copy_mix(index: usize) {
    if let Some((_, saved)) = with(|s| s.verse.mine.get(index).cloned()).flatten() {
        keep_mix(&Saved { name: free_name(&saved.name), ..saved });
    }
}

/// Writes the theme that is shown to a place of the person's choice.
fn export_mix() {
    let now = with(|s| {
        let options = &s.settings.verse;
        let mut mine = s.verse.mine.iter().map(|(_, saved)| saved);
        let own = mine.find(|saved| options.uses(&saved.mix, saved.stage.as_ref())).cloned();
        let name = "My theme".to_owned();
        own.unwrap_or_else(|| Saved { name, mix: options.mix, stage: options.piece().cloned() })
    });
    if let Some(saved) = now {
        export(saved);
    }
}

/// Writes a theme to a place of the person's choice.
fn export(saved: Saved) {
    let Saved { name, mix, stage } = saved;
    let Some(file) = asking(|owner| ask::place(owner, "Export this theme", &name, ("Themes", "toml"))) else {
        return;
    };
    let file = PathBuf::from(file);
    let name = file.file_stem().map_or(name, |stem| stem.to_string_lossy().into_owned());
    let text = toml::to_string(&Saved { name, mix, stage }).map_err(std::io::Error::other);
    if let Err(error) = text.and_then(|text| std::fs::write(&file, text)) {
        tell("The theme was not exported", &error.to_string());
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
            s.settings.verse.use_saved(&saved);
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

/// Opens the timing editor with the lyrics of the song, or with others.
fn open_desk(source: Option<String>) {
    let ready = with(|s| {
        let Some(playing) = &s.playing else { return false };
        // The same song: whatever was changed is still there.
        if s.on_desk() && source.is_none() {
            return true;
        }
        let track = playing.track.clone();
        let file = lyrics_file(&lyrics_folder(&s.file), &track);
        let known = if let Words::Found(lyrics) = &s.words { lyrics.source.clone() } else { String::new() };
        let later = f64::from(s.settings.verse.later(&verse::song_name(&track))) / 1000.0;
        let mut desk = desk::Desk::open(file, track, &known, later);
        if let Some(source) = &source {
            desk.replace(source);
            desk.note = "Not saved yet.".to_owned();
        }
        s.verse.desk = Some(desk);
        true
    });
    if ready != Some(true) {
        return tell("No song", "Play the song first, so MOCHI knows which one the lyrics belong to.");
    }
    gallery::open();
    with(|s| {
        s.turn_page(Page::Music);
        if let Some(gallery) = &mut s.gallery {
            gallery.studio.verse.part = Tab::Timing;
        }
    });
}

/// Asked before lyrics on the desk are replaced.
const REPLACE: PCWSTR = w!("The lyrics in the editor are not saved. Replace them?");

/// Whether lyrics on the desk may be thrown away. `text` asks for it.
fn may_replace(text: PCWSTR) -> bool {
    let changed = with(|s| s.verse.desk.as_ref().is_some_and(|desk| desk.sheet.is_changed()));
    if changed != Some(true) {
        return true;
    }
    asking(|owner| {
        let kind = MB_OKCANCEL | MB_ICONQUESTION | MB_DEFBUTTON2;
        // SAFETY: the strings are static.
        (unsafe { MessageBoxW(Some(owner), text, TITLE, kind) } == IDOK).then_some(())
    })
    .is_some()
}

fn import_lyrics() {
    let title = "Choose the lyrics of this song";
    if !may_replace(REPLACE) {
        return;
    }
    let Some(file) = asking(|owner| ask::file(owner, title, "Lyrics", &["lrc", "txt"])) else { return };
    match read_lyrics(std::path::Path::new(&file)) {
        Ok(text) => open_desk(Some(text)),
        Err(error) => tell("These lyrics could not be used", &error),
    }
}

fn new_lyrics() {
    if !may_replace(REPLACE) {
        return;
    }
    let mut fields = [("One line of the song in each row", Field::Page(String::new()))];
    let note = "Paste or type the words. After that you give each line its time.";
    if asking(|owner| ask::form(owner, "Write the lyrics", &mut fields, note).then_some(())).is_none() {
        return;
    }
    let [(_, Field::Page(text))] = fields else { return };
    if text.trim().is_empty() {
        return tell("No words", "There is nothing to put on the page.");
    }
    open_desk(Some(text));
}

/// Changes the words of a row, or adds rows behind it.
fn type_text(index: usize, add: bool) {
    let old = with(|s| {
        let row = s.verse.desk.as_ref()?.sheet.rows().get(index)?;
        Some(row.text.clone())
    });
    let old = old.flatten().unwrap_or_default();
    let (title, text) = if add { ("Add a line", String::new()) } else { ("Change this line", old) };
    let mut fields = [("Words", Field::Lines(text))];
    let note = "Several rows become several lines.";
    if asking(|owner| ask::form(owner, title, &mut fields, note).then_some(())).is_none() {
        return;
    }
    let [(_, Field::Lines(text))] = fields else { return };
    with(|s| {
        if let Some(desk) = &mut s.verse.desk {
            if add {
                desk.sheet.insert(index, &text);
            } else {
                desk.sheet.set_text(index, &text);
            }
            desk.follow();
        }
        s.animate_gallery();
    });
}

fn type_time(index: usize) {
    let old = with(|s| s.verse.desk.as_ref()?.sheet.rows().get(index)?.time).flatten();
    let old = old.map(sheet::stamp).unwrap_or_default();
    let note = "Minutes and seconds, as 1:02.50. An empty time cannot be saved here.";
    let Some(text) = ask_line("When this line starts", "Time", &old, note) else { return };
    match sheet::read_stamp(&text) {
        Some(time) => {
            with(|s| {
                if let Some(desk) = &mut s.verse.desk {
                    desk.sheet.set_time(index, Some(time));
                }
                s.animate_gallery();
            });
        }
        None => tell("This is not a time", "Write it as 1:02.50, or only in seconds."),
    }
}

fn draw_moving(canvas: &Canvas, design: &Design, area: Rect, touch: &mut Touch) {
    let color = &design.theme.color;
    canvas.fill(area, 18.0, color.accent.fade(0.18));
    canvas.outline(area.inset(1.5), 18.0, 3.0, design.accent_ink);
    let words = Rect::new(area.x + 18.0, area.y + 12.0, area.w - 130.0, 28.0);
    canvas.fill(Rect { w: 236.0, ..words }, 14.0, color.surface_raised);
    let inner = Rect { x: words.x + 14.0, w: 220.0, ..words };
    canvas.text(inner, "Drag it where you like", Text::Label, color.text, Align::Left);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyrics_from_files_are_checked_and_nothing_is_invented() {
        let folder = std::env::temp_dir().join(format!("mochi-lyrics-in-{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("makes a folder");
        let place = folder.join("song.txt");
        std::fs::write(&place, "\u{feff}one line\nand another").expect("writes");
        let lyrics = Lyrics::parse(&read_lyrics(&place).expect("words"), 60.0);
        assert_eq!((lyrics.lines.len(), lyrics.sync), (2, Sync::None));
        std::fs::write(&place, " \n\n").expect("writes");
        assert!(read_lyrics(&place).is_err());
        std::fs::write(&place, vec![b'a'; LARGEST as usize + 1]).expect("writes");
        assert!(read_lyrics(&place).is_err());
        std::fs::write(&place, [0xff, 0xfe, b'h', b'i']).expect("writes");
        assert!(read_lyrics(&place).is_ok());
        let _ = std::fs::remove_dir_all(folder);
    }
}
