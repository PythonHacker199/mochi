//! Twelve ways to show the words of a song.
//!
//! Each look is a composition of its own: where the words stand, in which type, and
//! what is around them. They share the timing. If only the start of a line is known,
//! the line is shown as one, and no word is marked as sung.
//!
//! Everything is a function of the song's time. A jump in the song needs nothing
//! special: the next picture is simply that of another time.

use std::rc::Rc;
use std::sync::Arc;

use mochi_design::Color;
use mochi_design::icons::Icon;
use mochi_design::prefs::{Design, IconStyle};
use mochi_design::shape::{Path, Shape};
use mochi_music::motion::letters_stand_alone;
use mochi_music::{Line, Lyrics, Sync};
use mochi_paint::{Align, Block, Canvas, Lettering, Picture, Rect, Resources};
use windows::core::Result;

use super::style::{GRID, MARGIN, Moves, Palette, Voice, arrive, glide};
use super::{Face, Ground, Look, Mix};
use crate::backdrop::Behind;
use crate::colors::Trio;
use crate::effects::Effect;
use crate::layout::nearest_free;
use crate::media::Playing;
use crate::player::{Next, Player};

pub struct Stage<'a> {
    pub canvas: &'a Canvas<'a>,
    pub res: &'a Resources,
    pub design: &'a Design,
    pub behind: Option<&'a Behind<'a>>,
    pub area: Rect,
    pub lyrics: &'a Arc<Lyrics>,
    pub mix: &'a Mix,
    pub trio: Trio,
    /// The song, for its names, and the cover.
    pub playing: Option<&'a Playing>,
    pub player: &'a Player,
    /// Where the lyrics are, in seconds. The only thing that decides about lines.
    pub now: f64,
    /// The first line of lyrics without times.
    pub page: usize,
    /// How to turn them, if there are keys for it.
    pub keys: &'a str,
    /// For slow movement that is not tied to the song.
    pub time: f32,
    pub moves: Moves,
}

impl Look {
    /// The room it needs, in DIPs.
    pub const fn size(self) -> (f32, f32) {
        match self {
            Self::Subtitle => (960.0, 208.0),
            Self::Poetry => (600.0, 344.0),
            Self::Performance => (680.0, 344.0),
            Self::Cover => (800.0, 344.0),
            Self::Karaoke => (880.0, 296.0),
            Self::Dream => (880.0, 256.0),
            Self::Magazine => (784.0, 400.0),
            Self::Pure => (896.0, 264.0),
            Self::Linked => (864.0, 280.0),
            Self::Typewriter => (624.0, 272.0),
            Self::Collage => (744.0, 304.0),
            Self::Terminal => (640.0, 280.0),
        }
    }

    /// Whether it brings a surface of its own that covers the wallpaper.
    pub const fn covers(self) -> bool {
        matches!(self, Self::Cover | Self::Magazine | Self::Typewriter | Self::Terminal)
    }

    pub const fn voice(self) -> Voice {
        match self {
            Self::Subtitle | Self::Karaoke => Voice::Subtitle,
            Self::Poetry => Voice::Verse,
            Self::Performance | Self::Pure => Voice::Poster,
            Self::Cover | Self::Dream => Voice::Whisper,
            Self::Magazine | Self::Collage => Voice::Headline,
            Self::Linked => Voice::Around,
            Self::Typewriter => Voice::Typewriter,
            Self::Terminal => Voice::Console,
        }
    }
}

/// Where a word stands in its line.
struct Spot {
    place: Rect,
    start: f64,
    end: f64,
}

/// A line, laid out as one piece of text.
struct Set {
    block: Block,
    spots: Vec<Spot>,
    /// Of the room it was laid out in.
    w: f32,
    h: f32,
}

/// How a line is laid out.
#[derive(Clone, Copy)]
struct Frame {
    voice: Voice,
    w: f32,
    h: f32,
    align: Align,
    /// Rows of about the same length, instead of one word alone at the end.
    even: bool,
}

/// A word on its own, for looks that place them freely.
struct Piece {
    block: Block,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    start: f64,
    /// In radians.
    turn: f32,
}

impl Piece {
    fn middle(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h * 0.54)
    }
}

#[derive(PartialEq)]
struct Key {
    look: Look,
    face: Face,
    room: super::Room,
    font: String,
    area: (u32, u32),
}

/// The longest path in the look with linked words.
const MOST_STOPS: usize = 9;
/// So many laid-out lines are kept.
const KEPT: usize = 16;

#[derive(Default)]
pub struct Words {
    of: Option<(Key, Arc<Lyrics>)>,
    /// By line, and by what it is for.
    sets: Vec<(usize, u8, Rc<Set>)>,
    pieces: Vec<(usize, Rc<Vec<Piece>>)>,
    /// The soft shade behind the words, for an area of this size.
    shade: Option<(f32, f32, Picture)>,
    /// The colours of the dreamy look.
    haze: Option<(Trio, (f32, f32), [Picture; 2])>,
}

/// Which line is shown, and how far it has come.
#[derive(Clone, Copy)]
struct Turn {
    at: usize,
    /// From 0 to 1; more than half at the time of the line.
    come: f32,
    /// 1, and towards 0 when it goes and nothing follows.
    stay: f32,
}

impl Turn {
    /// The line before, in the same place.
    fn going(self) -> f32 {
        Moves::swap(self.come).0
    }

    fn coming(self) -> f32 {
        // The first line has nobody before it.
        if self.at == 0 { self.come } else { Moves::swap(self.come).1 }
    }
}

/// The width of the picture of the soft shade. It is stretched, so it can be small.
const SHADE_WIDTH: usize = 160;

/// Dark in the middle and nothing at the edges, with no step in between.
fn shade(area: Rect) -> (usize, usize, Vec<u8>) {
    let height = ((SHADE_WIDTH as f32 * area.h / area.w) as usize).clamp(8, 2 * SHADE_WIDTH);
    // An ellipse has no corners that could be seen.
    let off = |at: usize, all: usize| (at as f32 / (all - 1) as f32) * 2.0 - 1.0;
    let mut pixels = Vec::with_capacity(SHADE_WIDTH * height * 4);
    for y in 0..height {
        for x in 0..SHADE_WIDTH {
            let strength = glide((1.0 - off(x, SHADE_WIDTH).hypot(off(y, height))) * 1.25);
            pixels.extend([0, 0, 0, (strength * 255.0 * 0.44).round() as u8]);
        }
    }
    (SHADE_WIDTH, height, pixels)
}

/// One colour that becomes another from left to right, and nothing at the edges.
fn haze(area: Rect, from: Color, to: Color) -> (usize, usize, Vec<u8>) {
    let (w, h, mut pixels) = shade(area);
    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let across = (index % w) as f32 / (w - 1) as f32;
        let color = from.mix(to, glide(across));
        let alpha = f32::from(pixel[3]) / 255.0;
        for (value, part) in pixel.iter_mut().zip([color.b, color.g, color.r]) {
            *value = (f32::from(part) * alpha) as u8;
        }
    }
    (w, h, pixels)
}

/// Always the same number from 0 to 1 for the same numbers.
pub fn chance(a: usize, b: usize) -> f32 {
    let mut x = (a as u32).wrapping_mul(0x9E37_79B9) ^ (b as u32).wrapping_mul(0x85EB_CA6B) ^ 0x5bd1;
    x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ (x >> 12)).wrapping_mul(0x297A_2D39);
    (x ^ (x >> 15)) as f32 / u32::MAX as f32
}

fn between(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Words {
    /// The graphics device is gone, or nothing is shown any more.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    fn set(&mut self, s: &Stage, index: usize, role: u8, frame: Frame) -> Option<Rc<Set>> {
        let line = s.lyrics.lines.get(index)?;
        if let Some((_, _, set)) = self.sets.iter().find(|(at, of, _)| (*at, *of) == (index, role)) {
            return Some(set.clone());
        }
        let set = Rc::new(s.canvas.try_make(|| Set::new(s, line, frame))?);
        if self.sets.len() >= KEPT {
            let far = |at: usize| self.sets[at].0.abs_diff(index);
            if let Some(farthest) = (0..self.sets.len()).max_by_key(|at| far(*at)) {
                self.sets.swap_remove(farthest);
            }
        }
        self.sets.push((index, role, set.clone()));
        Some(set)
    }

    fn pieces(&mut self, s: &Stage, index: usize) -> Option<Rc<Vec<Piece>>> {
        let line = s.lyrics.lines.get(index)?;
        if let Some((_, pieces)) = self.pieces.iter().find(|(at, _)| *at == index) {
            return Some(pieces.clone());
        }
        let made = s.canvas.try_make(|| match s.mix.look {
            Look::Performance => poster(s, line),
            Look::Collage => scraps(s, line, index),
            _ => linked(s, line, index),
        })?;
        let made = Rc::new(made);
        self.pieces.retain(|(at, _)| at.abs_diff(index) <= 2);
        self.pieces.push((index, made.clone()));
        Some(made)
    }

    /// Draws the words, and tells when the next picture is needed.
    pub fn draw(&mut self, s: &Stage) -> Next {
        let key = Key {
            look: s.mix.look,
            face: s.mix.face,
            room: s.mix.room,
            font: s.design.font.clone(),
            area: (s.area.w as u32, s.area.h as u32),
        };
        if !self.of.as_ref().is_some_and(|(old, lyrics)| *old == key && Arc::ptr_eq(lyrics, s.lyrics)) {
            (self.sets, self.pieces) = (Vec::new(), Vec::new());
            self.of = Some((key, s.lyrics.clone()));
        }
        if s.lyrics.lines.is_empty() {
            return Next::Never;
        }
        let mut next = Next::Never;
        s.canvas.placed(s.area.x, s.area.y, 1.0, || {
            next = if s.lyrics.sync == Sync::None { self.reading(s) } else { self.sung(s) };
        });
        next
    }

    fn sung(&mut self, s: &Stage) -> Next {
        let moves = s.moves();
        let lines = &s.lyrics.lines;
        // A line starts to come a little before its time, so that it is there in time.
        let at = s.lyrics.line_at(s.now + moves.lead);
        let pause = s.lyrics.break_at(s.now);
        if let Some(at) = at {
            let line = &lines[at];
            let follows = lines.get(at + 1).is_some_and(|next| next.start - line.leave() < 0.5);
            let stay = if follows { 1.0 } else { moves.stay(s.now, line.leave()) };
            let turn = Turn { at, come: moves.come(s.now, line.start), stay };
            if turn.stay > 0.0 || s.mix.look.covers() {
                self.look(s, turn);
            }
        }
        let mut next = self.wake(s, at);
        if let Some(done) = pause.filter(|_| at.is_none_or(|at| s.now >= lines[at].leave())) {
            s.pause(done);
            next = next.sooner(s.wait_for(s.now + 0.1));
        }
        next
    }

    /// Between two changes nothing is drawn at all.
    fn wake(&self, s: &Stage, at: Option<usize>) -> Next {
        let moves = s.moves();
        let mut next = Next::Never;
        let mut span = |from: f64, length: f64| {
            // One more picture after the end, so that everything stands where it belongs.
            if s.now < from {
                next = next.sooner(s.wait_for(from));
            } else if s.now < from + length + 0.02 {
                next = next.sooner(if s.runs() { Next::Frame } else { Next::Never });
            }
        };
        let first = at.unwrap_or(0);
        for line in s.lyrics.lines.iter().skip(first).take(2) {
            span(line.start - moves.lead, moves.line);
        }
        if let Some(line) = at.map(|at| &s.lyrics.lines[at]) {
            span(line.leave() - moves.leave, moves.leave);
            for word in line.words.iter().filter(|_| line.timed) {
                let length = if s.mix.look == Look::Karaoke { word.end - word.start } else { 0.0 };
                span(word.start, length.max(moves.word));
            }
            // How far the line is can be seen in this look.
            if s.mix.look == Look::Karaoke && s.now < line.leave() {
                // The rule moves by a few pixels in a second, so few pictures are enough.
                next = next.sooner(s.wait_for(s.now + 0.1));
            }
        }
        if s.mix.look == Look::Dream && moves.drift && s.runs() {
            next = next.sooner(Next::After(0.08));
        }
        next
    }

    /// Lyrics without times: a page to read, that the person turns.
    fn reading(&mut self, s: &Stage) -> Next {
        let covers = s.mix.look.covers();
        let page = s.page.min(s.lyrics.lines.len() - 1);
        let p = if covers { s.surface() } else { s.ground(&mut self.shade) };
        let (w, h) = (s.area.w, s.area.h);
        let voice = match s.mix.look.voice() {
            Voice::Poster | Voice::Headline | Voice::Subtitle | Voice::Whisper => Voice::Around,
            other => other,
        };
        let centred = matches!(s.mix.look, Look::Subtitle | Look::Karaoke | Look::Dream);
        let align = if centred { Align::Center } else { Align::Left };
        let frame = Frame { voice, w: w - MARGIN * 2.0, h: h * 0.4, align, even: centred };
        s.readable(&p, || {
            let mut y = GRID * 3.0;
            let end = h - GRID * 5.0;
            for index in page..s.lyrics.lines.len() {
                let Some(set) = self.set(s, index, 9, frame) else { break };
                if y + set.h > end {
                    break;
                }
                let x = if centred { (w - set.w) / 2.0 } else { MARGIN };
                s.canvas.block(&set.block, x, y, if index == page { p.ink } else { p.ink.fade(0.82) });
                y += set.h + GRID;
            }
            let count = s.lyrics.lines.len();
            let note = format!("No times for this song  ·  line {} of {count}", page + 1);
            let note = if s.keys.is_empty() { note } else { format!("{note}  ·  {}", s.keys) };
            let row = Rect::new(MARGIN, h - GRID * 4.0, w - MARGIN * 2.0, 20.0);
            s.note(row, &note, p.soft, align);
        });
        Next::Never
    }

    fn look(&mut self, s: &Stage, t: Turn) {
        match s.mix.look {
            Look::Subtitle => self.subtitle(s, t),
            Look::Poetry => self.poetry(s, t),
            Look::Performance => self.performance(s, t),
            Look::Cover => self.cover(s, t),
            Look::Karaoke => self.karaoke(s, t),
            Look::Dream => self.dream(s, t),
            Look::Magazine => self.magazine(s, t),
            Look::Pure => self.pure(s, t),
            Look::Linked => self.linked(s, t),
            Look::Typewriter => self.typewriter(s, t),
            Look::Collage => self.collage(s, t),
            Look::Terminal => self.terminal(s, t),
        }
    }

    /// As in a film: the line low and centred, and the next one small below it.
    fn subtitle(&mut self, s: &Stage, t: Turn) {
        let p = s.ground(&mut self.shade).fade(t.stay);
        let (w, h) = (s.area.w, s.area.h);
        let main = Frame {
            voice: Voice::Subtitle,
            w: w - MARGIN * 3.0,
            h: h - 84.0,
            align: Align::Center,
            even: true,
        };
        let small = Frame { voice: Voice::Around, h: 30.0, ..main };
        let far = s.moves().far;
        // Two rows stand higher than one, so that the lower edge stays where it is.
        let foot = h - 60.0;
        s.readable(&p, || {
            if let Some(last) = t.at.checked_sub(1).and_then(|at| self.set(s, at, 0, main)) {
                let y = foot - last.h - far * t.come;
                s.gone(&last, (w - last.w) / 2.0, y, &p, t.going());
            }
            let Some(set) = self.set(s, t.at, 0, main) else { return };
            let y = foot - set.h + far * (1.0 - t.come);
            s.print(&set, t.at, (w - set.w) / 2.0, y, &p.fade(t.coming()));
            if let Some(next) = self.set(s, t.at + 1, 1, small) {
                let color = p.soft.fade(t.come);
                s.canvas.block(&next.block, (w - next.w) / 2.0, h - 44.0, color);
            }
        });
    }

    /// A page of printed verse. The lines stand still in their column; only the light
    /// and the page move on.
    fn poetry(&mut self, s: &Stage, t: Turn) {
        let p = s.ground(&mut self.shade);
        let (w, h) = (s.area.w, s.area.h);
        let left = MARGIN + GRID * 5.0;
        let wide = w - left - MARGIN;
        let frame = Frame { voice: Voice::Verse, w: wide, h: h * 0.4, align: Align::Left, even: false };
        let head = 56.0;
        s.readable(&p, || {
            // The running head of a book: what this is, and which verse.
            let (title, artist) = s.names();
            s.note(
                Rect::new(left, GRID * 2.0, wide - 60.0, 20.0),
                &format!("{title}  ·  {artist}"),
                p.soft,
                Align::Left,
            );
            let folio = format!("{}", t.at + 1);
            s.note(Rect::new(w - MARGIN - 60.0, GRID * 2.0, 60.0, 20.0), &folio, p.soft, Align::Right);
            s.canvas.fill(Rect::new(left, head - 8.0, wide, 1.0), 0.0, p.faint);
            s.canvas.clipped(Rect::new(0.0, head, w, h - head), || {
                let gap = GRID * s.mix.room.factor();
                let height =
                    |words: &mut Self, at: usize| words.set(s, at, 0, frame).map_or(0.0, |set| set.h + gap);
                // One line that was, and then the one that is.
                let earlier = t.at.checked_sub(2).map_or(0.0, |at| height(self, at));
                let go = if t.at == 0 { 0.0 } else { glide(t.come) };
                let mut y = head + GRID - between(0.0, earlier, go);
                for at in t.at.saturating_sub(2)..t.at + 5 {
                    let Some(set) = self.set(s, at, 0, frame) else { break };
                    let (is, was) = (at == t.at, at + 1 == t.at);
                    let light = if is {
                        t.come * t.stay
                    } else if was {
                        1.0 - t.come
                    } else {
                        0.0
                    };
                    let gone = if at + 2 == t.at { 1.0 - go } else { 1.0 };
                    let fits = arrive((h - y) / 40.0);
                    if is {
                        s.print(&set, at, left, y, &p.dim(light).fade(fits));
                    } else {
                        s.canvas.block(&set.block, left, y, p.dim(light).ink.fade(gone * fits));
                    }
                    if light > 0.0 {
                        // A mark in the margin, like one made with a pencil.
                        let mark = Rect::new(left - GRID * 2.5, y + 5.0, 2.0, set.h - 10.0);
                        s.canvas.fill(mark, 1.0, p.accent.fade(light * gone));
                    }
                    y += set.h + gap;
                    if y > h {
                        break;
                    }
                }
            });
        });
    }

    /// Rows as wide as the stage. A word steps up into its row when it is sung; without
    /// word times the whole line does.
    fn performance(&mut self, s: &Stage, t: Turn) {
        let p = s.ground(&mut self.shade).fade(t.stay);
        let moves = s.moves();
        s.readable(&p, || {
            if let Some(last) = t.at.checked_sub(1).and_then(|at| self.pieces(s, at)) {
                let alpha = t.going();
                for piece in last.iter().filter(|_| alpha > 0.0) {
                    s.canvas.block(&piece.block, piece.x, piece.y - moves.far * t.come, p.ink.fade(alpha));
                }
            }
            let Some(pieces) = self.pieces(s, t.at) else { return };
            let line = &s.lyrics.lines[t.at];
            let newest = pieces.iter().rposition(|piece| s.now >= piece.start);
            for (index, piece) in pieces.iter().enumerate() {
                let come = if line.timed { moves.light(s.now, piece.start) } else { t.coming() };
                if come <= 0.0 {
                    continue;
                }
                let accent = line.timed && Some(index) == newest;
                let color = if accent { p.accent } else { p.ink };
                if come >= 1.0 || moves.far <= 0.0 {
                    s.canvas.block(&piece.block, piece.x, piece.y, color.fade(come));
                    continue;
                }
                // It rises out of its own row. Tails of letters reach a little below that.
                let step = piece.h * 0.5 * (1.0 - come);
                let row = Rect::new(piece.x - 6.0, piece.y, piece.w + 12.0, piece.h * 1.2);
                s.canvas.clipped(row, || {
                    s.canvas.block(&piece.block, piece.x, piece.y + step, color.fade(come));
                });
            }
        });
    }

    /// The artwork, large and whole, and the words beside it on its own colours.
    fn cover(&mut self, s: &Stage, t: Turn) {
        let (canvas, w, h) = (s.canvas, s.area.w, s.area.h);
        let p = s.surface();
        let side = h - MARGIN * 2.0;
        let art = Rect::new(MARGIN, MARGIN, side, side);
        s.artwork(art, &p);
        let left = art.right() + MARGIN + GRID;
        let wide = w - left - MARGIN;
        let frame = Frame { voice: Voice::Whisper, w: wide, h: h * 0.52, align: Align::Left, even: false };
        let around = Frame { voice: Voice::Around, w: wide, h: 56.0, ..frame };
        let far = s.moves().far;
        canvas.clipped(Rect::new(left - 4.0, 0.0, wide + 8.0, h), || {
            let top = MARGIN - 6.0;
            if let Some(last) = t.at.checked_sub(1).and_then(|at| self.set(s, at, 0, frame)) {
                s.gone(&last, left, top - far * t.come, &p, t.going());
            }
            let Some(set) = self.set(s, t.at, 0, frame) else { return };
            s.print(&set, t.at, left, top + far * (1.0 - t.come), &p.fade(t.coming() * t.stay));
            if let Some(next) = self.set(s, t.at + 1, 1, around) {
                let y = top + set.h + GRID * 2.0;
                canvas.block(&next.block, left, y, p.soft.fade(t.come));
            }
            let (title, artist) = s.names();
            let foot = art.bottom();
            canvas.fill(Rect::new(left, foot - 50.0, GRID * 4.0, 2.0), 0.0, p.accent);
            s.note(Rect::new(left, foot - 40.0, wide, 20.0), title, p.ink, Align::Left);
            s.note(Rect::new(left, foot - 21.0, wide, 20.0), artist, p.soft, Align::Left);
        });
    }

    /// The line that is sung is large, its neighbours are small, and a rule shows how
    /// far it is.
    fn karaoke(&mut self, s: &Stage, t: Turn) {
        let p = s.ground(&mut self.shade).fade(t.stay);
        let (w, h) = (s.area.w, s.area.h);
        const SMALL: f32 = 0.56;
        let frame = Frame {
            voice: Voice::Subtitle,
            w: w - MARGIN * 2.0,
            h: h * 0.36,
            align: Align::Center,
            even: true,
        };
        let first = t.at.saturating_sub(3);
        let sets: Vec<_> = (first..t.at + 4).map_while(|at| self.set(s, at, 0, frame)).collect();
        let gap = GRID * 1.75 * s.mix.room.factor();
        // The middle of row `at` while row `here` is the large one.
        let place = |at: usize, here: usize| {
            let tall = |row: usize| sets[row - first].h * if row == here { 1.0 } else { SMALL };
            let (low, high) = (at.min(here), at.max(here));
            let way: f32 = (low..high).map(|row| (tall(row) + tall(row + 1)) / 2.0 + gap).sum();
            if at < here { -way } else { way }
        };
        let middle = h * 0.44;
        let come = glide(t.come);
        s.readable(&p, || {
            for (index, set) in sets.iter().enumerate() {
                let at = first + index;
                let now = place(at, t.at);
                let y = match t.at.checked_sub(1).filter(|before| *before >= first) {
                    Some(before) => between(place(at, before), now, come),
                    None => now,
                };
                let large = if at == t.at {
                    come
                } else if at + 1 == t.at {
                    1.0 - come
                } else {
                    0.0
                };
                let scale = between(SMALL, 1.0, large);
                // Rows go out towards the edges.
                let edge = arrive((h * 0.5 - y.abs()) / (h * 0.24));
                let q = p.dim(large).fade(edge);
                s.canvas.placed((w - set.w * scale) / 2.0, middle + y - set.h * scale / 2.0, scale, || {
                    if at == t.at {
                        s.sweep(set, at, &q)
                    } else {
                        s.canvas.block(&set.block, 0.0, 0.0, q.ink)
                    }
                });
            }
            let line = &s.lyrics.lines[t.at];
            if let Some(set) = sets.get(t.at - first) {
                let length = (line.leave() - line.start).max(0.1);
                let done = ((s.now - line.start) / length).clamp(0.0, 1.0) as f32;
                let rule = Rect::new(w / 2.0 - 60.0, middle + set.h / 2.0 + gap * 0.42, 120.0, 2.0);
                s.canvas.fill(rule, 1.0, p.faint.fade(t.come));
                s.canvas.fill(Rect { w: rule.w * done, ..rule }, 1.0, p.accent.fade(t.come));
            }
        });
    }

    /// Light in the colours of the cover, and one line that comes and goes slowly.
    fn dream(&mut self, s: &Stage, t: Turn) {
        let p = s.ground(&mut self.shade).fade(t.stay);
        let (w, h) = (s.area.w, s.area.h);
        // Two hazes in the colours of the cover, and one slowly gives way to the other.
        let turn = if s.moves().drift { (s.time * 0.12).sin() * 0.5 + 0.5 } else { 0.5 };
        let whole = Rect::new(0.0, 0.0, w, h);
        if !self.haze.as_ref().is_some_and(|(trio, size, _)| *trio == s.trio && *size == (w, h)) {
            let [a, b, c] = s.trio;
            let make = |from, to| {
                let (w, h, pixels) = haze(whole, from, to);
                s.canvas.make_picture(w as u32, h as u32, &pixels)
            };
            self.haze = make(a, b).zip(make(b, c)).map(|(one, two)| (s.trio, (w, h), [one, two]));
        }
        if let Some((.., [one, two])) = &self.haze {
            s.canvas.picture(one, whole, 0.0, (0.35 + 0.65 * (1.0 - turn)) * t.stay);
            s.canvas.picture(two, whole, 0.0, (0.35 + 0.65 * turn) * t.stay);
        }
        let frame = Frame {
            voice: Voice::Whisper,
            w: w - MARGIN * 3.0,
            h: h - MARGIN * 2.0,
            align: Align::Center,
            even: true,
        };
        let grow = s.moves().grow;
        s.readable(&p, || {
            let place = |set: &Set, scale: f32, draw: &dyn Fn()| {
                let (x, y) = ((w - set.w * scale) / 2.0, (h - set.h * scale) / 2.0);
                s.canvas.placed(x, y, scale, draw);
            };
            if let Some(last) = t.at.checked_sub(1).and_then(|at| self.set(s, at, 0, frame)) {
                place(&last, 1.0 + grow * t.come, &|| s.gone(&last, 0.0, 0.0, &p, t.going()));
            }
            if let Some(set) = self.set(s, t.at, 0, frame) {
                place(&set, 1.0 - grow * (1.0 - t.come), &|| {
                    s.print(&set, t.at, 0.0, 0.0, &p.fade(t.coming()))
                });
            }
        });
    }

    /// A page with a grid of twelve columns: facts on the left, one large headline.
    fn magazine(&mut self, s: &Stage, t: Turn) {
        let (canvas, w, h) = (s.canvas, s.area.w, s.area.h);
        let p = s.surface();
        let column = (w - MARGIN * 2.0) / 12.0;
        let x = |columns: f32| MARGIN + column * columns;
        let top = MARGIN;
        canvas.fill(Rect::new(MARGIN, top, w - MARGIN * 2.0, 3.0), 0.0, p.ink);
        // Facts in the first three columns.
        let fact = column * 2.6;
        let (title, artist) = s.names();
        s.note(Rect::new(MARGIN, top + 14.0, fact, 20.0), title, p.ink, Align::Left);
        s.note(Rect::new(MARGIN, top + 33.0, fact, 20.0), artist, p.soft, Align::Left);
        let art = Rect::new(MARGIN, h - MARGIN - fact, fact, fact);
        s.artwork(art, &p);
        // Lines move from one column to another, as a layout would.
        let shift = |at: usize| if at.is_multiple_of(2) { 0.0 } else { column };
        let frame = Frame {
            voice: Voice::Headline,
            w: column * 8.0,
            h: h - MARGIN * 2.0 - 100.0,
            align: Align::Left,
            even: false,
        };
        let around = Frame { voice: Voice::Verse, w: column * 7.0, h: 40.0, ..frame };
        let far = s.moves().far;
        let y = top + 18.0;
        if let Some(last) = t.at.checked_sub(1).and_then(|at| self.set(s, at, 0, frame)) {
            s.gone(&last, x(3.0) + shift(t.at - 1), y - far * t.come, &p, t.going());
        }
        if let Some(set) = self.set(s, t.at, 0, frame) {
            let place = (x(3.0) + shift(t.at), y + far * (1.0 - t.come));
            s.print(&set, t.at, place.0, place.1, &p.fade(t.coming() * t.stay));
        }
        let foot = h - MARGIN - 42.0;
        canvas.fill(Rect::new(x(3.0), foot, column * 9.0, 1.0), 0.0, p.faint);
        if let Some(next) = self.set(s, t.at + 1, 1, around) {
            canvas.block(&next.block, x(3.0), foot + 10.0, p.soft.fade(t.come));
        }
        let folio = Rect::new(w - MARGIN - 80.0, top + 14.0, 80.0, 20.0);
        s.note(folio, &format!("{} / {}", t.at + 1, s.lyrics.lines.len()), p.accent, Align::Right);
    }

    /// Letters, and nothing else.
    fn pure(&mut self, s: &Stage, t: Turn) {
        let p = s.ground(&mut self.shade).fade(t.stay);
        let (w, h) = (s.area.w, s.area.h);
        let frame = Frame {
            voice: Voice::Poster,
            w: w - MARGIN * 2.0,
            h: h - MARGIN,
            align: Align::Left,
            even: false,
        };
        s.readable(&p, || {
            if let Some(last) = t.at.checked_sub(1).and_then(|at| self.set(s, at, 0, frame)) {
                s.gone(&last, MARGIN, (h - last.h) / 2.0, &p, t.going());
            }
            if let Some(set) = self.set(s, t.at, 0, frame) {
                s.print(&set, t.at, MARGIN, (h - set.h) / 2.0, &p.fade(t.coming()));
            }
        });
    }

    /// The sentence as a path from word to word.
    fn linked(&mut self, s: &Stage, t: Turn) {
        let p = s.ground(&mut self.shade).fade(t.stay);
        let (canvas, moves) = (s.canvas, s.moves());
        let line = &s.lyrics.lines[t.at];
        let Some(pieces) = self.pieces(s, t.at) else { return };
        let plate = Color::rgb(24, 24, 28);
        let lit = |piece: &Piece| if line.timed { moves.light(s.now, piece.start) } else { t.come };
        for pair in pieces.windows(2) {
            let ((ax, ay), (bx, by)) = (pair[0].middle(), pair[1].middle());
            let half = (ax + bx) / 2.0;
            let path = |a: (f32, f32), b: (f32, f32), c: (f32, f32), d: (f32, f32)| {
                Shape::Path(Path::start(a.0, a.1).curve(b, c, d))
            };
            let whole = path((ax, ay), (half, ay), (half, by), (bx, by));
            canvas.stroke_shape(&whole, 1.5, p.ink.fade(0.34 * t.come * t.stay));
            // With word times the path is drawn while the singer goes along it.
            let length = (pair[1].start - pair[0].start).max(0.05);
            let gone = if line.timed { ((s.now - pair[0].start) / length) as f32 } else { t.come };
            if gone > 0.0 {
                let k = gone.min(1.0);
                let mix = |a: (f32, f32), b: (f32, f32)| (between(a.0, b.0, k), between(a.1, b.1, k));
                let (a, b, c, d) = ((ax, ay), (half, ay), (half, by), (bx, by));
                let (ab, bc, cd) = (mix(a, b), mix(b, c), mix(c, d));
                let (abc, bcd) = (mix(ab, bc), mix(bc, cd));
                canvas.stroke_shape(&path(a, ab, abc, mix(abc, bcd)), 2.0, p.accent.fade(t.come * t.stay));
            }
        }
        for piece in pieces.iter() {
            let on = lit(piece);
            let cell = Rect::new(piece.x - 14.0, piece.y - 3.0, piece.w + 28.0, piece.h + 6.0);
            canvas.fill(cell, 8.0, plate.fade(0.90 * t.come * t.stay));
            canvas.outline(cell, 8.0, 1.0, p.faint.mix(p.accent, on).fade(t.come));
            let ink = Color::rgb(250, 249, 246).fade((0.56 + 0.44 * on) * t.come * t.stay);
            canvas.block(&piece.block, piece.x, piece.y, ink);
        }
    }

    /// A sheet of paper. A new line is typed in a moment, or word by word as it is sung.
    fn typewriter(&mut self, s: &Stage, t: Turn) {
        let (canvas, w, h) = (s.canvas, s.area.w, s.area.h);
        let p = s.surface();
        let left = MARGIN * 1.75;
        let frame = Frame {
            voice: Voice::Typewriter,
            w: w - left - MARGIN * 1.25,
            h: h * 0.36,
            align: Align::Left,
            even: false,
        };
        // The margin line of the paper.
        canvas.fill(Rect::new(left - GRID * 1.75, 0.0, 1.0, h), 0.0, Color::rgb(196, 92, 80).fade(0.42));
        canvas.clipped(Rect::new(0.0, GRID, w, h - GRID), || {
            let Some(set) = self.set(s, t.at, 0, frame) else { return };
            let go = glide(t.come);
            let mut y = h - GRID * 4.5 - set.h * if t.at == 0 { 1.0 } else { go };
            let line = &s.lyrics.lines[t.at];
            let count = set.spots.len().max(1) as f64;
            let mut caret = (left, y);
            for (index, spot) in set.spots.iter().enumerate() {
                let start = if line.timed || s.moves.still {
                    spot.start
                } else {
                    line.start - s.moves().lead + 0.32 * index as f64 / count
                };
                if s.now >= start {
                    let place = spot.place;
                    let clip = Rect::new(left + place.x - 1.0, y + place.y, place.w + 2.0, place.h);
                    canvas.clipped(clip, || canvas.block(&set.block, left, y, p.ink));
                    caret = (clip.right() + 2.0, y + place.y);
                }
            }
            if line.timed && s.now < line.leave() {
                canvas.fill(Rect::new(caret.0, caret.1 + 6.0, 11.0, 22.0), 0.0, p.accent.fade(0.85));
            }
            for by in 1..5 {
                let Some(set) = t.at.checked_sub(by).and_then(|at| self.set(s, at, 0, frame)) else { break };
                y -= set.h;
                if y + set.h < 0.0 {
                    break;
                }
                canvas.block(&set.block, left, y, p.soft.fade(1.0 - 0.18 * (by - 1) as f32));
            }
        });
    }

    /// Words cut out of paper and put down one after another.
    fn collage(&mut self, s: &Stage, t: Turn) {
        let p = s.ground(&mut self.shade);
        let moves = s.moves();
        let Some(pieces) = self.pieces(s, t.at) else { return };
        let line = &s.lyrics.lines[t.at];
        let papers = [
            (Color::rgb(248, 244, 234), Color::rgb(28, 26, 24)),
            (Color::rgb(30, 30, 32), Color::rgb(248, 244, 234)),
            (Color::rgb(222, 214, 196), Color::rgb(28, 26, 24)),
        ];
        for (index, piece) in pieces.iter().enumerate() {
            let come = if line.timed { moves.light(s.now, piece.start) } else { t.come };
            if come <= 0.0 {
                continue;
            }
            let (paper, ink) = papers[(chance(t.at, index + 40) * 3.0) as usize % 3];
            let ink = if index % 5 == 2 && ink.luminance() < 0.1 {
                p.accent.readable_on(&[paper], 4.5)
            } else {
                ink
            };
            let sheet = Rect::new(piece.x - 12.0, piece.y, piece.w + 24.0, piece.h);
            let (x, y) = piece.middle();
            s.canvas.turned(x, y, piece.turn, || {
                s.canvas.posed(x, y, 1.0 + moves.grow * 2.0 * (1.0 - come), (0.0, 0.0), || {
                    let under = Rect { x: sheet.x + 1.5, y: sheet.y + 3.0, ..sheet };
                    s.canvas.fill(under, 1.0, Color::BLACK.fade(0.30 * come * t.stay));
                    s.canvas.fill(sheet, 1.0, paper.fade(come * t.stay));
                    s.canvas.block(&piece.block, piece.x, piece.y, ink.fade(come * t.stay));
                });
            });
        }
    }

    /// A log that grows by one row for each line.
    fn terminal(&mut self, s: &Stage, t: Turn) {
        let (canvas, w, h) = (s.canvas, s.area.w, s.area.h);
        let p = s.surface();
        let left = MARGIN + 72.0;
        let frame =
            Frame { voice: Voice::Console, w: w - left - MARGIN, h: 78.0, align: Align::Left, even: false };
        let how = Voice::Console.lettering(s.mix.face, &s.design.font);
        let foot = h - GRID * 6.0;
        canvas.clipped(Rect::new(0.0, GRID * 2.0, w, foot - GRID * 2.0), || {
            let mut y = foot - GRID;
            for by in 0..8 {
                let Some(at) = t.at.checked_sub(by) else { break };
                let Some(set) = self.set(s, at, 0, frame) else { break };
                y -= set.h * if by == 0 && t.at > 0 { glide(t.come) } else { 1.0 };
                if y + set.h < 0.0 {
                    break;
                }
                let start = s.lyrics.lines[at].start.max(0.0) as u64;
                let time = format!("{:02}:{:02}", start / 60, start % 60);
                if let Some(time) = canvas.try_make(|| s.res.wrapped(&time, 200.0, Align::Left, &how, 1.5)) {
                    canvas.block(&time, MARGIN, y, if by == 0 { p.accent } else { p.faint });
                }
                if by == 0 {
                    s.print(&set, at, left, y, &p.fade(t.come));
                } else {
                    canvas.block(&set.block, left, y, p.soft);
                }
            }
        });
        // One status row: what plays, and where it is.
        canvas.fill(Rect::new(MARGIN, foot, w - MARGIN * 2.0, 1.0), 0.0, p.faint);
        let (title, artist) = s.names();
        let row = Rect::new(MARGIN, foot + 14.0, w - MARGIN * 2.0 - 90.0, 20.0);
        s.note(row, &format!("{title} · {artist}"), p.soft, Align::Left);
        let count = Rect::new(w - MARGIN - 90.0, foot + 14.0, 90.0, 20.0);
        s.note(count, &format!("{} / {}", t.at + 1, s.lyrics.lines.len()), p.soft, Align::Right);
    }
}

impl Palette {
    /// Between quiet (0) and full (1) ink.
    fn dim(&self, light: f32) -> Self {
        let strong = 0.62 + 0.38 * light;
        Self { ink: self.ink.fade(strong), ..*self }
    }
}

impl Set {
    fn new(s: &Stage, line: &Line, frame: Frame) -> Result<Self> {
        let text = line.text();
        let spec = frame.voice.spec();
        let leading = leading(&text, spec.leading * s.mix.room.factor());
        let mut how = frame.voice.lettering(s.mix.face, &s.design.font);
        let longest = line.words.iter().map(|w| w.text.trim()).max_by_key(|w| w.chars().count());
        let longest = longest.unwrap_or_default();
        let (mut block, word) = loop {
            let block = s.res.wrapped(&text, frame.w, frame.align, &how, leading)?;
            let word = s.res.letters(longest, &how)?.width;
            if (block.height <= frame.h && word <= frame.w) || how.size < 12.0 {
                break (block, word.min(frame.w));
            }
            how.size *= 0.93;
            // Large type is set tighter than small type.
            how.spacing *= 0.93;
        };
        let mut w = frame.w;
        if frame.even {
            // As narrow as it can be without another row.
            let (mut least, tall) = (word.max(frame.w * 0.2), block.height);
            for _ in 0..7 {
                let middle = (least + w) / 2.0;
                let tried = s.res.wrapped(&text, middle, frame.align, &how, leading)?;
                if tried.height <= tall + 0.5 {
                    (w, block) = (middle, tried);
                } else {
                    least = middle;
                }
            }
        }
        let mut spots = Vec::with_capacity(line.words.len());
        let mut at = 0;
        for word in &line.words {
            let length = word.text.trim_end().encode_utf16().count() as u32;
            if length > 0 {
                spots.push(Spot { place: block.part(at, length)?, start: word.start, end: word.end });
            }
            at += word.text.encode_utf16().count() as u32;
        }
        let h = block.height;
        Ok(Self { block, spots, w, h })
    }
}

/// Scripts with signs above and below their letters need more room than Latin.
fn leading(text: &str, wanted: f32) -> f32 {
    if letters_stand_alone(text) { wanted } else { wanted.max(1.34) }
}

fn piece(block: Block, start: f64) -> Piece {
    let (w, h) = (block.width, block.height);
    Piece { block, x: 0.0, y: 0.0, w, h, start, turn: 0.0 }
}

/// Rows that are all equally wide, like on a poster, in as many rows as fill the area best.
fn poster(s: &Stage, line: &Line) -> Result<Vec<Piece>> {
    let (w, h) = (s.area.w - MARGIN * 2.0, s.area.h - MARGIN);
    let how = Voice::Poster.lettering(s.mix.face, &s.design.font);
    let words: Vec<_> = line.words.iter().filter(|word| !word.text.trim().is_empty()).collect();
    let text = |row: &[&mochi_music::Word]| row.iter().map(|w| w.text.trim()).collect::<Vec<_>>().join(" ");
    let long = |row: &[&mochi_music::Word]| text(row).chars().count();
    let leading = leading(&line.text(), 1.02 * s.mix.room.factor());
    let mut best: Option<(f32, Vec<Vec<_>>, Vec<f32>)> = None;
    for count in 1..=words.len().clamp(1, 7) {
        // Rows of about the same length, in letters.
        let most = long(&words).div_ceil(count);
        let mut rows: Vec<Vec<&mochi_music::Word>> = Vec::new();
        for word in &words {
            let half = word.text.trim().chars().count() / 2;
            let fits = rows.last().is_some_and(|row| long(row) + 1 + half <= most);
            match rows.last_mut().filter(|_| fits) {
                Some(row) => row.push(word),
                None => rows.push(vec![word]),
            }
        }
        let mut sizes = Vec::new();
        for row in &rows {
            let wide = s.res.letters(&text(row), &how)?.width.max(1.0);
            sizes.push((how.size * w / wide).max(8.0));
        }
        // One short word must not shout down all the others.
        let least = sizes.iter().copied().fold(f32::MAX, f32::min);
        sizes.iter_mut().for_each(|size| *size = size.min(least * 1.9).min(150.0));
        let total: f32 = sizes.iter().map(|size| size * leading).sum();
        let part = (h / total).min(1.0);
        let filled = part * part * total * w;
        if best.as_ref().is_none_or(|(most, ..)| filled > *most) {
            sizes.iter_mut().for_each(|size| *size *= part);
            best = Some((filled, rows, sizes));
        }
    }
    let Some((_, rows, sizes)) = best else { return Ok(Vec::new()) };
    let mut pieces = Vec::new();
    let mut y = (s.area.h - sizes.iter().map(|size| size * leading).sum::<f32>()) / 2.0;
    for (row, size) in rows.iter().zip(sizes) {
        let how = Lettering { size, spacing: how.spacing * size / how.size, ..how };
        let whole = s.res.wrapped(&text(row), 10_000.0, Align::Left, &how, leading)?;
        let mut at = 0;
        for word in row {
            let length = word.text.trim().encode_utf16().count() as u32;
            let place = whole.part(at, length)?;
            at += length + 1;
            let block = s.res.wrapped(word.text.trim(), 10_000.0, Align::Left, &how, leading)?;
            let one = piece(block, word.start);
            pieces.push(Piece { x: MARGIN + place.x, y, w: place.w, h: whole.height, ..one });
        }
        y += whole.height;
    }
    Ok(pieces)
}

/// Words near places of their own along a soft curve, without lying on each other.
fn linked(s: &Stage, line: &Line, index: usize) -> Result<Vec<Piece>> {
    let mut how = Voice::Around.lettering(s.mix.face, &s.design.font);
    let words: Vec<_> = line.words.iter().filter(|word| !word.text.trim().is_empty()).collect();
    // A path with too many stops is a tangle, so in long lines neighbours share one.
    let words: Vec<(String, f64)> = words
        .chunks(words.len().div_ceil(MOST_STOPS).max(1))
        .map(|some| {
            let text = some.iter().map(|word| word.text.trim()).collect::<Vec<_>>().join(" ");
            (text, some[0].start)
        })
        .collect();
    let (w, h, gap) = (s.area.w, s.area.h, 20.0);
    let area = Rect::new(GRID, GRID, w - GRID * 2.0, h - GRID * 2.0);
    loop {
        let mut pieces = Vec::with_capacity(words.len());
        let mut taken: Vec<Rect> = Vec::new();
        let mut fits = true;
        for (at, (text, start)) in words.iter().enumerate() {
            let mut one = piece(s.res.letters(text, &how)?, *start);
            let along = (at as f32 + 0.5) / words.len() as f32;
            let swing = (at as f32 * 1.9 + index as f32 * 0.8).sin();
            let (x, y) = (w * along, h * (0.5 + 0.30 * swing));
            let card =
                Rect::new(x - one.w / 2.0 - gap, y - one.h / 2.0 - 6.0, one.w + gap * 2.0, one.h + 12.0);
            let place = nearest_free(card, &taken, area, 2.0);
            fits &= place.is_some();
            let (x, y) = place.unwrap_or((card.x, card.y));
            (one.x, one.y) = (x + gap, y + 6.0);
            taken.push(Rect { x, y, ..card });
            pieces.push(one);
        }
        if fits || how.size < 11.0 {
            return Ok(pieces);
        }
        how.size *= 0.9;
    }
}

/// Paper scraps in rows, each a little different.
fn scraps(s: &Stage, line: &Line, index: usize) -> Result<Vec<Piece>> {
    const FONTS: [(&str, i32); 3] =
        [("Georgia", 700), ("Segoe UI Variable Display", 900), ("Courier New", 700)];
    let (w, h) = (s.area.w, s.area.h);
    let (gap, pad) = (GRID * 4.0, GRID);
    let mut size = 42.0;
    loop {
        let mut pieces = Vec::new();
        for (at, word) in line.words.iter().filter(|word| !word.text.trim().is_empty()).enumerate() {
            let (font, weight) = FONTS[(chance(index, at) * 3.0) as usize % 3];
            let font = s.mix.face.font().unwrap_or(font);
            let size = size * (0.88 + 0.24 * chance(at, index + 3));
            let how = Lettering { font, size, weight, narrow: false, spacing: 0.0 };
            let turn = (chance(at, index + 9) - 0.5) * 0.07;
            pieces.push(Piece { turn, ..piece(s.res.letters(word.text.trim(), &how)?, word.start) });
        }
        let mut rows: Vec<(f32, f32, Vec<usize>)> = Vec::new();
        for (at, one) in pieces.iter().enumerate() {
            match rows.last_mut().filter(|row| row.0 + gap + one.w <= w - MARGIN * 2.0) {
                Some(row) => {
                    (row.0, row.1) = (row.0 + gap + one.w, row.1.max(one.h));
                    row.2.push(at);
                }
                None => rows.push((one.w, one.h, vec![at])),
            }
        }
        let height: f32 = rows.iter().map(|row| row.1 + pad).sum();
        let fits = height <= h - MARGIN && rows.iter().all(|row| row.0 <= w - MARGIN * 2.0);
        let mut y = (h - height) / 2.0;
        for (wide, tall, row) in rows {
            let mut x = (w - wide) / 2.0;
            for at in row {
                (pieces[at].x, pieces[at].y) = (x, y + (tall - pieces[at].h) / 2.0);
                x += pieces[at].w + gap;
            }
            y += tall + pad;
        }
        if fits || size < 13.0 {
            return Ok(pieces);
        }
        size *= 0.9;
    }
}

impl Stage<'_> {
    /// The slow look takes its time, but its lines are there in time as well.
    fn moves(&self) -> Moves {
        if self.mix.look == Look::Dream && !self.moves.still {
            return Moves { lead: self.moves.lead * 2.2, line: self.moves.line * 2.4, ..self.moves };
        }
        self.moves
    }

    fn runs(&self) -> bool {
        self.playing.is_some_and(Playing::runs)
    }

    /// The next picture at a certain time of the song.
    fn wait_for(&self, time: f64) -> Next {
        let speed = self.playing.map_or(1.0, |playing| playing.clock.speed()).max(0.01);
        if self.runs() { Next::After((((time - self.now) / speed) as f32).max(0.004)) } else { Next::Never }
    }

    fn names(&self) -> (&str, &str) {
        self.playing.map_or(("", ""), super::players::names)
    }

    fn note(&self, rect: Rect, text: &str, color: Color, align: Align) {
        self.canvas.text(rect, text, mochi_design::tokens::Text::Caption, color, align);
    }

    /// Draws with a soft shadow around, unless a surface lies behind.
    fn readable(&self, p: &Palette, draw: impl FnOnce()) {
        if p.shade.opacity() < 0.02 { draw() } else { self.canvas.halo(p.shade, 7.0, draw) }
    }

    /// The line that is sung. Words are only told apart if their times are known.
    fn print(&self, set: &Set, index: usize, x: f32, y: f32, p: &Palette) {
        let line = &self.lyrics.lines[index];
        if !line.timed {
            return self.canvas.block(&set.block, x, y, p.ink);
        }
        self.canvas.block(&set.block, x, y, p.ink.fade(0.42));
        for spot in &set.spots {
            let light = self.moves.light(self.now, spot.start);
            if light <= 0.0 {
                break;
            }
            // The one being sung wears the accent, and gives it back.
            let over = self.moves.light(self.now, spot.end.max(spot.start + 0.08));
            let color = p.accent.mix(p.ink, over);
            let room = Rect::new(x + spot.place.x, y + spot.place.y, spot.place.w, spot.place.h);
            self.canvas.clipped(Rect { x: room.x - 2.0, w: room.w + 4.0, ..room }, || {
                self.canvas.block(&set.block, x, y, color.fade(light));
            });
        }
    }

    /// The same with a light that runs through each word while it is sung.
    fn sweep(&self, set: &Set, index: usize, p: &Palette) {
        let line = &self.lyrics.lines[index];
        if !line.timed {
            return self.canvas.block(&set.block, 0.0, 0.0, p.ink);
        }
        self.canvas.block(&set.block, 0.0, 0.0, p.ink.fade(0.42));
        for spot in &set.spots {
            let length = (spot.end - spot.start).max(0.05);
            let done = ((self.now - spot.start) / length).clamp(0.0, 1.0) as f32;
            if done <= 0.0 {
                break;
            }
            let done = if self.moves.still { 1.0 } else { done };
            let place = spot.place;
            let part = Rect::new(place.x - 2.0, place.y, (place.w + 4.0) * done, place.h);
            self.canvas.clipped(part, || self.canvas.block(&set.block, 0.0, 0.0, p.ink));
        }
    }

    /// The line before, on its way out.
    fn gone(&self, set: &Set, x: f32, y: f32, p: &Palette, alpha: f32) {
        if alpha > 0.0 {
            self.canvas.block(&set.block, x, y, p.ink.fade(alpha));
        }
    }

    /// The artwork, or a plain plate if the player sent none.
    fn artwork(&self, rect: Rect, p: &Palette) {
        if !(self.mix.cover && self.player.draw_whole(self.canvas, rect, 4.0)) {
            self.canvas.fill(rect, 4.0, p.accent.mix(Color::rgb(60, 60, 66), 0.55));
            let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            let ink = Color::rgb(250, 249, 246).fade(0.9);
            self.canvas.icon(Icon::Music, x, y, rect.w * 0.28, ink, ink.fade(0.0), IconStyle::Line);
        }
    }

    /// The surface that some looks bring with them.
    fn surface(&self) -> Palette {
        let whole = Rect::new(0.0, 0.0, self.area.w, self.area.h);
        let clear = |palette: Palette| Palette { shade: Color::BLACK.fade(0.0), ..palette };
        match self.mix.look {
            Look::Cover => {
                let radius = 10.0;
                self.canvas.fill(whole, radius, Color::rgb(26, 26, 30));
                if self.mix.cover {
                    // Already dark enough for white text.
                    self.player.backdrop(self.canvas, whole, radius, 1.0);
                }
                self.canvas.fill(whole, radius, Color::BLACK.fade(0.16));
                clear(Palette::on_dark(self.trio))
            }
            Look::Magazine if self.design.theme.color.surface.luminance() < 0.3 => {
                self.canvas.fill(whole, 2.0, Color::rgb(24, 24, 27));
                clear(Palette::on_dark(self.trio))
            }
            Look::Typewriter | Look::Magazine => {
                let paper = if self.mix.look == Look::Magazine {
                    Color::rgb(246, 243, 236)
                } else {
                    Color::rgb(243, 237, 223)
                };
                let under = Rect { y: whole.y + 2.0, ..whole };
                self.canvas.fill(under, 2.0, Color::BLACK.fade(0.22));
                self.canvas.fill(Rect { h: whole.h - 2.0, ..whole }, 2.0, paper);
                clear(Palette::on_light(self.trio))
            }
            _ => {
                self.canvas.fill(whole, 8.0, Color::rgb(18, 19, 22).fade(0.96));
                self.canvas.outline(whole.inset(0.5), 8.0, 1.0, Color::WHITE.fade(0.08));
                clear(Palette::on_dark(self.trio))
            }
        }
    }

    /// Draws what lies behind the words, and says which colours can be read there.
    fn ground(&self, soft: &mut Option<(f32, f32, Picture)>) -> Palette {
        let canvas = self.canvas;
        let whole = Rect::new(0.0, 0.0, self.area.w, self.area.h);
        match self.mix.ground {
            Ground::Bare | Ground::Own => {
                // White with a shadow, unless the wallpaper is very light.
                let design = Effect::Clear.design(self.design, self.behind, whole);
                Palette::on_picture(self.trio, design.theme.color.text.luminance() < 0.5)
            }
            Ground::Shade => {
                if !soft.as_ref().is_some_and(|(w, h, _)| (*w, *h) == (whole.w, whole.h)) {
                    let (w, h, pixels) = shade(whole);
                    let picture = canvas.make_picture(w as u32, h as u32, &pixels);
                    *soft = picture.map(|picture| (whole.w, whole.h, picture));
                }
                if let Some((.., picture)) = soft {
                    canvas.picture(picture, whole, 0.0, 1.0);
                }
                Palette::on_dark(self.trio)
            }
            Ground::Panel => {
                let color = &self.design.theme.color;
                let panel = color.surface_raised;
                Effect::Acrylic.panel(canvas, self.behind, whole, 12.0, panel, color.text, 0.96);
                let light = color.text.luminance() < 0.5;
                let palette = if light { Palette::on_light(self.trio) } else { Palette::on_dark(self.trio) };
                Palette { shade: panel.fade(0.0), ..palette }
            }
            Ground::Cover => {
                canvas.fill(whole, 10.0, Color::rgb(26, 26, 30));
                self.player.backdrop(canvas, whole, 10.0, 1.0);
                Palette { shade: Color::BLACK.fade(0.0), ..Palette::on_dark(self.trio) }
            }
        }
    }

    /// A break: a thin rule fills up until the next line, whose time is known.
    fn pause(&self, done: f32) {
        let p = Palette::on_dark(self.trio);
        let rule = Rect::new(self.area.w / 2.0 - 44.0, self.area.h / 2.0 - 1.0, 88.0, 2.0);
        let draw = || {
            self.canvas.fill(rule, 1.0, p.faint);
            self.canvas.fill(Rect { w: rule.w * done, ..rule }, 1.0, p.ink.fade(0.9));
        };
        if self.mix.look.covers() { draw() } else { self.canvas.halo(p.shade, 5.0, draw) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shade_ends_softly_on_every_side() {
        let (w, h, pixels) = shade(Rect::new(0.0, 0.0, 860.0, 300.0));
        assert_eq!(pixels.len(), w * h * 4);
        let alpha = |x: usize, y: usize| pixels[(y * w + x) * 4 + 3];
        for (x, y) in [(0, h / 2), (w - 1, h / 2), (w / 2, 0), (w / 2, h - 1)] {
            assert_eq!(alpha(x, y), 0);
        }
        assert!(alpha(w / 2, h / 2) > 90);
        assert!((1..w).all(|x| alpha(x, h / 2).abs_diff(alpha(x - 1, h / 2)) < 12));
    }

    #[test]
    fn chance_is_even_and_always_the_same() {
        let all: Vec<f32> = (0..2000).map(|i| chance(i, i / 7)).collect();
        assert!(all.iter().all(|v| (0.0..=1.0).contains(v)));
        let mean = all.iter().sum::<f32>() / all.len() as f32;
        assert!((mean - 0.5).abs() < 0.04, "{mean}");
        assert_eq!(chance(3, 9), chance(3, 9));
    }

    #[test]
    fn compositions_stand_on_the_grid() {
        for look in Look::ALL {
            let (w, h) = look.size();
            assert_eq!((w % GRID, h % GRID), (0.0, 0.0), "{look:?}");
        }
    }
}
