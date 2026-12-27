//! Twenty ways to show the words of a song.
//!
//! Each look has its own way to set the words and its own way to move them; they
//! share only the timing. Everything is a function of the song's position, so a
//! jump in the song needs nothing special.

use std::rc::Rc;
use std::sync::Arc;

use mochi_design::Color;
use mochi_design::prefs::{DEFAULT_FONT, Design};
use mochi_design::shape::{Path, Shape};
use mochi_music::motion::letters_stand_alone;
use mochi_music::{Line, Lyrics};
use mochi_paint::{Align, Block, Canvas, Lettering, Picture, Rect, Resources};
use windows::core::Result;

use super::{Face, Ground, Look, Mix};
use crate::backdrop::Behind;
use crate::colors::{Trio, stops};
use crate::effects::Effect;
use crate::layout::nearest_free;
use crate::player::Next;

pub struct Stage<'a> {
    pub canvas: &'a Canvas<'a>,
    pub res: &'a Resources,
    pub design: &'a Design,
    pub behind: Option<&'a Behind<'a>>,
    pub area: Rect,
    pub lyrics: &'a Arc<Lyrics>,
    pub mix: &'a Mix,
    pub trio: Trio,
    /// Where the song is, in seconds.
    pub now: f64,
    /// For movement that is not tied to the song.
    pub time: f32,
    pub playing: bool,
    /// Nothing may move, only change.
    pub still: bool,
    /// How much detail, around 1.
    pub detail: f32,
}

impl Look {
    /// The room it needs, in DIPs.
    pub const fn size(self) -> (f32, f32) {
        match self {
            Self::Cinema => (880.0, 220.0),
            Self::Kinetic => (560.0, 330.0),
            Self::Floating => (820.0, 220.0),
            Self::Nerves => (860.0, 280.0),
            Self::Orbit => (640.0, 340.0),
            Self::Poetry => (560.0, 300.0),
            Self::Waves => (900.0, 220.0),
            Self::Dust => (820.0, 210.0),
            Self::Hologram => (780.0, 250.0),
            Self::Rain => (780.0, 250.0),
            Self::Tunnel => (720.0, 380.0),
            Self::Stars => (860.0, 300.0),
            Self::Typewriter => (620.0, 270.0),
            Self::Spotlight => (860.0, 270.0),
            Self::Collage => (720.0, 290.0),
            Self::Karaoke => (860.0, 170.0),
            Self::Column => (330.0, 460.0),
            Self::Liquid => (840.0, 220.0),
            Self::Terminal => (640.0, 280.0),
            Self::Dream => (900.0, 260.0),
        }
    }

    /// What suits it, unless the person chose something else.
    pub const fn ground(self) -> Ground {
        match self {
            Self::Kinetic
            | Self::Floating
            | Self::Poetry
            | Self::Waves
            | Self::Typewriter
            | Self::Collage
            | Self::Column
            | Self::Terminal
            | Self::Liquid => Ground::Bare,
            _ => Ground::Shade,
        }
    }

    /// Font, size, weight and room between letters.
    const fn letters(self) -> (&'static str, f32, i32, f32) {
        match self {
            Self::Cinema => (DEFAULT_FONT, 42.0, 600, 0.0),
            Self::Kinetic => ("Bahnschrift", 60.0, 700, 0.0),
            Self::Floating => (DEFAULT_FONT, 38.0, 500, 0.0),
            Self::Nerves => (DEFAULT_FONT, 24.0, 600, 0.0),
            Self::Orbit => (DEFAULT_FONT, 34.0, 700, 0.0),
            Self::Poetry => ("Georgia", 27.0, 400, 0.0),
            Self::Waves => (DEFAULT_FONT, 44.0, 700, 0.0),
            Self::Dust => (DEFAULT_FONT, 44.0, 700, 0.5),
            Self::Hologram => ("Bahnschrift", 44.0, 400, 2.5),
            Self::Rain => (DEFAULT_FONT, 42.0, 350, 0.0),
            Self::Tunnel => (DEFAULT_FONT, 46.0, 800, 0.0),
            Self::Stars => (DEFAULT_FONT, 22.0, 400, 2.0),
            Self::Typewriter => ("Courier New", 25.0, 700, 0.0),
            Self::Spotlight => ("Georgia", 46.0, 700, 0.0),
            Self::Collage => ("Georgia", 38.0, 700, 0.0),
            Self::Karaoke => (DEFAULT_FONT, 42.0, 800, 0.0),
            Self::Column => (DEFAULT_FONT, 46.0, 800, 0.0),
            Self::Liquid => (DEFAULT_FONT, 62.0, 900, 0.0),
            Self::Terminal => ("Consolas", 17.0, 400, 0.0),
            Self::Dream => (DEFAULT_FONT, 46.0, 300, 3.0),
        }
    }

    /// Whether letters move on their own.
    const fn spells(self) -> bool {
        matches!(self, Self::Waves | Self::Dust | Self::Typewriter | Self::Dream)
    }
}

/// The width of the picture of the soft shade. It is stretched, so it can be small.
const SHADE_WIDTH: usize = 160;

/// Dark in the middle and nothing at the edges, with no step in between.
fn shade(area: Rect) -> (usize, usize, Vec<u8>) {
    let height = ((SHADE_WIDTH as f32 * area.h / area.w) as usize).clamp(8, 2 * SHADE_WIDTH);
    let soft = height.min(SHADE_WIDTH) as f32 * 0.46;
    let rises = |at: usize, all: usize| {
        let edge = at.min(all - 1 - at) as f32;
        let t = (edge / soft).min(1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let mut pixels = Vec::with_capacity(SHADE_WIDTH * height * 4);
    for y in 0..height {
        for x in 0..SHADE_WIDTH {
            let strength = rises(x, SHADE_WIDTH) * rises(y, height);
            pixels.extend([0, 0, 0, (strength * 255.0 * 0.62).round() as u8]);
        }
    }
    (SHADE_WIDTH, height, pixels)
}

/// A word or a letter, laid out once and then only moved.
struct Piece {
    block: Block,
    /// Top left, on a canvas that starts at the area.
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    start: f64,
    end: f64,
    /// In radians.
    turn: f32,
}

impl Piece {
    fn middle(&self) -> (f32, f32) {
        (self.x + self.w / 2.0, self.y + self.h * 0.54)
    }
}

struct Set {
    pieces: Vec<Piece>,
    /// Of the letters.
    size: f32,
    height: f32,
}

#[derive(PartialEq)]
struct Key {
    look: Look,
    face: Face,
    room: super::Room,
    font: String,
    area: (u32, u32),
}

/// So many lines are kept laid out.
const KEPT: usize = 9;

#[derive(Default)]
pub struct Words {
    of: Option<(Key, Arc<Lyrics>)>,
    sets: Vec<(usize, Rc<Set>)>,
    /// The soft shade behind the words, for an area of this size.
    shade: Option<(f32, f32, Picture)>,
}

/// Always the same number from 0 to 1 for the same numbers.
pub fn chance(a: usize, b: usize) -> f32 {
    let mut x = (a as u32).wrapping_mul(0x9E37_79B9) ^ (b as u32).wrapping_mul(0x85EB_CA6B) ^ 0x5bd1;
    x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ (x >> 12)).wrapping_mul(0x297A_2D39);
    (x ^ (x >> 15)) as f32 / u32::MAX as f32
}

fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// A little too far, and back.
fn spring(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0) - 1.0;
    1.0 + 2.7 * t * t * t + 1.7 * t * t
}

fn between(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The colours of what is written on the ground.
#[derive(Clone, Copy)]
struct Inks {
    text: Color,
    /// Not sung yet.
    quiet: Color,
    /// Around the letters, so that they can be read on anything.
    shade: Color,
    trio: Trio,
}

impl Words {
    /// The graphics device is gone, or nothing is shown any more.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    fn set(&mut self, s: &Stage, index: usize) -> Option<Rc<Set>> {
        let line = s.lyrics.lines.get(index)?;
        if let Some((_, set)) = self.sets.iter().find(|(known, _)| *known == index) {
            return Some(set.clone());
        }
        let set = Rc::new(s.canvas.try_make(|| Set::new(s, line, index))?);
        if self.sets.len() >= KEPT {
            let far = |at: usize| self.sets[at].0.abs_diff(index);
            if let Some(farthest) = (0..self.sets.len()).max_by_key(|at| far(*at)) {
                self.sets.swap_remove(farthest);
            }
        }
        self.sets.push((index, set.clone()));
        Some(set)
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
            self.sets.clear();
            self.of = Some((key, s.lyrics.clone()));
        }
        let at = s.lyrics.line_at(s.now);
        let pause = s.lyrics.break_at(s.now);
        // Nothing is said about nothing: before the first line the desktop stays free.
        let quiet = at.is_none() && pause.is_none_or(|done| done < 0.02);
        if !quiet {
            let inks = s.ground(&mut self.shade);
            let Stage { canvas, area, .. } = *s;
            canvas.placed(area.x, area.y, 1.0, || {
                if let Some(done) = pause {
                    s.wait(&inks, done);
                } else if let Some(index) = at {
                    self.look(s, &inks, index);
                }
            });
        }
        if !s.playing {
            return Next::Never;
        }
        let ahead = |from: f64| (from > s.now + 0.001).then_some(from);
        let words = at.map(|index| &s.lyrics.lines[index]);
        let words = words.into_iter().flat_map(|l| {
            l.words.iter().map(|w| w.start).chain([l.leave() - LEAVING, l.leave()]).filter_map(ahead)
        });
        let lines = s.lyrics.lines.iter().map(|l| l.start - 0.5).find_map(ahead);
        let soon = words.chain(lines).fold(f64::INFINITY, f64::min);
        if !s.still && !quiet {
            Next::Frame
        } else if soon.is_finite() {
            Next::After(((soon - s.now) as f32).max(0.03))
        } else {
            Next::Never
        }
    }

    fn look(&mut self, s: &Stage, inks: &Inks, index: usize) {
        let Some(set) = self.set(s, index) else { return };
        let line = &s.lyrics.lines[index];
        let before = |words: &mut Self, by: usize| index.checked_sub(by).and_then(|i| words.set(s, i));
        let plain = |draw: &dyn Fn()| s.canvas.halo(inks.shade, 5.0, draw);
        match s.mix.look {
            Look::Cinema => {
                let (last, next) = (before(self, 1), self.set(s, index + 1));
                plain(&|| s.cinema(inks, line, &set, last.as_deref(), next.as_deref()));
            }
            Look::Kinetic => plain(&|| s.kinetic(inks, line, &set)),
            Look::Floating => plain(&|| s.floating(inks, line, &set)),
            Look::Nerves => s.nerves(inks, line, &set),
            Look::Orbit => s.orbit(inks, line, &set),
            Look::Poetry => {
                let first = index.saturating_sub(1);
                let sets: Vec<_> = (first..index + 3).filter_map(|i| Some((i, self.set(s, i)?))).collect();
                plain(&|| s.poetry(inks, index, &sets));
            }
            Look::Waves => plain(&|| s.waves(inks, line, &set)),
            Look::Dust => s.dust(inks, line, &set),
            Look::Hologram => s.hologram(inks, line, &set),
            Look::Rain => s.rain(line, &set),
            Look::Tunnel => {
                let first = index.saturating_sub(1);
                let sets: Vec<_> = (first..index + 3).filter_map(|i| Some((i, self.set(s, i)?))).collect();
                s.tunnel(inks, index, &sets);
            }
            Look::Stars => s.stars(inks, index, line, &set),
            Look::Typewriter => {
                let sets: Vec<_> =
                    (0..3).filter_map(|by| Some((index - by.min(index), before(self, by)?))).collect();
                s.typewriter(line, &sets);
            }
            Look::Spotlight => s.spotlight(inks, line, &set),
            Look::Collage => s.collage(inks, line, &set),
            Look::Karaoke => {
                let next = self.set(s, index + 1);
                s.karaoke(inks, index, &set, next.as_deref());
            }
            Look::Column => plain(&|| s.column(inks, line, &set)),
            Look::Liquid => plain(&|| s.liquid(inks, line, &set)),
            Look::Terminal => {
                let sets: Vec<_> =
                    (0..6).filter_map(|by| Some((index.checked_sub(by)?, before(self, by)?))).collect();
                s.terminal(inks, line, &sets);
            }
            Look::Dream => s.dream(inks, line, &set),
        }
    }
}

/// Seconds in which a line goes away.
const LEAVING: f64 = 0.35;

impl Set {
    fn new(s: &Stage, line: &Line, index: usize) -> Result<Self> {
        let (font, size, weight, spacing) = s.mix.look.letters();
        let font = s.mix.face.font().unwrap_or(font);
        let font = if font == DEFAULT_FONT { s.design.font.as_str() } else { font };
        let how = Lettering { font, size, weight, narrow: false, spacing };
        let (w, h) = (s.area.w, s.area.h);
        let (inner, half) = (w - 48.0, h - 36.0);
        let count = line.words.len().max(1) as f32;
        match s.mix.look {
            Look::Kinetic => Self::poster(s, line, &how, (w, h)),
            Look::Orbit => Self::loose(s, line, &how, 190.0),
            Look::Column => Self::loose(s, line, &how, w - 20.0),
            Look::Nerves => Self::strewn(s, line, &how, (w, h), 18.0, |i, w, h| {
                let i = i as f32;
                (w * (i + 0.5) / count, h * (0.5 + 0.33 * (i * 2.2 + index as f32).sin()))
            }),
            Look::Stars => Self::strewn(s, line, &how, (w, h - 24.0), 20.0, |i, w, h| {
                (w * (i as f32 + 0.5) / count, h * (0.14 + 0.72 * chance(index, i)))
            }),
            Look::Collage => Self::scraps(s, line, &how, (w, h), index),
            Look::Cinema => Self::lines(s, line, &how, inner, h * 0.5, Align::Center),
            Look::Tunnel => Self::lines(s, line, &how, inner, h * 0.36, Align::Center),
            Look::Karaoke => Self::lines(s, line, &how, inner, h * 0.44, Align::Left),
            Look::Poetry => Self::lines(s, line, &how, w - 40.0, h * 0.34, Align::Left),
            Look::Typewriter => Self::lines(s, line, &how, w - 110.0, h * 0.36, Align::Left),
            Look::Terminal => Self::lines(s, line, &how, w - 130.0, 72.0, Align::Left),
            _ => Self::lines(s, line, &how, inner, half, Align::Center),
        }
    }

    /// Wrapped lines, as large as they fit.
    fn lines(s: &Stage, line: &Line, how: &Lettering, w: f32, h: f32, align: Align) -> Result<Self> {
        let text = line.text();
        let leading = 1.28 * s.mix.room.factor();
        let longest = line.words.iter().map(|w| w.text.trim()).max_by_key(|w| w.chars().count());
        let mut how = *how;
        let whole = loop {
            let whole = s.res.wrapped(&text, w, align, &how, leading)?;
            let word = s.res.letters(longest.unwrap_or_default(), &how)?.width;
            if (whole.height <= h && word <= w) || how.size < 13.0 {
                break whole;
            }
            how.size *= 0.92;
        };
        let spell = s.mix.look.spells() && letters_stand_alone(&text);
        let mut pieces = Vec::new();
        let mut at = 0;
        let mut add = |text: &str, start, end, at: u32| -> Result<()> {
            if !text.trim().is_empty() {
                let length = text.trim_end().encode_utf16().count() as u32;
                let place = whole.part(at, length)?;
                let block = s.res.wrapped(text.trim_end(), 10_000.0, Align::Left, &how, leading)?;
                let Rect { x, y, w, h } = place;
                pieces.push(Piece { block, x, y, w, h, start, end, turn: 0.0 });
            }
            Ok(())
        };
        for word in &line.words {
            if spell {
                let each = (word.end - word.start) / word.text.chars().count().max(1) as f64;
                for (number, letter) in word.text.chars().enumerate() {
                    let start = word.start + each * number as f64;
                    add(letter.encode_utf8(&mut [0; 4]), start, start + each, at)?;
                    at += letter.len_utf16() as u32;
                }
            } else {
                add(&word.text, word.start, word.end, at)?;
                at += word.text.encode_utf16().count() as u32;
            }
        }
        Ok(Self { pieces, size: how.size, height: whole.height })
    }

    /// Words without a place.
    fn loose(s: &Stage, line: &Line, how: &Lettering, widest: f32) -> Result<Self> {
        let mut pieces = Vec::new();
        for word in line.words.iter().filter(|word| !word.text.trim().is_empty()) {
            let mut how = *how;
            let mut block = s.res.letters(word.text.trim(), &how)?;
            if block.width > widest {
                how.size *= widest / block.width;
                block = s.res.letters(word.text.trim(), &how)?;
            }
            let (w, h) = (block.width, block.height);
            let (start, end) = (word.start, word.end);
            pieces.push(Piece { block, x: 0.0, y: 0.0, w, h, start, end, turn: 0.0 });
        }
        Ok(Self { pieces, size: how.size, height: 0.0 })
    }

    /// Words near places of their own, without lying on each other.
    fn strewn(
        s: &Stage,
        line: &Line,
        how: &Lettering,
        (w, h): (f32, f32),
        gap: f32,
        wish: impl Fn(usize, f32, f32) -> (f32, f32),
    ) -> Result<Self> {
        let mut how = *how;
        loop {
            let mut set = Self::loose(s, line, &how, w * 0.6)?;
            let mut taken: Vec<Rect> = Vec::new();
            let area = Rect::new(8.0, 8.0, w - 16.0, h - 16.0);
            let mut fits = true;
            for (index, piece) in set.pieces.iter_mut().enumerate() {
                let (x, y) = wish(index, w, h);
                let card =
                    Rect::new(x - piece.w / 2.0 - gap, y - piece.h / 2.0, piece.w + gap * 2.0, piece.h);
                let place = nearest_free(card, &taken, area, 2.0);
                fits &= place.is_some();
                let (x, y) = place.unwrap_or((card.x, card.y));
                (piece.x, piece.y) = (x + gap, y);
                taken.push(Rect { x, y, ..card });
            }
            if fits || how.size < 12.0 {
                return Ok(set);
            }
            how.size *= 0.9;
        }
    }

    /// Rows that all are as wide as the area, like on a poster.
    fn poster(s: &Stage, line: &Line, how: &Lettering, (w, h): (f32, f32)) -> Result<Self> {
        let words: Vec<_> = line.words.iter().filter(|word| !word.text.trim().is_empty()).collect();
        let mut rows: Vec<Vec<_>> = Vec::new();
        for word in words {
            let long =
                |row: &Vec<&mochi_music::Word>| row.iter().map(|w| w.text.chars().count()).sum::<usize>();
            match rows.last_mut().filter(|row| long(row) + word.text.chars().count() <= 12) {
                Some(row) => row.push(word),
                None => rows.push(vec![word]),
            }
        }
        let text =
            |row: &[&mochi_music::Word]| row.iter().map(|w| w.text.trim()).collect::<Vec<_>>().join(" ");
        let mut sizes = Vec::new();
        for row in &rows {
            let wide = s.res.letters(&text(row), how)?.width.max(1.0);
            sizes.push((how.size * w / wide).clamp(24.0, 104.0));
        }
        let leading = 0.98 * s.mix.room.factor();
        let total: f32 = sizes.iter().map(|size| size * leading).sum();
        let part = (h / total).min(1.0);
        let mut set = Self { pieces: Vec::new(), size: how.size, height: total * part };
        let mut y = (h - set.height) / 2.0;
        for (row, size) in rows.iter().zip(sizes) {
            let how = Lettering { size: size * part, ..*how };
            let whole = s.res.wrapped(&text(row), 10_000.0, Align::Left, &how, leading)?;
            let left = (w - whole.width) / 2.0;
            let mut at = 0;
            for word in row {
                let length = word.text.trim().encode_utf16().count() as u32;
                let place = whole.part(at, length)?;
                at += length + 1;
                let block = s.res.wrapped(word.text.trim(), 10_000.0, Align::Left, &how, leading)?;
                let (x, w, h) = (left + place.x, place.w, whole.height);
                set.pieces.push(Piece { block, x, y, w, h, start: word.start, end: word.end, turn: 0.0 });
            }
            y += whole.height;
        }
        Ok(set)
    }

    /// Paper scraps in rows, each a little different.
    fn scraps(s: &Stage, line: &Line, how: &Lettering, (w, h): (f32, f32), index: usize) -> Result<Self> {
        const FONTS: [&str; 5] = ["Georgia", "Arial Black", "Courier New", "Bahnschrift", "Impact"];
        let (gap, pad) = (30.0, 6.0);
        let mut size = how.size;
        loop {
            let mut pieces = Vec::new();
            for (i, word) in line.words.iter().filter(|word| !word.text.trim().is_empty()).enumerate() {
                let pick = (chance(index, i) * FONTS.len() as f32) as usize % FONTS.len();
                let font = if s.mix.face == Face::Own { FONTS[pick] } else { how.font };
                let size = size * (0.82 + 0.36 * chance(i, index + 3));
                let block = s.res.letters(word.text.trim(), &Lettering { font, size, ..*how })?;
                let (w, h) = (block.width, block.height);
                let turn = (chance(i, index + 9) - 0.5) * 0.14;
                pieces.push(Piece { block, x: 0.0, y: 0.0, w, h, start: word.start, end: word.end, turn });
            }
            let mut rows: Vec<(f32, f32, Vec<&mut Piece>)> = Vec::new();
            for piece in &mut pieces {
                match rows.last_mut().filter(|row| row.0 + gap + piece.w <= w - 40.0) {
                    Some(row) => {
                        (row.0, row.1) = (row.0 + gap + piece.w, row.1.max(piece.h));
                        row.2.push(piece);
                    }
                    None => rows.push((piece.w, piece.h, vec![piece])),
                }
            }
            let height: f32 = rows.iter().map(|row| row.1 + pad * 2.0).sum();
            let wide = rows.iter().map(|row| row.0).fold(0.0, f32::max);
            let fits = height <= h - 20.0 && wide <= w - 30.0;
            let mut y = (h - height) / 2.0;
            for (row_w, row_h, row) in rows {
                let mut x = (w - row_w) / 2.0;
                for piece in row {
                    (piece.x, piece.y) = (x, y + pad + (row_h - piece.h) / 2.0);
                    x += piece.w + gap;
                }
                y += row_h + pad * 2.0;
            }
            if fits || size < 13.0 {
                return Ok(Self { pieces, size, height });
            }
            size *= 0.9;
        }
    }
}

impl Stage<'_> {
    /// How far something has come that starts at `start` and takes `length` seconds.
    fn rise(&self, start: f64, length: f64) -> f32 {
        if self.still {
            return f32::from(u8::from(self.now >= start));
        }
        ease(((self.now - start) / length) as f32)
    }

    /// 1, and towards 0 while the line leaves.
    fn stays(&self, line: &Line) -> f32 {
        if self.still { 1.0 } else { ((line.leave() - self.now) / LEAVING).clamp(0.0, 1.0) as f32 }
    }

    fn sung(&self, piece: &Piece) -> f32 {
        if self.still {
            return f32::from(u8::from(self.now >= piece.start));
        }
        ((self.now - piece.start) / (piece.end - piece.start).max(0.05)).clamp(0.0, 1.0) as f32
    }

    /// Being sung right now.
    fn is_on(&self, piece: &Piece) -> bool {
        self.now >= piece.start && self.now < piece.end
    }

    /// The word that is sung, with how far it is: 2.5 is half-way through the third.
    fn along(&self, pieces: &[Piece]) -> f32 {
        let Some(at) = pieces.iter().rposition(|p| self.now >= p.start) else { return 0.0 };
        let next = pieces.get(at + 1).map_or(pieces[at].end, |p| p.start);
        // It rests on a word and moves on shortly before the next.
        let move_on = (next - 0.28).max(pieces[at].start);
        let part = if at + 1 < pieces.len() { self.rise(move_on, 0.28) } else { 0.0 };
        at as f32 + if self.still { 0.0 } else { part }
    }

    fn write(&self, piece: &Piece, color: Color) {
        self.canvas.block(&piece.block, piece.x, piece.y, color);
    }

    /// Draws what lies behind the words, and says which colours can be read there.
    fn ground(&self, soft: &mut Option<(f32, f32, Picture)>) -> Inks {
        let (canvas, area) = (self.canvas, self.area);
        let own = self.mix.ground == Ground::Own;
        let ground = if own { self.mix.look.ground() } else { self.mix.ground };
        let on_dark = Inks {
            text: Color::WHITE,
            quiet: Color::WHITE.fade(0.46),
            shade: Color::BLACK.fade(0.75),
            trio: self.trio,
        };
        match ground {
            Ground::Bare | Ground::Own => {
                // White with a shadow, unless the wallpaper is very light.
                let design = Effect::Clear.design(self.design, self.behind, area);
                let text = design.theme.color.text;
                if text.luminance() > 0.5 {
                    return on_dark;
                }
                let trio = self.trio.map(|c| c.readable_on(&[Color::WHITE], 4.5));
                Inks { text, quiet: text.fade(0.5), shade: Color::WHITE.fade(0.8), trio }
            }
            Ground::Shade => {
                if !soft.as_ref().is_some_and(|(w, h, _)| (*w, *h) == (area.w, area.h)) {
                    let (w, h, pixels) = shade(area);
                    let picture = canvas.make_picture(w as u32, h as u32, &pixels);
                    *soft = picture.map(|picture| (area.w, area.h, picture));
                }
                if let Some((.., picture)) = soft {
                    canvas.picture(picture, area, 0.0, 1.0);
                }
                on_dark
            }
            Ground::Panel => {
                let color = &self.design.theme.color;
                let (panel, text) = (color.surface_raised, color.text);
                Effect::Acrylic.panel(canvas, self.behind, area, 26.0, panel, text, 0.96);
                let trio = self.trio.map(|c| c.readable_on(&[panel], 4.5));
                Inks { text, quiet: text.fade(0.5), shade: panel.fade(0.0), trio }
            }
            Ground::Cover => {
                let colors = self.trio.map(|c| c.mix(Color::BLACK, 0.68));
                let stops = [(0.0, colors[0]), (0.55, colors[1]), (1.0, colors[2])];
                canvas.gradient(area, 26.0, &stops, (area.x, area.y), (area.right(), area.bottom()));
                canvas.outline(area, 26.0, 1.0, Color::WHITE.fade(0.14));
                on_dark
            }
        }
    }

    /// Three dots fill up, so it is clear when singing starts again.
    fn wait(&self, inks: &Inks, done: f32) {
        self.canvas.halo(inks.shade, 4.0, || {
            for dot in 0..3u8 {
                let filled = (done * 3.0 - f32::from(dot)).clamp(0.0, 1.0);
                let x = self.area.w / 2.0 + (f32::from(dot) - 1.0) * 26.0;
                let color = inks.quiet.mix(inks.trio[0], filled);
                self.canvas.circle(x, self.area.h / 2.0, 5.0 + 2.0 * filled, color);
            }
        });
    }

    /// The line before goes up, the next one waits below, like subtitles of a film.
    fn cinema(&self, inks: &Inks, line: &Line, set: &Set, last: Option<&Set>, next: Option<&Set>) {
        let (canvas, w, h) = (self.canvas, self.area.w, self.area.h);
        let come = self.rise(line.start, 0.55);
        let top = |set: &Set| (h * 0.46) - set.height / 2.0;
        let small = |set: &Set, y: f32, alpha: f32| {
            canvas.posed(w / 2.0, y, 0.56, (0.0, 0.0), || {
                canvas.placed(24.0, y - set.height / 2.0, 1.0, || {
                    set.pieces.iter().for_each(|p| self.write(p, inks.text.fade(alpha)));
                });
            });
        };
        if let Some(last) = last {
            small(last, between(h * 0.24, h * 0.06, come), 0.5 * (1.0 - come));
        }
        if let Some(next) = next {
            small(next, h * 0.88, 0.42 * come);
        }
        let since = if self.still { 0.0 } else { (self.now - line.start) as f32 };
        let (scale, alpha) = (0.95 + 0.05 * come + 0.004 * since.min(9.0), come * self.stays(line));
        canvas.posed(w / 2.0, h * 0.46, scale, (0.0, 14.0 * (1.0 - come)), || {
            canvas.placed(24.0, top(set), 1.0, || {
                for piece in &set.pieces {
                    let lit = self.rise(piece.start, 0.25);
                    let on = if self.is_on(piece) { 0.75 } else { 0.0 };
                    let color = inks.quiet.mix(inks.text, lit).mix(inks.trio[0], on * lit);
                    self.write(piece, color.fade(alpha));
                }
            });
        });
    }

    /// A poster that is built word by word, each one slammed on it.
    fn kinetic(&self, inks: &Inks, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let last = set.pieces.iter().rposition(|p| self.now >= p.start);
        let hit = last.map_or(1.0, |i| self.rise(set.pieces[i].start, 0.2));
        let shake = (1.0 - hit) * 5.0 * if last.is_some_and(|i| i % 2 == 0) { 1.0 } else { -1.0 };
        canvas.placed(shake, 0.0, 1.0, || {
            for (index, piece) in set.pieces.iter().enumerate() {
                if self.now < piece.start {
                    continue;
                }
                let t = self.rise(piece.start, 0.2);
                let color = if Some(index) == last { inks.trio[index % 3] } else { inks.text };
                let (x, y) = piece.middle();
                let turn = (1.0 - t) * if index % 2 == 0 { -0.12 } else { 0.12 };
                canvas.turned(x, y, turn, || {
                    canvas.posed(x, y, 1.55 - 0.55 * t, (0.0, 0.0), || {
                        self.write(piece, color.fade(t * self.stays(line)));
                    });
                });
            }
        });
    }

    /// Every word drifts like a balloon on its string.
    fn floating(&self, inks: &Inks, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let left = 24.0;
        let top = (self.area.h - set.height) / 2.0;
        for (index, piece) in set.pieces.iter().enumerate() {
            let i = index as f32;
            let come = self.rise(line.start + 0.05 * f64::from(i), 0.7);
            let lit = self.rise(piece.start, 0.3);
            let bob = ((self.time * 0.95 + i * 1.7).sin() * 7.0, (self.time * 0.6 + i * 2.3).cos() * 5.0);
            let away = (1.0 - self.stays(line)) * -34.0;
            let (x, y) = piece.middle();
            let (x, y) = (x + left, y + top);
            canvas.placed(bob.1, bob.0 + (1.0 - come) * 46.0 + away, 1.0, || {
                canvas.turned(x, y, (self.time * 0.5 + i * 2.0).sin() * 0.045, || {
                    canvas.posed(x, y, 0.94 + 0.1 * lit, (0.0, 0.0), || {
                        canvas.placed(left, top, 1.0, || {
                            let on = if self.is_on(piece) { 0.7 } else { 0.0 };
                            let color = inks.quiet.mix(inks.text, lit).mix(inks.trio[index % 3], on);
                            self.write(piece, color.fade(come * self.stays(line)));
                        });
                    });
                });
            });
        }
    }

    /// Words are cells; a spark runs from one to the next.
    fn nerves(&self, inks: &Inks, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let alpha = self.rise(line.start, 0.4) * self.stays(line);
        let (w, h) = (self.area.w, self.area.h);
        // Cells without a word, linked to the nearest ones.
        for i in 0..(22.0 * self.detail) as usize {
            let drift = (self.time * 0.35 + i as f32 * 1.3).sin() * 7.0;
            let (x, y) = (w * (0.04 + 0.92 * chance(i, 1)), h * (0.08 + 0.84 * chance(i, 2)) + drift);
            let near = |p: &&Piece| (p.middle().0 - x).hypot(p.middle().1 - y);
            if let Some(piece) = set.pieces.iter().min_by(|a, b| near(a).total_cmp(&near(b))) {
                let lit = self.rise(piece.start, 0.3);
                canvas.line((x, y), piece.middle(), 1.0, inks.trio[2].fade(alpha * (0.10 + 0.22 * lit)));
                canvas.circle(x, y, 2.0 + 1.4 * lit, inks.trio[2].fade(alpha * (0.3 + 0.5 * lit)));
            }
        }
        for pair in set.pieces.windows(2) {
            let ((ax, ay), (bx, by)) = (pair[0].middle(), pair[1].middle());
            let half = (ax + bx) / 2.0;
            let (c, d) = ((half, ay), (half, by));
            let path = Path::start(ax, ay).curve(c, d, (bx, by));
            let gone = ((self.now - pair[0].start) / (pair[1].start - pair[0].start).max(0.05)) as f32;
            let lit = if gone >= 1.0 { 0.75 } else { 0.2 };
            canvas.stroke_shape(&Shape::Path(path), 1.8, inks.trio[0].fade(alpha * lit));
            if !self.still && (0.0..1.0).contains(&gone) {
                let (t, u) = (gone, 1.0 - gone);
                let at = |a: f32, b: f32, c: f32, d: f32| {
                    u * u * u * a + 3.0 * u * u * t * b + 3.0 * u * t * t * c + t * t * t * d
                };
                let (x, y) = (at(ax, half, half, bx), at(ay, ay, by, by));
                canvas.light(x, y, 20.0, inks.trio[1].fade(0.9 * alpha));
                canvas.circle(x, y, 3.4, Color::WHITE.fade(alpha));
            }
        }
        for piece in &set.pieces {
            let lit = self.rise(piece.start, 0.25);
            let cell = Rect::new(piece.x - 13.0, piece.y - 2.0, piece.w + 26.0, piece.h + 4.0);
            let (x, y) = piece.middle();
            if self.is_on(piece) {
                canvas.light(x, y, piece.w * 0.5 + 44.0, inks.trio[0].fade(0.55 * alpha));
            }
            canvas.fill(cell, cell.h / 2.0, Color::rgb(14, 18, 32).fade(alpha * 0.86));
            canvas.outline(cell, cell.h / 2.0, 1.5, inks.trio[0].fade(alpha * (0.3 + 0.7 * lit)));
            self.write(piece, Color::WHITE.fade(alpha * (0.6 + 0.4 * lit)));
        }
    }

    /// The words stand on a turning ring, and the one that is sung comes to the front.
    fn orbit(&self, inks: &Inks, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let (cx, cy) = (self.area.w / 2.0, self.area.h * 0.47);
        let (rx, ry) = (self.area.w * 0.36, self.area.h * 0.27);
        let alpha = self.rise(line.start, 0.4) * self.stays(line);
        let pulse = if self.still { 0.0 } else { (self.time * 2.4).sin() * 0.5 + 0.5 };
        canvas.light(cx, cy, 86.0 + 8.0 * pulse, inks.trio[0].fade(0.8 * alpha));
        canvas.circle(cx, cy, 17.0 + 2.0 * pulse, inks.trio[1].mix(Color::WHITE, 0.45).fade(alpha));
        for (part, tint) in [(1.0, 0.34), (0.74, 0.16)] {
            let ring = Shape::Ellipse { c: (cx, cy).into(), rx: rx * part, ry: ry * part };
            canvas.stroke_shape(&ring, 1.4, inks.trio[2].fade(tint * alpha));
        }
        let step = std::f32::consts::TAU / set.pieces.len().max(7) as f32;
        let along = self.along(&set.pieces);
        let mut order: Vec<(f32, &Piece)> =
            set.pieces.iter().enumerate().map(|(i, p)| ((i as f32 - along) * step, p)).collect();
        // From the back to the front.
        order.sort_by(|a, b| a.0.cos().total_cmp(&b.0.cos()));
        for (angle, piece) in order {
            let front = (angle.cos() + 1.0) / 2.0;
            let scale = 0.42 + 0.72 * front * front;
            let (x, y) = (cx + angle.sin() * rx, cy + angle.cos() * ry);
            let on = if front > 0.97 { inks.trio[0].mix(Color::WHITE, 0.35) } else { Color::WHITE };
            let color = on.fade(alpha * (0.16 + 0.84 * front * front));
            canvas.placed(x - piece.w * scale / 2.0, y - piece.h * scale * 0.54, scale, || {
                self.write(piece, color);
            });
        }
    }

    /// Four lines of a printed poem. Only the light moves.
    fn poetry(&self, inks: &Inks, index: usize, sets: &[(usize, Rc<Set>)]) {
        let canvas = self.canvas;
        let gap = 9.0 * self.mix.room.factor();
        let come = self.rise(self.lyrics.lines[index].start, 0.9);
        let mut y = 12.0;
        // The poem moves up by the line that has gone.
        if let Some((_, set)) = sets.first().filter(|(first, _)| *first < index) {
            y += (set.height + gap) * (1.0 - come) * f32::from(u8::from(index > 1));
        }
        for (at, set) in sets {
            if y + set.height > self.area.h {
                break;
            }
            let lit = if *at == index { come } else { 0.0 };
            if *at == index {
                let bar = Rect::new(6.0, y + 5.0, 3.0, (set.height - 10.0) * come);
                canvas.fill(bar, 1.5, inks.trio[0]);
            }
            canvas.placed(26.0, y, 1.0, || {
                for piece in &set.pieces {
                    let read = if *at == index { self.rise(piece.start, 0.6) } else { 0.0 };
                    let base = if *at < index { 0.42 } else { 0.5 };
                    self.write(piece, inks.text.fade(base + (1.0 - base) * lit.min(read)));
                }
            });
            y += set.height + gap;
        }
    }

    /// The letters swim on a wave, and the wave itself runs below.
    fn waves(&self, inks: &Inks, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let (left, top) = (24.0, (self.area.h - set.height) / 2.0 - 12.0);
        let alpha = self.rise(line.start, 0.4) * self.stays(line);
        let lift = |x: f32| {
            ((x * 0.0125 - self.time * 2.3).sin() * 0.7 + (x * 0.031 - self.time * 1.4).sin() * 0.3) * 11.0
        };
        for piece in &set.pieces {
            let lit = self.rise(piece.start, 0.25);
            let x = piece.x + left;
            canvas.placed(left, top + lift(x) - 5.0 * lit, 1.0, || {
                let part = (x / self.area.w * 2.0).clamp(0.0, 1.99);
                let color = inks.trio[part as usize].mix(inks.trio[part as usize + 1], part.fract());
                self.write(piece, inks.quiet.mix(color.mix(inks.text, 0.25), lit).fade(alpha));
            });
        }
        let base = top + set.height + 20.0;
        for (row, part) in [(0.0, 0.85), (1.0, 0.4)] {
            let point = |step: usize| {
                let x = left + (self.area.w - left * 2.0) * step as f32 / 60.0;
                let calm = 1.0 - (step as f32 / 30.0 - 1.0).powi(2);
                (x, base + row * 7.0 + lift(x + row * 90.0) * 0.8 * calm)
            };
            let mut path = Path::start(point(0).0, point(0).1);
            for step in 1..=60 {
                path = path.to(point(step).0, point(step).1);
            }
            let colors = stops(inks.trio, 0.0, alpha * part);
            let end = (self.area.w - left, 0.0);
            canvas.gradient_stroke(&Shape::Path(path), 2.4, &colors, (left, 0.0), end);
        }
    }

    /// Dust gathers to letters, and the letters fall to dust again.
    fn dust(&self, inks: &Inks, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let (left, top) = (24.0, (self.area.h - set.height) / 2.0);
        let grains = if self.still { 0 } else { (6.0 * self.detail).round() as usize };
        let gone = 1.0 - self.stays(line);
        canvas.placed(left, top, 1.0, || {
            for (index, piece) in set.pieces.iter().enumerate() {
                let t = self.rise(piece.start - 0.35, 0.6);
                let solid = ((t - 0.45) / 0.55).clamp(0.0, 1.0) * (1.0 - gone);
                let color = inks.trio[index / 4 % 3];
                self.write(piece, inks.text.mix(color, 1.0 - t).fade(solid.max(0.10 * (1.0 - gone))));
                let loose = (1.0 - t).max(gone);
                if loose <= 0.02 {
                    continue;
                }
                for grain in 0..grains {
                    let (a, b) = (chance(index, grain * 2 + 1), chance(index, grain * 2 + 2));
                    let (x, y) = (piece.x + piece.w * a, piece.y + piece.h * (0.28 + 0.5 * b));
                    let angle = chance(index * 7 + grain, 5) * std::f32::consts::TAU;
                    let far = loose * loose * (50.0 + 90.0 * chance(grain, index));
                    let (x, y) = (x + angle.cos() * far + gone * 40.0, y + angle.sin() * far * 0.7);
                    let alpha = (loose * 2.2).min(1.0) * if gone > 0.0 { 1.0 - gone * gone } else { t };
                    canvas.circle(x, y, 1.0 + 1.3 * b, color.fade(alpha));
                }
            }
        });
    }

    /// Projected light: thin letters with a colour fringe, scan lines and a beam.
    fn hologram(&self, inks: &Inks, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let (w, h) = (self.area.w, self.area.h);
        let come = self.rise(line.start, 0.3);
        // So little that it is seen as a shimmer, never as flashing.
        let shimmer = if self.still { 1.0 } else { 0.96 + 0.04 * (self.time * 9.0).sin() };
        let alpha = come * self.stays(line) * shimmer;
        let (main, other) = (inks.trio[0], inks.trio[1]);
        let beam = Path::start(w * 0.47, h - 8.0).to(w * 0.08, 18.0).to(w * 0.92, 18.0).to(w * 0.53, h - 8.0);
        let light = [(0.0, main.fade(0.30 * alpha)), (1.0, main.fade(0.0))];
        canvas.gradient_shape(&Shape::Path(beam.close()), &light, (0.0, h), (0.0, 10.0));
        let foot = Shape::Ellipse { c: (w / 2.0, h - 9.0).into(), rx: w * 0.07, ry: 5.0 };
        canvas.fill_shape(&foot, main.mix(Color::WHITE, 0.4).fade(0.9 * alpha));
        let top = (h - set.height) / 2.0 - 8.0;
        canvas.placed(24.0, top, 1.0, || {
            for (index, piece) in set.pieces.iter().enumerate() {
                let t = self.rise(piece.start, 0.3);
                let slip = (1.0 - t) * if index % 2 == 0 { 26.0 } else { -26.0 };
                let dim = alpha * (0.22 + 0.78 * t);
                for (dx, color) in [(-2.2 - slip, main), (2.2 + slip, other)] {
                    canvas.block(&piece.block, piece.x + dx, piece.y, color.fade(0.62 * dim));
                }
                self.write(piece, main.mix(Color::WHITE, 0.72).fade(dim));
            }
        });
        let drift = if self.still { 0.0 } else { (self.time * 14.0) % 6.0 };
        for row in 0..((h - 24.0) / 6.0) as usize {
            let y = 12.0 + row as f32 * 6.0 + drift;
            canvas.fill(Rect::new(w * 0.06, y, w * 0.88, 1.4), 0.0, Color::BLACK.fade(0.30 * alpha));
        }
        let sweep = (self.time * 0.28).fract() * h;
        canvas.fill(Rect::new(w * 0.08, sweep, w * 0.84, 2.0), 1.0, main.fade(0.35 * alpha));
    }

    /// A wet window. The words are written on it with a finger, and they drip.
    fn rain(&self, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let (w, h) = (self.area.w, self.area.h);
        let pane = Rect::new(0.0, 0.0, w, h);
        let alpha = self.rise(line.start, 0.4) * self.stays(line);
        if self.mix.ground == Ground::Own {
            let mist =
                [(0.0, Color::rgb(150, 172, 196).fade(0.30)), (1.0, Color::rgb(60, 78, 104).fade(0.42))];
            canvas.gradient(pane, 22.0, &mist, (0.0, 0.0), (0.0, h));
            canvas.outline(pane, 22.0, 1.0, Color::WHITE.fade(0.24));
        }
        canvas.masked(pane, 22.0, || {
            for i in 0..(70.0 * self.detail) as usize {
                let (x, y) = (w * chance(i, 21), h * chance(i, 22));
                let r = 0.8 + 2.4 * chance(i, 23).powi(2);
                canvas.circle(x, y, r, Color::WHITE.fade(0.26));
                canvas.circle(x - r * 0.25, y - r * 0.3, r * 0.4, Color::WHITE.fade(0.55));
            }
            for i in 0..(9.0 * self.detail) as usize {
                let speed = 0.05 + 0.10 * chance(i, 31);
                let way = (self.time * speed + chance(i, 32)).fract();
                let (x, y) =
                    (w * chance(i, 33) + (way * 9.0 + i as f32).sin() * 3.0, way * (h + 60.0) - 30.0);
                let trail = [(0.0, Color::WHITE.fade(0.0)), (1.0, Color::WHITE.fade(0.34))];
                canvas.gradient(
                    Rect::new(x - 1.3, y - 54.0, 2.6, 54.0),
                    1.3,
                    &trail,
                    (0.0, y - 54.0),
                    (0.0, y),
                );
                canvas.circle(x, y, 3.3, Color::WHITE.fade(0.66));
                canvas.circle(x - 0.9, y - 1.0, 1.1, Color::WHITE);
            }
        });
        let top = (h - set.height) / 2.0;
        canvas.placed(24.0, top, 1.0, || {
            for (index, piece) in set.pieces.iter().enumerate() {
                let t = self.sung(piece);
                self.write(piece, Color::WHITE.fade(0.26 * alpha));
                let part = Rect::new(piece.x - 2.0, piece.y, (piece.w + 4.0) * t, piece.h);
                canvas.halo(Color::rgb(20, 32, 52).fade(0.8 * alpha), 4.0, || {
                    canvas.clipped(part, || self.write(piece, Color::WHITE.fade(alpha)));
                });
                let run = self.rise(piece.end, 2.2) * (10.0 + 22.0 * chance(index, 40));
                if t >= 1.0 && run > 1.0 {
                    let x = piece.x + piece.w * (0.2 + 0.6 * chance(index, 41));
                    let y = piece.y + set.size * 1.06;
                    canvas.line((x, y), (x, y + run), 1.6, Color::WHITE.fade(0.55 * alpha));
                    canvas.circle(x, y + run, 2.6, Color::WHITE.fade(0.9 * alpha));
                }
            }
        });
    }

    /// Lines come out of the depth and fly past.
    fn tunnel(&self, inks: &Inks, index: usize, sets: &[(usize, Rc<Set>)]) {
        let canvas = self.canvas;
        let (cx, cy) = (self.area.w / 2.0, self.area.h * 0.40);
        let whole = Rect::new(0.0, 0.0, self.area.w, self.area.h);
        canvas.clipped(whole, || {
            for i in 0..8 {
                let z = (i as f32 / 8.0 + self.time * 0.09).fract();
                let far = z * z * z;
                let alpha = (z * 3.0).min(1.0) * (1.0 - z);
                let (rx, ry) = (24.0 + far * self.area.w * 0.62, 14.0 + far * self.area.h * 0.72);
                let ring = Rect::new(cx - rx, cy - ry + far * 26.0, rx * 2.0, ry * 2.0);
                canvas.outline(ring, ry * 0.5, 1.0 + 3.0 * far, inks.trio[i % 3].fade(0.75 * alpha));
            }
        });
        for (at, set) in sets.iter().rev() {
            let line = &self.lyrics.lines[*at];
            let come = self.rise(line.start - 0.35, 0.55);
            // How far away: 0 is right here, and less than 0 is behind the eyes.
            let (scale, alpha) = if *at > index {
                let far = (*at - index) as f32 - self.rise(line.start - 0.35, 0.55);
                (1.0 / (1.0 + far * 1.5), 0.62 / (0.4 + far))
            } else if *at == index {
                (between(0.4, 1.0, come), come * self.stays(line))
            } else {
                let past = self.rise(self.lyrics.lines[index].start - 0.2, 0.6);
                (1.0 + 1.6 * past, (1.0 - past) * 0.8)
            };
            let y = cy + (self.area.h * 0.22) * (scale - 0.55);
            canvas.placed(cx - self.area.w / 2.0 * scale, y - set.height * scale / 2.0, scale, || {
                canvas.placed(24.0, 0.0, 1.0, || {
                    for piece in &set.pieces {
                        let lit = if *at == index { self.rise(piece.start, 0.25) } else { 0.0 };
                        let color = inks.trio[0].mix(Color::WHITE, 0.35 + 0.65 * lit);
                        let dim = if *at == index { 0.55 + 0.45 * lit } else { 0.7 };
                        canvas.block(&piece.block, piece.x, piece.y + 2.5, Color::BLACK.fade(0.5 * alpha));
                        self.write(piece, color.fade(alpha * dim));
                    }
                });
            });
        }
    }

    /// A star lights up for every word, and lines make a picture of them.
    fn stars(&self, inks: &Inks, index: usize, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let (w, h) = (self.area.w, self.area.h);
        let alpha = self.rise(line.start, 0.5) * self.stays(line);
        for i in 0..(80.0 * self.detail) as usize {
            let twinkle = 0.55 + 0.45 * (self.time * (0.6 + chance(i, 61)) + i as f32).sin();
            let (x, y) = (w * chance(i, 62), h * chance(i, 63));
            let edge = (y.min(h - y) / 40.0).min(x.min(w - x) / 60.0).min(1.0);
            canvas.circle(x, y, 0.6 + chance(i, 64), Color::WHITE.fade(0.6 * twinkle * edge));
        }
        let star = |piece: &Piece| (piece.x + piece.w / 2.0, piece.y - 5.0);
        for pair in set.pieces.windows(2) {
            let (a, b) = (star(&pair[0]), star(&pair[1]));
            let t = self.rise(pair[1].start - 0.3, 0.45);
            if t > 0.0 {
                let end = (between(a.0, b.0, t), between(a.1, b.1, t));
                canvas.line(a, end, 1.2, inks.trio[2].mix(Color::WHITE, 0.4).fade(0.7 * alpha));
            }
        }
        for (i, piece) in set.pieces.iter().enumerate() {
            let t = self.rise(piece.start, 0.5);
            let flash = if t > 0.0 { 1.0 - t } else { 0.0 };
            let (x, y) = star(piece);
            let r = 1.8 + 2.4 * t * (0.8 + 0.4 * chance(i, index));
            canvas.light(x, y, 9.0 + 16.0 * t + 34.0 * flash, inks.trio[i % 3].fade(alpha * (0.3 + 0.7 * t)));
            canvas.circle(x, y, r, Color::WHITE.fade(alpha * (0.4 + 0.6 * t)));
            if t > 0.2 {
                let ray = r * (2.6 + 5.0 * flash);
                let color = Color::WHITE.fade(0.75 * alpha);
                canvas.line((x - ray, y), (x + ray, y), 0.9, color);
                canvas.line((x, y - ray), (x, y + ray), 0.9, color);
            }
            canvas.placed(0.0, 5.0, 1.0, || self.write(piece, Color::WHITE.fade(alpha * (0.34 + 0.66 * t))));
        }
    }

    /// A sheet of paper. Letters are struck one by one, and the sheet moves up.
    fn typewriter(&self, line: &Line, sets: &[(usize, Rc<Set>)]) {
        let canvas = self.canvas;
        let (w, h) = (self.area.w, self.area.h);
        let sheet = Rect::new(14.0, 8.0, w - 28.0, h - 16.0);
        let (paper, ink) = (Color::rgb(250, 245, 232), Color::rgb(46, 40, 46));
        canvas.halo(Color::BLACK.fade(0.45), 7.0, || canvas.fill(sheet, 5.0, paper));
        for row in 0..((sheet.h - 20.0) / 15.0) as usize {
            for x in [sheet.x + 11.0, sheet.right() - 11.0] {
                canvas.circle(x, sheet.y + 14.0 + row as f32 * 15.0, 3.0, ink.fade(0.16));
            }
        }
        let up = self.rise(line.start, 0.22);
        canvas.clipped(sheet.inset(8.0), || {
            let mut y = sheet.bottom() - 18.0;
            for (row, (_, set)) in sets.iter().enumerate() {
                y -= set.height + if row == 0 { 0.0 } else { 8.0 };
                let slide = sets.first().map_or(0.0, |(_, set)| (set.height + 8.0) * (1.0 - up));
                let shown = if row == 0 { 0.0 } else { slide };
                let mut caret = (0.0, y);
                canvas.placed(sheet.x + 40.0, y + shown, 1.0, || {
                    for (index, piece) in set.pieces.iter().enumerate() {
                        if row == 0 && self.now < piece.start {
                            continue;
                        }
                        // No two letters hit the paper in the same way.
                        let off = ((chance(index, 71) - 0.5) * 0.9, (chance(index, 72) - 0.5) * 1.5);
                        let heavy = 0.78 + 0.22 * chance(index, 73);
                        let dim = if row == 0 { heavy } else { heavy * 0.55 };
                        canvas.block(&piece.block, piece.x + off.0, piece.y + off.1, ink.fade(dim));
                        caret = (piece.x + piece.w, piece.y);
                    }
                });
                if row == 0 {
                    let hit = Rect::new(sheet.x + 42.0 + caret.0, y + caret.1 % 9999.0, 11.0, set.size * 1.2);
                    let hit = if caret.0 == 0.0 { Rect { y, ..hit } } else { hit };
                    canvas.fill(hit, 2.0, self.trio[0].readable_on(&[paper], 3.0).fade(0.75));
                }
            }
        });
    }

    /// A dark stage. The lamp follows the singer from word to word.
    fn spotlight(&self, inks: &Inks, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let (w, h) = (self.area.w, self.area.h);
        let stage = Rect::new(0.0, 0.0, w, h);
        let come = self.rise(line.start, 0.4) * self.stays(line);
        if self.mix.ground == Ground::Own {
            canvas.fill(stage, 26.0, Color::rgb(8, 7, 12).fade(0.72));
        }
        let (left, top) = (24.0, (h - set.height) / 2.0 + 8.0);
        let along = self.along(&set.pieces);
        let at = along as usize;
        let place = |i: usize| {
            set.pieces.get(i).or(set.pieces.last()).map_or((w / 2.0, h / 2.0), |p| {
                let (x, y) = p.middle();
                (x + left, y + top)
            })
        };
        let (a, b) = (place(at), place(at + 1));
        let (x, y) = (between(a.0, b.0, along.fract()), between(a.1, b.1, along.fract()));
        let wide = set.pieces.get(at).map_or(90.0, |p| p.w * 0.62 + 46.0).min(210.0);
        let warm = Color::rgb(255, 236, 200).mix(self.trio[0], 0.18);
        canvas.masked(stage, 26.0, || {
            let lamp = w / 2.0 + (x - w / 2.0) * 0.35;
            let beam = Path::start(lamp - 8.0, -4.0)
                .to(lamp + 8.0, -4.0)
                .to(x + wide * 0.8, y)
                .to(x - wide * 0.8, y);
            let light = [(0.0, warm.fade(0.40 * come)), (1.0, warm.fade(0.02))];
            canvas.gradient_shape(&Shape::Path(beam.close()), &light, (lamp, 0.0), (x, y));
            canvas.light(x, y, wide * 1.35, warm.fade(0.62 * come));
        });
        canvas.placed(left, top, 1.0, || {
            for piece in &set.pieces {
                let (px, py) = piece.middle();
                let far = ((px + left - x) / wide).hypot((py + top - y) / (set.size * 1.5));
                let near = (1.35 - far).clamp(0.0, 1.0);
                let color = inks.text.fade(0.26).mix(Color::WHITE, near);
                canvas.block(&piece.block, piece.x, piece.y + 2.0, Color::BLACK.fade(0.55 * near * come));
                self.write(piece, color.fade(come));
            }
        });
    }

    /// Words cut out of newspapers and glued on.
    fn collage(&self, inks: &Inks, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let papers = [
            Color::rgb(248, 243, 230),
            inks.trio[0].mix(Color::WHITE, 0.15),
            Color::rgb(28, 26, 32),
            Color::WHITE,
            inks.trio[1].mix(Color::WHITE, 0.55),
        ];
        for (index, piece) in set.pieces.iter().enumerate() {
            if self.now < piece.start - 0.04 {
                continue;
            }
            let t = if self.still { 1.0 } else { spring(((self.now - piece.start + 0.04) / 0.26) as f32) };
            let away = 1.0 - self.stays(line);
            let paper = papers[(chance(index, 81 + piece.w as usize) * 5.0) as usize % 5];
            let ink =
                if paper.luminance() > 0.35 { Color::rgb(24, 22, 28) } else { Color::rgb(250, 246, 236) };
            let (x, y) = piece.middle();
            let scrap = Rect::new(piece.x - 13.0, piece.y - 3.0, piece.w + 26.0, piece.h + 6.0);
            canvas.placed(0.0, away * 60.0 * (0.4 + chance(index, 82)), 1.0, || {
                canvas.turned(x, y, piece.turn + (1.0 - t) * 0.25 + away * piece.turn * 4.0, || {
                    canvas.posed(x, y, 0.55 + 0.45 * t, (0.0, 0.0), || {
                        let alpha = t.clamp(0.0, 1.0) * (1.0 - away);
                        let cut = |lift: f32| {
                            let edge = |i: usize| (chance(index, 90 + i) - 0.5) * 8.0;
                            let (l, r, b) = (scrap.x, scrap.right(), scrap.bottom() + lift);
                            let top = scrap.y + lift;
                            let path = Path::start(l + edge(0), top + edge(1))
                                .to(l + scrap.w * 0.4, top + edge(2) * 0.5)
                                .to(r + edge(3), top + edge(4))
                                .to(r + edge(5), b + edge(6))
                                .to(l + scrap.w * 0.55, b + edge(7) * 0.5)
                                .to(l + edge(8), b + edge(9));
                            Shape::Path(path.close())
                        };
                        canvas.fill_shape(&cut(4.0), Color::BLACK.fade(0.34 * alpha));
                        canvas.fill_shape(&cut(0.0), paper.fade(alpha));
                        self.write(piece, ink.fade(alpha));
                    });
                });
            });
        }
    }

    /// Two rows with a hard edge that runs through the letters, like in a bar.
    fn karaoke(&self, inks: &Inks, index: usize, set: &Set, next: Option<&Set>) {
        let canvas = self.canvas;
        let (w, h) = (self.area.w, self.area.h);
        // In a theme without colours the sung words have to differ in another way.
        let alike = (inks.trio[0].luminance() - inks.text.luminance()).abs() < 0.12;
        let coming = if alike { 0.5 } else { 0.95 };
        let row = |set: &Set, lower: bool, now: bool| {
            let wide = set.pieces.iter().map(|p| p.x + p.w).fold(0.0, f32::max);
            let left = if lower { w - 24.0 - wide } else { 24.0 };
            let top = h * if lower { 0.74 } else { 0.26 } - set.height / 2.0;
            canvas.placed(left, top, 1.0, || {
                for piece in &set.pieces {
                    for (dx, dy) in [(-2.0, 0.0), (2.0, 0.0), (0.0, -2.0), (0.0, 2.0)] {
                        canvas.block(&piece.block, piece.x + dx, piece.y + dy, Color::BLACK.fade(0.75));
                    }
                    self.write(piece, inks.text.fade(if now { coming } else { 0.62 * coming }));
                    let t = if now { self.sung(piece) } else { 0.0 };
                    if t > 0.0 {
                        let part = Rect::new(piece.x - 2.0, piece.y, (piece.w + 4.0) * t, piece.h);
                        canvas.clipped(part, || self.write(piece, inks.trio[0]));
                    }
                }
            });
        };
        row(set, index % 2 == 1, true);
        if let Some(next) = next {
            row(next, index.is_multiple_of(2), false);
        }
    }

    /// One word below the other, the sung one large in the middle.
    fn column(&self, inks: &Inks, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let (w, h) = (self.area.w, self.area.h);
        let alpha = self.rise(line.start, 0.35) * self.stays(line);
        let along = self.along(&set.pieces);
        let step = 62.0 * self.mix.room.factor();
        for (index, piece) in set.pieces.iter().enumerate() {
            let far = index as f32 - along;
            let near = (1.0 - far.abs() / 3.6).clamp(0.0, 1.0);
            if near <= 0.0 {
                continue;
            }
            let here = (1.0 - far.abs()).clamp(0.0, 1.0);
            let scale = 0.52 + 0.14 * near + 0.34 * here;
            // Neighbours keep their distance from the large one.
            let y = h / 2.0 + far * step * 0.86 + far.clamp(-1.0, 1.0) * step * 0.14;
            let color = inks.text.mix(inks.trio[0], here).fade(alpha * (near * 0.75 + 0.25 * here));
            canvas.placed(w / 2.0 - piece.w * scale / 2.0, y - piece.h * scale / 2.0, scale, || {
                self.write(piece, color);
            });
        }
    }

    /// Colour rises in the letters like water in a glass.
    fn liquid(&self, inks: &Inks, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let (left, top) = (24.0, (self.area.h - set.height) / 2.0);
        let alpha = self.rise(line.start, 0.4) * self.stays(line);
        let colors = stops(inks.trio, (self.time * 0.09).fract(), alpha);
        canvas.placed(left, top, 1.0, || {
            for (index, piece) in set.pieces.iter().enumerate() {
                self.write(piece, inks.text.fade(0.34 * alpha));
                let t = self.sung(piece);
                let (from, to) = ((-piece.x, 0.0), (self.area.w - piece.x, set.height));
                let fill = || {
                    let shift = |p: (f32, f32)| (p.0 + piece.x, p.1);
                    let (from, to) = (shift(from), shift(to));
                    canvas.gradient_block(&piece.block, piece.x, piece.y, &colors, from, to);
                };
                if t >= 1.0 {
                    fill();
                } else if t > 0.0 {
                    // From the foot of the letters to their top, with a wave on it.
                    let level = piece.y + between(set.size * 1.12, set.size * 0.14, t);
                    let strips = (piece.w / 9.0).ceil().max(1.0) as usize;
                    let each = piece.w / strips as f32;
                    for strip in 0..strips {
                        let x = piece.x + each * strip as f32;
                        let wave = (x * 0.075 + self.time * 7.0 + index as f32).sin() * 4.0;
                        let y = level + wave;
                        canvas.clipped(Rect::new(x, y, each + 0.4, piece.y + piece.h - y), fill);
                    }
                    for (drop, color) in inks.trio.iter().enumerate() {
                        let way = (self.time * 1.1 + chance(index, drop)).fract();
                        let x = piece.x + piece.w * (0.2 + 0.3 * drop as f32);
                        let y = level - 26.0 * way * (1.0 - way) * 4.0 * t.min(0.6);
                        canvas.circle(x, y, 2.6 * (1.0 - way), color.fade(alpha));
                    }
                }
            }
        });
    }

    /// A window of an old computer that prints what is sung.
    fn terminal(&self, inks: &Inks, line: &Line, sets: &[(usize, Rc<Set>)]) {
        let canvas = self.canvas;
        let (w, h) = (self.area.w, self.area.h);
        let window = Rect::new(0.0, 0.0, w, h);
        canvas.fill(window, 12.0, Color::rgb(10, 13, 18).fade(0.90));
        canvas.outline(window, 12.0, 1.0, inks.trio[0].fade(0.35));
        for (index, color) in self.trio.iter().enumerate() {
            canvas.circle(18.0 + 17.0 * index as f32, 17.0, 5.0, color.fade(0.9));
        }
        let green = self.trio[0];
        let how = Lettering { font: "Consolas", size: 13.0, weight: 400, narrow: false, spacing: 0.0 };
        let label = |text: &str, x: f32, y: f32, color: Color| {
            if let Some(block) = canvas.try_make(|| self.res.letters(text, &how)) {
                canvas.block(&block, x, y, color);
            }
        };
        label("play lyrics.lrc", w / 2.0 - 54.0, 8.0, Color::WHITE.fade(0.62));
        let end = self.lyrics.lines.last().map_or(1.0, |l| l.end).max(1.0);
        let done = (self.now / end).clamp(0.0, 1.0);
        let cells = 34;
        let full = (done * f64::from(cells)) as usize;
        let bar =
            format!("[{}{}] {:3.0}%", "#".repeat(full), ".".repeat(cells as usize - full), done * 100.0);
        label(&bar, 20.0, h - 28.0, green.fade(0.85));
        canvas.clipped(Rect::new(0.0, 32.0, w, h - 66.0), || {
            let mut y = h - 38.0;
            for (row, (at, set)) in sets.iter().enumerate() {
                y -= set.height + 3.0;
                let start = self.lyrics.lines[*at].start.max(0.0) as u64;
                let time = format!("{:02}:{:02}", start / 60, start % 60);
                label(&time, 20.0, y + 3.0, green.fade(if row == 0 { 1.0 } else { 0.5 }));
                label(">", 72.0, y + 3.0, Color::WHITE.fade(0.5));
                let mut caret = (0.0, 0.0);
                canvas.placed(90.0, y, 1.0, || {
                    for piece in &set.pieces {
                        let t = if row == 0 { self.sung(piece) } else { 1.0 };
                        if t <= 0.0 {
                            continue;
                        }
                        let color =
                            if row == 0 { green.mix(Color::WHITE, 0.5) } else { Color::WHITE.fade(0.5) };
                        // Letters of the same width can be shown one at a time.
                        let letter = set.size * 0.55;
                        let shown = ((piece.w * t / letter).ceil() * letter).min(piece.w + 2.0);
                        let part = Rect::new(piece.x, piece.y, shown, piece.h);
                        canvas.clipped(part, || self.write(piece, color));
                        caret = (piece.x + shown + 3.0, piece.y);
                    }
                });
                let blink =
                    self.still || self.now < line.leave() - LEAVING || (self.time * 1.6).fract() < 0.5;
                if row == 0 && blink {
                    canvas.fill(Rect::new(90.0 + caret.0, y + caret.1 + 3.0, 9.0, 17.0), 0.0, green);
                }
            }
        });
    }

    /// Wide, thin letters that come and go like breath, with a pale double.
    fn dream(&self, inks: &Inks, line: &Line, set: &Set) {
        let canvas = self.canvas;
        let (w, h) = (self.area.w, self.area.h);
        let (left, top) = (24.0, (h - set.height) / 2.0);
        let gone = 1.0 - self.stays(line);
        for i in 0..4u8 {
            let i = f32::from(i);
            let x = w * (0.2 + 0.2 * i) + (self.time * 0.21 + i * 2.0).sin() * 60.0;
            let y = h * 0.5 + (self.time * 0.27 + i * 1.4).cos() * 26.0;
            let color = inks.trio[i as usize % 3];
            canvas.clipped(Rect::new(0.0, 0.0, w, h), || canvas.light(x, y, 120.0, color.fade(0.34)));
        }
        let letters = |alpha: f32, dx: f32, dy: f32, tint: Color| {
            for (index, piece) in set.pieces.iter().enumerate() {
                let t = self.rise(piece.start - 0.45, 1.5);
                if t <= 0.0 {
                    continue;
                }
                let sway = (self.time * 0.8 + index as f32 * 0.35).sin() * 3.0;
                let (x, y) = piece.middle();
                let scale = 1.22 - 0.22 * t + 0.10 * gone;
                canvas.posed(
                    x + left,
                    y + top,
                    scale,
                    (dx, dy + sway + (1.0 - t) * 16.0 - gone * 14.0),
                    || {
                        let color = tint.fade(alpha * t * (1.0 - gone));
                        canvas.block(&piece.block, piece.x + left, piece.y + top, color);
                    },
                );
            }
        };
        let double = (self.time * 0.5).sin() * 9.0;
        letters(0.20, 8.0 + double, -5.0, inks.trio[1]);
        letters(0.16, -9.0 - double, 6.0, inks.trio[2]);
        canvas.halo(inks.trio[0].fade(0.9), 9.0, || letters(1.0, 0.0, 0.0, Color::WHITE));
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
        assert!(alpha(w / 2, h / 2) > 140);
        assert!((1..w).all(|x| alpha(x, h / 2).abs_diff(alpha(x - 1, h / 2)) < 12));
    }

    #[test]
    fn chance_is_spread_and_always_the_same() {
        let all: Vec<f32> = (0..1000).map(|i| chance(i, 3)).collect();
        assert!(all.iter().all(|v| (0.0..=1.0).contains(v)));
        let low = all.iter().filter(|v| **v < 0.5).count();
        assert!((430..570).contains(&low), "{low}");
        assert_eq!(chance(7, 9), chance(7, 9));
        assert_ne!(chance(7, 9), chance(9, 7));
    }

    #[test]
    fn movements_start_and_end_where_they_should() {
        assert_eq!((ease(-1.0), ease(0.0), ease(1.0), ease(5.0)), (0.0, 0.0, 1.0, 1.0));
        assert_eq!((spring(1.0), spring(2.0)), (1.0, 1.0));
        assert!(spring(0.0).abs() < 1e-5 && spring(0.7) > 1.0);
    }
}
