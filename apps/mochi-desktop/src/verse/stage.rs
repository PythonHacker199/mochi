//! Draws a composition.
//!
//! What is sung comes only from the lyrics of the song: the parts that set a lyric take the
//! number of a line and nothing else, so no title can ever stand in its place. If there is
//! nothing to sing, the stage says why.
//!
//! Every layer asks the same clock and the same lyrics. When a line comes is decided by
//! the song alone; the layers only differ in how they show it. What does not change is
//! kept: set type, bodies, print treatments, and the pictures of solid scenes.

use std::hash::{Hash, Hasher};
use std::rc::Rc;
use std::sync::Arc;

use mochi_design::Color;
use mochi_design::prefs::Design;
use mochi_music::{Lyrics, Sync};
use mochi_paint::solid::{Material, Mesh, Room, Skin, Solid, Studio, Thing};
use mochi_paint::{Align, Canvas, Picture, Rect, Resources};

use super::Quality;
use super::colours::{self, Colours};
use super::graphs::Chart;
use super::letters::{Bit, How, Set, bits, bits_of, set};
use super::piece::{Back, Font, Format, Kind, Layer, Light, Piece, Scheme, Side, Stuff};
use super::shapes::{Drawn, arch};
use super::style::{Moves, glide};
use crate::apps::Pixels;
use crate::colors::Trio;
use crate::media::Playing;
use crate::player::{Next, clock};
use crate::sound::{BANDS, Heard, PAST, part_of};

/// So much is kept of what was set and built.
const KEPT: usize = 48;
/// After so many seconds without words a line goes away.
const BREAK: f64 = 4.0;
/// A new song's colours and artwork take so many seconds to come.
const CHANGE: f32 = 0.7;

/// Everything that a composition is made from.
#[derive(Clone, Copy)]
pub struct Play<'a> {
    pub canvas: &'a Canvas<'a>,
    pub res: &'a Resources,
    pub design: &'a Design,
    pub piece: &'a Piece,
    /// All of the stage. The background fills it.
    pub area: Rect,
    /// The part of it that nothing of Windows lies over. Everything that is read is there.
    pub safe: Rect,
    pub playing: Option<&'a Playing>,
    pub lyrics: Option<&'a Arc<Lyrics>>,
    /// Why there are no lyrics.
    pub why: Why,
    /// The person's wallpaper, softly blurred.
    pub wall: Option<&'a Picture>,
    /// Where the lyrics are, in seconds. Only this decides about lines.
    pub now: f64,
    /// The first line of lyrics without times, and how to turn them.
    pub page: usize,
    pub keys: &'a str,
    /// The strongest colours of the artwork.
    pub trio: Option<Trio>,
    /// What is measured, or `None`.
    pub heard: Option<&'a Heard>,
    /// A light wallpaper lies behind a stage without a ground.
    pub light: bool,
    pub still: bool,
    pub quality: Quality,
    /// Seconds, only for the change from one song to the next.
    pub time: f32,
}

/// Why there is nothing to sing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Why {
    /// Nobody looks for lyrics.
    Off,
    #[default]
    Searching,
    Missing,
    Instrumental,
    Offline,
}

impl Why {
    const fn says(self) -> &'static str {
        match self {
            Self::Off => "Looking up lyrics is off. The menu of the cloud has \"Find lyrics online\".",
            Self::Searching => "Looking for the lyrics",
            Self::Missing => "No lyrics found for this song",
            Self::Instrumental => "This one has no words",
            Self::Offline => "The lyrics library cannot be reached",
        }
    }
}

/// Which line is shown now, and how far it has come.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    shown: Option<usize>,
    /// The line before, while it goes.
    last: Option<usize>,
    /// A time without words: from when until when, in seconds of the song.
    rest: Option<(f64, f64)>,
    /// From 0 to 1; more than half at the time of the line.
    come: f32,
    going: f32,
    coming: f32,
}

struct Body {
    mesh: Mesh,
    /// Where its middle is in the set text, from the middle of that.
    at: (f32, f32),
    start: Option<f64>,
}

/// What is kept from one picture to the next.
#[derive(Default)]
pub struct Props {
    sets: Vec<(u64, Rc<Option<Set>>)>,
    bodies: Vec<(u64, Rc<Vec<Body>>)>,
    pictures: Vec<(u64, Picture)>,
    skins: Vec<(u64, Rc<Skin>)>,
    room: Option<Room>,
    /// This PC cannot draw solid things.
    flat: bool,
    sleeve: Option<(usize, Arc<Pixels>)>,
    /// The artwork, cut for a record sleeve.
    cut: Option<(Arc<Pixels>, Arc<Pixels>)>,
    colours: Option<(Colours, Colours, f32)>,
    /// How fast the song is sung.
    pace: Option<(usize, Option<f32>)>,
    /// When the last picture was, if the next one was wanted at once; how long pictures
    /// take; and which part of the usual pixels solid things get for that.
    tempo: (Option<std::time::Instant>, f32, f32),
    /// What was set, for tests.
    #[cfg(test)]
    pub said: Vec<(Kind, String, f32)>,
}

fn key(parts: impl Hash) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut hash);
    hash.finish()
}

/// Finds something that was made before, or makes it. The oldest goes when there is too much.
fn kept<T: Clone>(list: &mut Vec<(u64, T)>, key: u64, make: impl FnOnce() -> Option<T>) -> Option<T> {
    if let Some(at) = list.iter().position(|(known, _)| *known == key) {
        let one = list.remove(at);
        let found = one.1.clone();
        list.push(one);
        return Some(found);
    }
    let made = make()?;
    if list.len() >= KEPT {
        list.remove(0);
    }
    list.push((key, made.clone()));
    Some(made)
}

/// Words that are sung in each second of the lines that have a known length.
fn pace(lyrics: &Lyrics) -> Option<f32> {
    if lyrics.sync == Sync::None {
        return None;
    }
    let mut each: Vec<f32> = lyrics
        .lines
        .iter()
        .map(|line| (line.words.len() as f32, (line.leave() - line.start) as f32))
        .filter(|(words, length)| *words >= 3.0 && *length > 0.6)
        .map(|(words, length)| words / length)
        .collect();
    each.sort_by(f32::total_cmp);
    (each.len() >= 3).then(|| each[each.len() / 2])
}

impl Props {
    /// The graphics device is gone, or nothing is shown any more.
    pub fn forget(&mut self) {
        *self = Self::default();
    }

    /// Draws the whole stage, and tells when the next picture is needed.
    pub fn draw(&mut self, p: &Play) -> Next {
        let name = p.playing.map_or(String::new(), |playing| super::song_name(&playing.track));
        let seed = colours::seed(&name);
        self.keep_pace();
        let bare = p.piece.backing() == Back::Desktop;
        // Words straight on the desktop need other ink than on paper.
        let goal = Colours::of(if bare { Scheme::Clear } else { p.piece.scheme }, p.trio, seed, p.light);
        let (colours, changing) = self.colours(goal, p);
        let known = p.lyrics.map(|lyrics| Arc::as_ptr(lyrics) as usize).unwrap_or(0);
        if self.pace.is_none_or(|(of, _)| of != known) {
            self.pace = Some((known, p.lyrics.and_then(|lyrics| pace(lyrics))));
        }
        let (canvas, area) = (p.canvas, p.area);
        let act = Act {
            p,
            c: colours,
            goal,
            seed,
            turn: p.turn(),
            pace: self.pace.and_then(|(_, pace)| pace),
            format: Format::of(area.w, area.h),
            small: (p.safe.h.min(p.safe.w * 0.9) * 0.022).clamp(10.5, 28.0),
            bare,
            quiet: p.lyrics.is_none_or(|lyrics| lyrics.lines.is_empty()),
        };
        let first = p.piece.layers.iter().position(|layer| !layer.hidden && layer.kind.leads());
        let mut next = if changing { Next::Frame } else { Next::Never };
        canvas.clipped(area, || {
            self.ground(&act);
            canvas.placed(area.x, area.y, 1.0, || {
                for (index, layer) in p.piece.layers.iter().enumerate().filter(|(_, l)| !l.hidden) {
                    let r = act.place(layer);
                    let notes = matches!(
                        layer.kind,
                        Kind::Title | Kind::Artist | Kind::Facts | Kind::Number | Kind::Progress
                    );
                    if act.quiet && (layer.kind.sings() || notes) {
                        // Nothing to sing: the first of them says why, and the rest is silent.
                        if Some(index) == first {
                            self.quiet(&act, r);
                        }
                        continue;
                    }
                    let draw = |props: &mut Self| {
                        let part = f32::from(layer.solid) / 100.0;
                        canvas.faded(r.inset(-r.h.max(r.w)), part, || {
                            props.layer(&act, index as u32, layer, r)
                        });
                    };
                    if layer.turn == 0 {
                        draw(self);
                    } else {
                        let (x, y) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
                        canvas.turned(x, y, f32::from(layer.turn).to_radians(), || draw(self));
                    }
                }
            });
        });
        let slots = p.piece.layers.iter().enumerate();
        let slots: Vec<u32> =
            slots.filter(|(_, l)| !l.hidden && l.kind.is_solid()).map(|(i, _)| i as u32).collect();
        if slots.is_empty() {
            self.room = None;
        } else if let Some(room) = &mut self.room {
            room.keep_only(&slots);
        }
        next = next.sooner(p.wake());
        self.tempo.0 = (next == Next::Frame).then(std::time::Instant::now);
        next
    }

    /// If pictures that should follow at once take long, solid things get fewer pixels.
    fn keep_pace(&mut self) {
        let (last, mean, part) = &mut self.tempo;
        if *part == 0.0 {
            *part = 1.0;
        }
        let Some(took) = last.take().map(|last| last.elapsed().as_secs_f32()) else { return };
        // Longer than this was a pause and not a slow picture.
        if took < 0.25 {
            *mean += (took - *mean) * 0.12;
            if *mean > 0.034 && *part > 0.3 {
                (*mean, *part) = (0.016, (*part * 0.75).max(0.3));
            }
        }
    }

    /// The colours of the song, on their way from those of the song before.
    fn colours(&mut self, goal: Colours, p: &Play) -> (Colours, bool) {
        let (from, to, since) = *self.colours.get_or_insert((goal, goal, p.time - CHANGE));
        if to != goal {
            let now = mix(from, to, (p.time - since) / CHANGE);
            self.colours = Some((now, goal, p.time));
            return if p.still { (goal, false) } else { (now, true) };
        }
        let part = (p.time - since) / CHANGE;
        if part >= 1.0 || p.still || !part.is_finite() { (goal, false) } else { (mix(from, to, part), true) }
    }

    fn ground(&mut self, a: &Act) {
        let (canvas, area) = (a.p.canvas, a.p.area);
        let back = a.p.piece.backing();
        if back == Back::Desktop {
            return;
        }
        let aspect = area.w / area.h.max(1.0);
        // Steps, so that a stage that changes its size does not make a picture each time.
        let about = (aspect * 20.0).round() as u32;
        let tones = format!("{:?}{:?}{:?}", a.goal.paper, a.goal.ink, a.goal.accent);
        let art = matches!(back, Back::Atmosphere | Back::Artwork).then(|| self.art(a));
        let from = art.as_ref().map_or(0, |art| Arc::as_ptr(art) as usize);
        let picture = match back {
            Back::Plain | Back::Desktop | Back::Wallpaper => None,
            Back::Atmosphere => art.and_then(|art| {
                kept(&mut self.pictures, key(("soft", from)), || {
                    let soft = crate::art::backdrop(&art);
                    canvas.make_picture(soft.width, soft.height, &soft.data)
                })
            }),
            Back::Artwork => art.and_then(|art| {
                // Colours on their way to those of another song would make many pictures.
                let words = a.words();
                let id = key((from, about, format!("{words:?}{tones}")));
                kept(&mut self.pictures, id, || {
                    let made = colours::full_bleed(&art, aspect, words, a.goal.paper, a.goal.ink);
                    canvas.make_picture(made.width, made.height, &made.data)
                })
            }),
            Back::Cinema => kept(&mut self.pictures, key(("low", about, a.seed, tones)), || {
                let made = colours::low_light(&a.goal, aspect, a.seed);
                canvas.make_picture(made.width, made.height, &made.data)
            }),
        };
        canvas.faded(area, f32::from(a.p.piece.ground) / 100.0, || {
            canvas.fill(area, 0.0, a.c.paper);
            if let Some(picture) = &picture {
                canvas.picture(picture, area, 0.0, if back == Back::Atmosphere { 0.9 } else { 1.0 });
            }
            if back == Back::Atmosphere {
                // The soft colours are made for white words. Dark ones need lighter ground.
                canvas.fill(area, 0.0, a.c.paper.fade(if a.c.dark { 0.24 } else { 0.86 }));
            }
            if let Some(wall) = a.p.wall.filter(|_| back == Back::Wallpaper) {
                canvas.picture(wall, area, 0.0, 1.0);
                canvas.fill(area, 0.0, a.c.paper.fade(0.68));
            }
        });
    }

    /// The artwork, or a sleeve made for the song.
    fn art(&mut self, a: &Act) -> Arc<Pixels> {
        // The large one, if there is one: here it is seen from close by.
        if let Some(art) = a.p.playing.and_then(|playing| playing.poster.clone().or(playing.art.clone())) {
            return art;
        }
        match &self.sleeve {
            Some((seed, sleeve)) if *seed == a.seed => sleeve.clone(),
            _ => {
                let made = Arc::new(colours::sleeve(a.seed));
                self.sleeve = Some((a.seed, made.clone()));
                made
            }
        }
    }

    fn layer(&mut self, a: &Act, index: u32, layer: &Layer, r: Rect) {
        let ink = a.c.ink(layer.ink);
        let chart = |heard| Chart {
            canvas: a.p.canvas,
            res: a.p.res,
            at: r,
            ink,
            soft: a.c.soft,
            accent: a.c.accent,
            small: a.small,
            heard,
        };
        let chart = chart(a.p.heard);
        match layer.kind {
            Kind::Lyric => self.lyric(a, layer, r, ink),
            Kind::Before | Kind::Next => self.neighbour(a, layer, r, ink),
            Kind::Kinetic => self.kinetic(a, layer, r, ink),
            Kind::Fragment => self.fragment(a, layer, r, ink),
            Kind::Verse => self.verse(a, layer, r, ink),
            Kind::Title | Kind::Artist | Kind::Text => {
                let text = match layer.kind {
                    Kind::Title => a.p.names().0,
                    Kind::Artist => a.p.names().1,
                    _ => layer.words.clone(),
                };
                if let Some(set) = &*self.set(a, layer, &bits(&text), r) {
                    self.say(layer.kind, &text, set);
                    let y = a.top(layer, set, r);
                    a.print(set, r.x, r.y + y, ink, None);
                }
            }
            Kind::Facts => a.facts(layer, r, ink),
            Kind::Number => {
                let text = a.number(layer);
                // A time is one thing and not two words.
                let one = [Bit { text, start: None, space: false }];
                if let Some(set) = &*self.set(a, layer, &one, r) {
                    a.print(set, r.x, r.y + a.top(layer, set, r), ink, None);
                }
            }
            Kind::Cover => self.cover(a, layer, r),
            Kind::Block => match layer.form {
                2 => a.p.canvas.outline(r, 0.0, (a.small * 0.18).max(1.0), ink),
                _ => a.p.canvas.fill(r, 0.0, ink),
            },
            Kind::Progress => a.progress(r, ink),
            Kind::Shapes => a.drawn(r).draw(layer.form),
            Kind::Wave => chart.wave(layer.form),
            Kind::Spectrum => chart.spectrum(layer.form),
            Kind::Wheel => chart.wheel(),
            Kind::Past => chart.past(layer.form),
            Kind::Loudness => chart.loudness(),
            Kind::Parts => chart.parts(),
            Kind::Letters | Kind::Space | Kind::Record | Kind::Slab | Kind::Body | Kind::Land => {
                if !self.solid(a, index, layer, r, ink) {
                    self.instead(a, layer, r, ink);
                }
            }
        }
    }

    /// The flat form of something solid, for a PC that cannot draw it.
    fn instead(&mut self, a: &Act, layer: &Layer, r: Rect, ink: Color) {
        match layer.kind {
            Kind::Letters => {
                let flat = Layer { kind: Kind::Lyric, form: 1 - layer.form.min(1), ..layer.clone() };
                self.lyric(a, &flat, r, ink);
            }
            Kind::Space => {
                self.verse(a, &Layer { kind: Kind::Verse, ..layer.clone() }, r.inset(r.h * 0.1), ink)
            }
            Kind::Record | Kind::Slab => {
                let side = r.w.min(r.h) * 0.8;
                let at = Rect::new(r.x + (r.w - side) / 2.0, r.y + (r.h - side) / 2.0, side, side);
                self.cover(a, &Layer { form: 0, ..layer.clone() }, at);
            }
            Kind::Land => Chart {
                canvas: a.p.canvas,
                res: a.p.res,
                at: r,
                ink,
                soft: a.c.soft,
                accent: a.c.accent,
                small: a.small,
                heard: a.p.heard,
            }
            .past(1),
            _ => a.drawn(r).draw(0),
        }
    }

    fn set(&mut self, a: &Act, layer: &Layer, bits: &[Bit], r: Rect) -> Rc<Option<Set>> {
        let wide = match layer.kind {
            Kind::Letters => layer.form == 0,
            Kind::Lyric | Kind::Title | Kind::Artist | Kind::Text => layer.form == 1,
            _ => false,
        };
        self.set_as(a, layer, bits, (r.w, r.h), wide, None)
    }

    fn set_as(
        &mut self,
        a: &Act,
        layer: &Layer,
        bits: &[Bit],
        size: (f32, f32),
        wide: bool,
        most: Option<f32>,
    ) -> Rc<Option<Set>> {
        let mut how = How::of(layer, wide, a.pace, &a.p.design.font, a.p.area.h.min(a.p.area.w * 0.8));
        if let Some(most) = most {
            how.most = how.most.min(most);
        }
        let place = (size.0.round() as u32, size.1.round() as u32);
        let name = key((format!("{bits:?}{how:?}"), place));
        let make = || Some(Rc::new(set(a.p.canvas, a.p.res, bits, &how, size)));
        kept(&mut self.sets, name, make).unwrap_or_default()
    }

    /// Notes what was set, so that tests can read the stage.
    #[cfg(test)]
    fn say(&mut self, kind: Kind, text: &str, set: &Set) {
        let size = set.rows.iter().map(|row| row.size).fold(0.0, f32::max);
        self.said.push((kind, text.to_owned(), size));
    }

    #[cfg(not(test))]
    fn say(&mut self, _: Kind, _: &str, _: &Set) {}

    /// Sets a line of the lyrics, and tells where it goes.
    fn line(&mut self, a: &Act, layer: &Layer, r: Rect, at: usize) -> Option<(Rc<Option<Set>>, f32, f32)> {
        let bits = a.line(at)?;
        let (set, x, y) = if layer.form == 2 {
            // Short lines fill the stage, longer ones become a column that is calmer and
            // stands on another side each time.
            let letters: usize = bits.iter().map(|bit| bit.text.chars().count()).sum();
            let (part, wide, high) = match letters {
                0..=16 => (1.0, true, 1.0),
                17..=42 => (1.0, at % 3 != 2, 1.0),
                43..=80 => (0.86, false, 1.0),
                _ => (0.80, false, 0.96),
            };
            let place = (r.w * part, r.h * high);
            let set = self.set_as(a, layer, &bits, place, wide, None);
            let (w, h) = (*set).as_ref().map_or((0.0, 0.0), |set| (set.w, set.h));
            let x = if part < 1.0 && at % 2 == 1 { (r.w - w).min(r.w * 0.14) } else { 0.0 };
            // Low, in the middle, high: a verse should not stand still.
            (set, r.x + x, r.y + (r.h - h) * [0.5, 1.0, 0.0, 0.5][at % 4])
        } else {
            let set = self.set(a, layer, &bits, r);
            let y = (*set).as_ref().map_or(0.0, |set| a.top(layer, set, r));
            (set, r.x, r.y + y)
        };
        if let Some(set) = &*set {
            self.say(layer.kind, &a.text(at), set);
        }
        Some((set, x, y))
    }

    fn lyric(&mut self, a: &Act, layer: &Layer, r: Rect, ink: Color) {
        if a.p.is_untimed() {
            return self.page(a, layer, r, ink);
        }
        let far = a.p.moves().far * (a.p.area.h / 540.0);
        let print = |set: &Set, x: f32, y: f32, part: f32, now: f64| {
            if layer.form == 3 {
                a.strips(set, x, y, ink, part, now)
            } else {
                a.print(set, x, y, ink.fade(part), Some(now))
            }
        };
        a.readable(|| {
            if let Some(last) = a.turn.last.filter(|_| a.turn.going > 0.0)
                && let Some((set, x, y)) = self.line(a, layer, r, last)
                && let Some(set) = &*set
            {
                print(set, x, y - far * a.turn.come, a.turn.going, f64::MAX);
            }
            if let Some(shown) = a.turn.shown
                && let Some((set, x, y)) = self.line(a, layer, r, shown)
                && let Some(set) = &*set
            {
                print(set, x, y + far * (1.0 - a.turn.come), a.turn.coming, a.p.now);
            }
        });
        self.pause(a, r, ink);
    }

    /// A time without words: a rule that fills until the next line comes. It is what a rest
    /// is on a sheet of music, and it is measured on the same clock.
    fn pause(&mut self, a: &Act, r: Rect, ink: Color) {
        let Some((from, until)) = a.turn.rest.filter(|(from, until)| until - from > 2.5) else { return };
        let part = ((a.p.now - from) / (until - from)).clamp(0.0, 1.0) as f32;
        let (w, thick) = ((r.w * 0.34).min(a.p.safe.w * 0.3), (a.small * 0.2).max(2.0));
        let y = r.y + r.h * 0.5;
        // It goes before the line comes.
        let left = a.p.moves().stay(a.p.now, until - a.p.moves().lead);
        a.p.canvas.fill(Rect::new(r.x, y, w, 1.0), 0.0, ink.fade(0.4 * left));
        a.p.canvas.fill(Rect::new(r.x, y - thick / 2.0, w * part, thick), 0.0, a.c.accent.fade(left));
    }

    /// Nothing to sing. The artwork, what is playing in calm type, and the reason.
    fn quiet(&mut self, a: &Act, r: Rect) {
        let (canvas, safe) = (a.p.canvas, a.p.safe);
        let tall = a.format == Format::Tall;
        let mut x = r.x.max(safe.x + safe.w * 0.05);
        let mut w = (r.right().min(safe.right() - safe.w * 0.05) - x).max(40.0);
        let large = (safe.h * 0.068).min(safe.w * 0.06).clamp(15.0, 84.0);
        let mut y = r.y + r.h / 2.0;
        // Shapes and graphs keep their places, and then the words are where the lyric is.
        let free = !a.p.piece.shows_art()
            && !a.p.piece.shows_graphs()
            && !a.p.piece.seen().any(|layer| matches!(layer.kind, Kind::Shapes | Kind::Body));
        if free && a.p.playing.is_some() {
            let side =
                if tall { (safe.w * 0.5).min(safe.h * 0.32) } else { (safe.h * 0.54).min(safe.w * 0.34) };
            let art = Layer::new(Kind::Cover, [0; 4]);
            if tall {
                let top = safe.y + safe.h * 0.22;
                self.cover(a, &art, Rect::new(x, top, side, side));
                y = top + side + large * 3.2;
            } else {
                x = safe.x + safe.w * 0.08;
                y = safe.y + safe.h / 2.0;
                self.cover(a, &art, Rect::new(x, y - side / 2.0, side, side));
                x += side + safe.w * 0.035;
                w = safe.right() - safe.w * 0.06 - x;
            }
        }
        let calm = Layer { font: Font::Grotesk, weight: 600, air: -10, ..Layer::new(Kind::Title, [0; 4]) };
        let (title, artist) = a.p.names();
        let says = if a.p.playing.is_some() { a.p.why.says() } else { "Play a song in any app" };
        let mut rows: Vec<(String, f32, Color)> = vec![(says.to_owned(), 0.62, a.c.accent)];
        if a.p.playing.is_some() {
            rows.insert(0, (title, 1.0, a.c.ink));
            rows.insert(1, (artist, 0.62, a.c.soft));
        }
        rows.retain(|(text, ..)| !text.trim().is_empty());
        let mut sets = Vec::new();
        for (text, part, color) in rows {
            let layer = Layer { weight: if part < 1.0 { 400 } else { 600 }, ..calm.clone() };
            let place = (w, large * part * 2.6);
            sets.push((self.set_as(a, &layer, &bits(&text), place, false, Some(large * part)), color));
        }
        let gap = large * 0.35;
        let high: f32 = sets.iter().map(|(set, _)| (**set).as_ref().map_or(0.0, |set| set.h + gap)).sum();
        y -= high / 2.0;
        a.readable(|| {
            for (set, color) in &sets {
                if let Some(set) = &**set {
                    a.print(set, x, y, *color, None);
                    y += set.h + gap;
                }
            }
        });
        // Something is under way, and it says so without a wheel that turns.
        if a.p.why == Why::Searching && a.p.playing.is_some() {
            canvas.fill(Rect::new(x, y + gap, large * 1.6, (a.small * 0.2).max(2.0)), 0.0, a.c.accent);
        }
    }

    /// The line before or after the one that is sung.
    fn neighbour(&mut self, a: &Act, layer: &Layer, r: Rect, ink: Color) {
        if a.p.is_untimed() {
            return;
        }
        let next = layer.kind == Kind::Next;
        let at = match a.turn.shown {
            Some(at) if next => Some(at + 1),
            Some(at) => at.checked_sub(1),
            None if next => Some(a.p.upcoming()),
            None => a.p.upcoming().checked_sub(1),
        };
        let Some(bits) = at.and_then(|at| a.line(at)) else { return };
        // Without its own times: it is not sung now.
        let bits: Vec<Bit> = bits.into_iter().map(|bit| Bit { start: None, ..bit }).collect();
        if let Some(set) = &*self.set(a, layer, &bits, r) {
            self.say(layer.kind, &a.text(at.unwrap_or(0)), set);
            let part = if a.turn.shown.is_some() { a.turn.come } else { 1.0 };
            a.readable(|| a.print(set, r.x, r.y + a.top(layer, set, r), ink.fade(part), None));
        }
    }

    /// One word of the line that is sung, larger than the stage. It is only there to be
    /// looked at: the line itself can be read somewhere else.
    fn fragment(&mut self, a: &Act, layer: &Layer, r: Rect, ink: Color) {
        let one = |props: &mut Self, at: usize, part: f32, shift: f32| {
            let Some(bits) = a.line(at) else { return };
            let long = |bit: &&Bit| bit.text.chars().filter(|c| c.is_alphanumeric()).count();
            let Some(word) = bits.iter().max_by_key(long).filter(|bit| long(bit) > 0) else { return };
            let text: String = word.text.trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
            let bit = [Bit { text: text.clone(), start: None, space: false }];
            let set = props.set_as(a, layer, &bit, (r.w * 1.12, r.h * 1.3), false, None);
            if let Some(set) = &*set {
                props.say(layer.kind, &text, set);
                a.print(set, r.x + shift, r.y + (r.h - set.h) / 2.0, ink.fade(part), None);
            }
        };
        let far = a.p.moves().far * (a.p.area.w / 960.0);
        a.p.canvas.clipped(r, || {
            if let Some(last) = a.turn.last.filter(|_| a.turn.going > 0.0) {
                one(self, last, a.turn.going, -far * a.turn.come);
            }
            if let Some(shown) = a.turn.shown {
                one(self, shown, a.turn.coming, far * (1.0 - a.turn.come));
            }
        });
    }

    /// Rows that come from both sides and stop where they belong. Every other one stands on
    /// a bar. With times for words each word lands when it is sung.
    fn kinetic(&mut self, a: &Act, layer: &Layer, r: Rect, ink: Color) {
        if a.p.is_untimed() {
            let safe = a.p.safe;
            let inner = Rect::new(safe.x + safe.w * 0.06, r.y, safe.w * 0.88, r.h);
            return self.page(a, &Layer { most: 0, ..layer.clone() }, inner, ink);
        }
        let edge = r.w * 0.045;
        let moves = a.p.moves();
        let one = |props: &mut Self, at: usize, come: f32, part: f32, now: f64| {
            let Some(bits) = a.line(at) else { return };
            let set = props.set_as(a, layer, &bits, (r.w - edge * 2.0, r.h), true, Some(r.h * 0.52));
            let Some(set) = &*set else { return };
            props.say(layer.kind, &a.text(at), set);
            let top = r.y + (r.h - set.h) / 2.0;
            for (index, row) in set.rows.iter().enumerate() {
                let side = if (index + at).is_multiple_of(2) { 1.0 } else { -1.0 };
                let slide = side * (1.0 - come) * moves.far * r.w / 170.0;
                let barred = (index + at) % 2 == 1;
                // Rows that are not full stand left and right in turn.
                let free = (r.w - edge * 2.0 - row.block.width).max(0.0);
                let x = r.x + edge + if side < 0.0 { free } else { 0.0 } + slide;
                let y = top + row.y;
                let high = set.rows.get(index + 1).map_or(set.h, |next| next.y) - row.y;
                if barred {
                    // The bar runs in from its own side.
                    let w = (row.block.width + edge * 1.6 + free * 0.0) * come;
                    let from = if side < 0.0 { r.right() - w } else { r.x };
                    let wide = if side < 0.0 {
                        r.right() - (x - edge * 0.5)
                    } else {
                        x + row.block.width + edge * 0.6 - r.x
                    };
                    let w = w.max(0.0).min(wide.max(0.0)).max(wide * come);
                    let from = if side < 0.0 { r.right() - w } else { from };
                    a.p.canvas.fill(
                        Rect::new(from, y + high * 0.02, w, high * 0.96),
                        0.0,
                        a.c.accent.fade(part),
                    );
                }
                let color = if barred { a.c.paper } else { ink };
                let shown = |start: f64| if now == f64::MAX { 1.0 } else { moves.light(now, start) };
                if row.parts.is_empty() {
                    a.p.canvas.block(&row.block, x, y, color.fade(part));
                    continue;
                }
                let under = if barred { a.c.accent } else { a.c.paper };
                a.p.canvas.block(&row.block, x, y, under.mix(color, 0.24).fade(part));
                for word in &row.parts {
                    let light = shown(word.start);
                    if light <= 0.0 {
                        continue;
                    }
                    // It drops the last bit of the way.
                    let drop = (1.0 - light) * row.size * moves.grow * 1.4;
                    let clip = Rect::new(
                        x + word.at.x - row.size * 0.05,
                        y - row.size * 0.3,
                        word.at.w + row.size * 0.10,
                        row.size * 1.8,
                    );
                    a.p.canvas.clipped(clip, || {
                        a.p.canvas.block(&row.block, x, y - drop, color.fade(light * part));
                    });
                }
            }
        };
        a.p.canvas.clipped(r, || {
            if let Some(last) = a.turn.last.filter(|_| a.turn.going > 0.0) {
                one(self, last, 1.0, a.turn.going, f64::MAX);
            }
            if let Some(shown) = a.turn.shown {
                one(self, shown, a.turn.come, a.turn.coming, a.p.now);
            }
        });
        let safe = a.p.safe;
        self.pause(a, Rect::new(r.x + edge, r.y, (safe.w - edge * 2.0).max(1.0), r.h), ink);
    }

    /// The line in a column with its neighbours. The column moves on by one line.
    fn verse(&mut self, a: &Act, layer: &Layer, r: Rect, ink: Color) {
        let Some(lyrics) = a.p.lyrics else { return };
        if a.p.is_untimed() {
            let safe = a.p.safe;
            let place = Rect::new(r.x, safe.y + safe.h * 0.08, r.w, safe.h * 0.84);
            return self.page(a, layer, place, ink);
        }
        // After the last line it stays there. In a break the next one is on its way.
        let at = a.turn.shown.unwrap_or_else(|| a.p.upcoming().min(lyrics.lines.len() - 1));
        let sung = a.turn.shown.is_some();
        let grows = layer.form == 1;
        let (most, small) = if grows { (r.h * 0.17, 0.38) } else { (r.h * 0.12, 1.0) };
        let most = most.max(12.0);
        let come = if sung { a.turn.come } else { 0.0 };
        // Where the column is, in lines.
        let place = at as f32 - 1.0 + glide(come);
        let near = |index: usize| (1.0 - (index as f32 - place).abs()).clamp(0.0, 1.0);
        let scale = |index: usize| small + (1.0 - small) * near(index);
        let gap = |index: usize| most * (0.34 + 0.30 * near(index));
        let canvas = a.p.canvas;
        let one = |props: &mut Self, index: usize| {
            let bits = bits_of(&lyrics.lines[index]);
            let limit = if layer.most == 0 { most } else { most.min(f32::from(layer.most) / 1000.0 * r.h) };
            props.set_as(a, layer, &bits, (r.w, r.h * 0.5), false, Some(limit))
        };
        let (first, last) = (at.saturating_sub(if grows { 6 } else { 4 }), (at + 9).min(lyrics.lines.len()));
        let mut sets = Vec::new();
        for index in first..last {
            let set = one(self, index);
            if index == at
                && let Some(set) = &*set
            {
                self.say(layer.kind, &a.text(at), set);
            }
            sets.push(set);
        }
        let high = |index: usize| {
            (*sets[index - first]).as_ref().map_or(0.0, |set| set.h * scale(index)) + gap(index)
        };
        // The middle of the line that is sung stays at the same height.
        let middle = |index: usize| (first..index).map(high).sum::<f32>() + (high(index) - gap(index)) / 2.0;
        let (from, to) = (at.saturating_sub(1).max(first), at);
        let here = middle(from) + (middle(to) - middle(from)) * glide(come);
        let mut y = r.y + r.h * 0.47 - here;
        canvas.clipped(r, || {
            a.readable(|| {
                for index in first..last {
                    let Some(set) = &*sets[index - first] else { continue };
                    let (part, light) = (scale(index), near(index));
                    if y + set.h * part > r.y && y < r.bottom() {
                        // Quieter towards both ends of the stage.
                        let far = ((y + set.h * part / 2.0 - r.y) / r.h - 0.47).abs() * 2.0;
                        let quiet = 1.0 - 0.45 * far.min(1.0);
                        let color = a.c.soft.mix(ink, light).fade(quiet + (1.0 - quiet) * light);
                        let time = if index == at && sung { Some(a.p.now) } else { None };
                        let x = if layer.side == Side::Left {
                            r.x
                        } else {
                            r.x + (r.w - r.w * part) * if layer.side == Side::Right { 1.0 } else { 0.5 }
                        };
                        canvas.placed(x, y, part, || a.print(set, 0.0, 0.0, color, time));
                    }
                    y += high(index);
                }
            });
        });
        if !sung {
            self.pause(a, Rect::new(r.x, r.y + r.h * 0.30, r.w, 2.0), ink);
        }
    }

    /// Lyrics without times: a page to read, that the person turns.
    fn page(&mut self, a: &Act, layer: &Layer, r: Rect, ink: Color) {
        let Some(lyrics) = a.p.lyrics.cloned() else { return };
        let first = a.p.page.min(lyrics.lines.len().saturating_sub(1));
        let most = (r.h / 9.0).min(a.p.safe.h * 0.075).max(12.0);
        let foot = a.small * 1.9;
        a.readable(|| {
            let mut y = r.y;
            for line in lyrics.lines.iter().skip(first) {
                let quiet = Layer { solid: 100, capitals: false, side: layer.side, ..layer.clone() };
                let set = self.set_as(a, &quiet, &bits_of(line), (r.w, r.h * 0.5), false, Some(most));
                let Some(set) = &*set else { continue };
                if y + set.h > r.bottom() - foot {
                    break;
                }
                self.say(
                    layer.kind,
                    line.words.iter().map(|w| w.text.as_str()).collect::<String>().trim(),
                    set,
                );
                a.print(set, r.x, y, ink, None);
                y += set.h + most * 0.28;
            }
            let count = lyrics.lines.len();
            let mut note = format!("Lyrics without times, line {} of {count}", first + 1);
            if !a.p.keys.is_empty() {
                note = format!("{note}. {}", a.p.keys);
            }
            a.small(&note, r.x, r.bottom() - foot * 0.8, r.w, a.c.soft, Side::Left);
        });
    }

    fn cover(&mut self, a: &Act, layer: &Layer, r: Rect) {
        let canvas = a.p.canvas;
        let art = self.art(a);
        // Pictures for print are made once for each size.
        let side = (r.w.max(r.h) * canvas.pixels()).clamp(160.0, 1400.0) as u32;
        let tones = (a.goal.paper, a.goal.ink, a.goal.second);
        let form = layer.form;
        let name =
            key((form, Arc::as_ptr(&art) as usize, if form == 4 { side } else { 0 }, format!("{tones:?}")));
        let picture = kept(&mut self.pictures, name, || {
            let (dark, light) = if a.goal.dark {
                (a.goal.paper, a.goal.ink)
            } else {
                (a.goal.ink, a.goal.paper.mix(Color::WHITE, 0.3))
            };
            let made = match form {
                1 => colours::two_tones(&art, Color::rgb(10, 10, 11), Color::rgb(240, 238, 233)),
                2 => {
                    let light = if a.goal.second.luminance() > dark.luminance() + 0.15 {
                        a.goal.second
                    } else {
                        light
                    };
                    colours::two_tones(
                        &art,
                        if a.goal.dark { a.goal.paper.mix(Color::BLACK, 0.6) } else { dark },
                        light,
                    )
                }
                4 => colours::half_tone(&art, side, (side as f32 / 130.0).max(4.0), a.goal.paper, a.goal.ink),
                _ => return canvas.make_picture(art.width, art.height, &art.data),
            };
            canvas.make_picture(made.width, made.height, &made.data)
        });
        let Some(picture) = picture else { return };
        if form == 3 {
            let side = r.w.min(r.h);
            let round = Rect::new(r.x + (r.w - side) / 2.0, r.y + (r.h - side) / 2.0, side, side);
            return canvas.picture(&picture, round, side / 2.0, 1.0);
        }
        // The part of it where most is to be seen.
        let (x, y, w, h) = colours::focus(&art, r.w / r.h.max(1.0));
        let whole = Rect::new(r.x - x / w * r.w, r.y - y / h * r.h, r.w / w, r.h / h);
        // A print is square already.
        canvas.part(&picture, if form == 4 { r } else { whole }, r, 0.0, 1.0);
        if form == 4 {
            // The light falls off towards the words.
            let ground = a.c.paper;
            let stops =
                [(0.0, ground), (0.25, ground.fade(0.82)), (0.75, ground.fade(0.0)), (1.0, ground.fade(0.0))];
            let (w, h) = (a.p.area.w, a.p.area.h);
            if r.w >= w * 0.95 && r.h < h * 0.95 {
                canvas.gradient(r.inset(-1.0), 0.0, &stops, (0.0, r.bottom()), (0.0, r.y));
            } else if r.right() >= w * 0.98 && r.h > h * 0.5 {
                canvas.gradient(r.inset(-2.0), 0.0, &stops, (r.x, 0.0), (r.right(), 0.0));
            }
        }
    }

    /// Draws something solid. Returns false if this PC cannot do that.
    fn solid(&mut self, a: &Act, index: u32, layer: &Layer, r: Rect, ink: Color) -> bool {
        if self.flat {
            return false;
        }
        if self.room.is_none() {
            match Room::new(a.p.canvas) {
                Ok(room) => self.room = Some(room),
                Err(error) => {
                    eprintln!("mochi-desktop: solid things are drawn flat: {error}");
                    self.flat = true;
                    return false;
                }
            }
        }
        if a.p.is_untimed() && layer.kind.sings() {
            let page = Layer { kind: Kind::Lyric, form: 0, most: 0, ..layer.clone() };
            let safe = a.p.safe;
            let edge = safe.h * 0.08;
            self.page(
                a,
                &page,
                Rect::new(safe.x + edge, safe.y + edge, safe.w - edge * 2.0, safe.h * 0.80),
                ink,
            );
            return true;
        }
        match layer.kind {
            Kind::Letters => self.standing(a, index, layer, r, ink),
            Kind::Space => self.space(a, index, layer, r, ink),
            Kind::Record | Kind::Slab => self.object(a, index, layer, r),
            Kind::Land => self.land(a, index, layer, r),
            _ => self.body(a, index, layer, r, ink),
        }
        true
    }

    /// Things may throw their shadow over the edge of their place, so the picture is larger
    /// than that, with everything in it where it was.
    fn scene(&mut self, a: &Act, index: u32, r: Rect, studio: &Studio, things: &[Thing]) {
        let wide = a.around(r);
        let mut studio = *studio;
        studio.angle = 2.0 * ((studio.angle / 2.0).tan() * wide.h / r.h).atan();
        let (r, studio) = (wide, &studio);
        // Millions of pixels, for all solid layers together. Many PCs have no graphics
        // memory of their own.
        let (most, samples) = match a.p.quality {
            Quality::Low => (0.7, 2),
            Quality::Balanced => (1.6, 4),
            Quality::High => (2.4, 4),
            Quality::Most => (3.7, 4),
        };
        let count = a.p.piece.seen().filter(|layer| layer.kind.is_solid()).count().max(1);
        let most = most * 1e6 * self.tempo.2.clamp(0.3, 1.0) / count as f32;
        if let Some(room) = &mut self.room {
            a.p.canvas.try_make(|| room.draw(a.p.canvas, index, r, studio, things, most, samples));
        }
    }

    /// The words of a set as bodies, one for each row or for each word with a time.
    fn bodies(&mut self, a: &Act, layer: &Layer, set: &Set, name: u64) -> Rc<Vec<Body>> {
        let thick = f32::from(layer.depth) / 100.0;
        let room = &self.room;
        let how = How::of(layer, false, a.pace, &a.p.design.font, a.p.area.h);
        kept(&mut self.bodies, key((name, layer.depth)), || {
            let room = room.as_ref()?;
            let mut made = Vec::new();
            for row in &set.rows {
                let (depth, edge) = (row.size * 0.30 * thick, row.size * 0.011);
                let mut add = |block: &mochi_paint::Block, x: f32, start| -> Option<()> {
                    let solid = a.p.canvas.try_make(|| a.p.res.solid(block, depth, edge))?;
                    let mesh = a.p.canvas.try_make(|| room.mesh(&solid))?;
                    let at = (x + block.width / 2.0 - set.w / 2.0, set.h / 2.0 - row.y - block.height / 2.0);
                    made.push(Body { mesh, at, start });
                    Some(())
                };
                if row.parts.is_empty() {
                    add(&row.block, row.x, None)?;
                    continue;
                }
                for part in &row.parts {
                    let letters = how.lettering(row.size);
                    let leading = row.block.height / row.size.max(1.0);
                    let block =
                        a.p.canvas
                            .try_make(|| a.p.res.wrapped(&part.text, 1e6, Align::Left, &letters, leading))?;
                    add(&block, row.x + part.at.x, Some(part.start))?;
                }
            }
            Some(Rc::new(made))
        })
        .unwrap_or_default()
    }

    /// The line as a building.
    fn standing(&mut self, a: &Act, index: u32, layer: &Layer, r: Rect, ink: Color) {
        // Old and new are never there together, so one scene is enough.
        let old = a.turn.going > 0.0 && a.turn.last.is_some();
        let Some(at) = (if old { a.turn.last } else { a.turn.shown }) else {
            let place = Rect::new(a.p.safe.x + a.p.safe.w * 0.08, r.y, a.p.safe.w * 0.84, r.h);
            return self.pause(a, place, ink);
        };
        let Some(bits) = a.line(at) else { return };
        // Turned letters need some air around them.
        let inner = Rect::new(0.0, 0.0, r.w * 0.86, r.h * 0.84);
        let set = self.set(a, layer, &bits, inner);
        let Some(set) = &*set else { return };
        self.say(layer.kind, &a.text(at), set);
        let name = key((
            format!("{bits:?}{:?}{:?}{}", layer.font, layer.side, layer.weight),
            layer.air,
            layer.form,
            layer.capitals,
            r.w as u32,
            r.h as u32,
        ));
        let bodies = self.bodies(a, layer, set, name);
        let (come, alpha) = if old { (1.0, a.turn.going) } else { (a.turn.come, a.turn.coming) };
        let moves = a.p.moves();
        // Each line is seen from a slightly other place, and the camera settles as it comes.
        let side = if at % 2 == 0 { 1.0 } else { -0.35 };
        let sway = if moves.far > 0.0 { 1.0 } else { 0.0 };
        let turn = f32::from(layer.view.0) * if sway > 0.0 { side } else { 1.0 };
        let settle = moves.far * 0.35 * (1.0 - glide(come));
        let angle = 0.46f32;
        let mut studio = a.studio(layer);
        studio.angle = angle;
        studio.far = r.h / 2.0 / (angle / 2.0).tan();
        studio.around = (turn + settle).to_radians();
        studio.above = f32::from(layer.view.1).to_radians();
        studio.floor = -set.h / 2.0 + set.rows.last().map_or(0.0, |row| row.size * 0.20);
        studio.shadow = if a.c.dark { 0.7 } else { 0.42 };
        let grown = 0.12 + 0.88 * glide(come);
        let lit = |start: Option<f64>| match start {
            Some(start) if !old => moves.light(a.p.now, start),
            _ => 1.0,
        };
        let things: Vec<Thing> = bodies
            .iter()
            .map(|body| Thing {
                mesh: &body.mesh,
                at: [body.at.0, body.at.1, 0.0],
                turn: [0.0; 3],
                // It grows out of the page as it comes.
                size: [1.0, 1.0, grown],
                material: a.material(layer.stuff, a.c.paper.mix(ink, 0.30 + 0.70 * lit(body.start))),
                skin: None,
            })
            .collect();
        a.p.canvas.faded(a.around(r), alpha, || self.scene(a, index, r, &studio, &things));
    }

    /// The verse as a room: this line in front, the next ones further back.
    fn space(&mut self, a: &Act, index: u32, layer: &Layer, r: Rect, ink: Color) {
        let Some(lyrics) = a.p.lyrics else { return };
        let at = a.turn.shown.unwrap_or_else(|| a.p.upcoming());
        let sung = a.turn.shown.is_some();
        let go = if sung { glide(a.turn.come) } else { 0.0 };
        let place = at as f32 - 1.0 + go;
        let (deep, moves) = (r.h * 0.95, a.p.moves());
        let mut all: Vec<(Rc<Vec<Body>>, usize, f32)> = Vec::new();
        let from = if go < 1.0 { at.saturating_sub(1) } else { at };
        for (line, words) in lyrics.lines.iter().enumerate().take(at + 5).skip(from) {
            let bits = bits_of(words);
            let set = self.set_as(a, layer, &bits, (r.w * 0.84, r.h * 0.44), false, Some(r.h * 0.21));
            let Some(set) = &*set else { continue };
            if line == at {
                self.say(layer.kind, &a.text(at), set);
            }
            let name = key((
                format!("{bits:?}{:?}{}", layer.font, layer.weight),
                layer.air,
                layer.capitals,
                r.w as u32,
                r.h as u32,
                "space",
            ));
            all.push((self.bodies(a, layer, set, name), line, set.h));
        }
        let angle = 0.62f32;
        let mut studio = a.studio(layer);
        studio.angle = angle;
        studio.far = r.h / 2.0 / (angle / 2.0).tan();
        let sway = if moves.far > 0.0 { 1.0 } else { 0.0 };
        let side = |line: usize| if line.is_multiple_of(2) { -1.0 } else { 1.0 };
        let lean = side(at.saturating_sub(1)) + (side(at) - side(at.saturating_sub(1))) * go;
        studio.around = (f32::from(layer.view.0) * (1.0 + 0.4 * lean * sway) * 0.7).to_radians();
        studio.above = f32::from(layer.view.1).to_radians();
        let mut things = Vec::new();
        // Those at the back first.
        // Further back means smaller, so each line is laid on the one before it as it is seen.
        let small = |far: f32| 1.0 / (1.0 + far.max(0.0) * deep / studio.far);
        let laid = |front: i64, line: usize| {
            let high = |line: i64| {
                all.iter().find(|(_, known, _)| *known as i64 == line).map_or(r.h * 0.2, |(_, _, h)| *h)
            };
            let mut y = -r.h * 0.17;
            if (line as i64) < front {
                return y - r.h * 0.4;
            }
            for at in front + 1..=line as i64 {
                let far = (at - front) as f32;
                y += (high(at - 1) * small(far - 1.0) + high(at) * small(far)) * 0.54 + r.h * 0.015;
            }
            y
        };
        for (bodies, line, _) in all.iter().rev() {
            let far = *line as f32 - place;
            let (before, now) = (laid(at as i64 - 1, *line), laid(at as i64, *line));
            let up = (before + (now - before) * go) / small(far);
            // `far` is 1 for the line that comes and 0 when it is there.
            let near = (1.0 - far.abs()).clamp(0.0, 1.0);
            let passed = (-far).clamp(0.0, 1.0);
            let quiet = (0.62 - 0.17 * (far - 1.0).max(0.0)).max(0.10);
            for body in bodies.iter() {
                let lit = match body.start {
                    Some(start) if *line == at && sung => 0.45 + 0.55 * moves.light(a.p.now, start),
                    _ => 1.0,
                };
                let strong = (quiet * 0.72 + (1.0 - quiet * 0.72) * near) * lit;
                let mut color = a.c.paper.mix(ink, strong);
                if passed > 0.0 {
                    color = ink.fade((1.0 - passed * 2.4).max(0.0));
                }
                if color.a == 0 {
                    continue;
                }
                things.push(Thing {
                    mesh: &body.mesh,
                    at: [
                        body.at.0 + side(*line) * r.w * 0.05 * far.clamp(0.0, 1.0) - passed * r.w * 0.3,
                        body.at.1 + up,
                        -far * deep,
                    ],
                    turn: [0.0; 3],
                    size: [1.0; 3],
                    material: a.material(layer.stuff, color),
                    skin: None,
                });
            }
        }
        self.scene(a, index, r, &studio, &things);
        if !sung {
            let safe = a.p.safe;
            self.pause(a, Rect::new(safe.x + safe.w * 0.08, safe.y, safe.w * 0.84, safe.h * 1.5), ink);
        }
    }

    fn skin(&mut self, pixels: &Arc<Pixels>) -> Option<Rc<Skin>> {
        let room = self.room.as_ref()?;
        kept(&mut self.skins, Arc::as_ptr(pixels) as usize as u64, || {
            room.skin(pixels.width, pixels.height, &pixels.data).ok().map(Rc::new)
        })
    }

    fn mesh(&mut self, name: &str, make: impl FnOnce() -> Solid) -> Option<Rc<Vec<Body>>> {
        let room = self.room.as_ref()?;
        kept(&mut self.bodies, key(name), || {
            let mesh = room.mesh(&make()).ok()?;
            Some(Rc::new(vec![Body { mesh, at: (0.0, 0.0), start: None }]))
        })
    }

    /// The artwork as something to hold: a sleeve with its record, or a thick slab.
    fn object(&mut self, a: &Act, index: u32, layer: &Layer, r: Rect) {
        let mut art = self.art(a);
        let slab = layer.kind == Kind::Slab;
        if !slab && art.width != art.height {
            // Records have square sleeves, whatever the artwork is.
            art = match &self.cut {
                Some((from, cut)) if Arc::ptr_eq(from, &art) => cut.clone(),
                _ => {
                    let cut = Arc::new(colours::square(&art));
                    self.cut = Some((art, cut.clone()));
                    cut
                }
            };
        }
        // The sides of the picture, so that it is not stretched.
        let aspect = (art.width as f32 / art.height.max(1) as f32).clamp(0.5, 2.0);
        let (w, h) = if aspect >= 1.0 { (1.0, 1.0 / aspect) } else { (aspect, 1.0) };
        let depth = if slab { 0.12 } else { 0.022 } * f32::from(layer.depth) / 100.0;
        let Some(skin) = self.skin(&art) else { return };
        let sleeve = self.mesh(&format!("sleeve{w}{h}{depth}"), || Solid::block(w, h, depth));
        let disc = self.mesh("disc", || {
            let line = [(0.0, 0.004), (0.485, 0.004), (0.49, 0.0), (0.485, -0.004), (0.0, -0.004)];
            Solid::turned(&line, 128, true)
        });
        let label =
            self.mesh("label", || Solid::turned(&[(0.0, 0.0062), (0.165, 0.0062), (0.165, 0.0)], 72, true));
        let hole = self.mesh("hole", || Solid::turned(&[(0.0, 0.0066), (0.011, 0.0066)], 24, true));
        let (Some(sleeve), Some(disc), Some(label), Some(hole)) = (sleeve, disc, label, hole) else { return };
        let position = a.p.playing.map_or(0.0, Playing::position) as f32;
        let moves = a.p.moves();
        let mut studio = a.studio(layer);
        studio.angle = 0.42;
        studio.around = f32::from(layer.view.0).to_radians();
        studio.above = f32::from(layer.view.1).to_radians();
        studio.floor = -h / 2.0 - 0.02;
        studio.shadow = if a.c.dark { 0.75 } else { 0.45 };
        studio.mirror = slab;
        if slab {
            // The artwork lights the place it is in.
            studio.color = Color::WHITE.mix(a.c.accent, 0.38);
        }
        let mut things = Vec::new();
        let black = Material { grooves: 520.0, ..Material::new(Color::rgb(13, 13, 15), 0.0, 0.30) };
        let mut wide = w;
        if !slab {
            // It slides out of its sleeve when the song begins.
            let out = if moves.far > 0.0 { glide(position / 1.4) } else { 1.0 };
            let alone = layer.form == 1;
            let x = if alone { 0.0 } else { 0.10 + 0.36 * out };
            // A turn takes 1.8 seconds, as on a record player. Only when much may move.
            let spin = if a.p.spins() { -(position % 1.8) / 1.8 * std::f32::consts::TAU } else { 0.35 };
            let z = if alone { 0.0 } else { -0.006 };
            let turn = [std::f32::consts::FRAC_PI_2, 0.0, 0.0];
            let mut round = |mesh, material, skin| {
                // Around its own axis first, then upright.
                things.push(Thing {
                    mesh,
                    at: [x, 0.0, z],
                    turn: [turn[0], 0.0, spin],
                    size: [1.0; 3],
                    material,
                    skin,
                });
            };
            round(&disc[0].mesh, black, None);
            round(&label[0].mesh, Material::new(Color::WHITE, 0.0, 0.75), Some(&*skin));
            round(&hole[0].mesh, Material::new(Color::rgb(6, 6, 7), 0.0, 0.9), None);
            wide = if alone { 1.0 } else { w + 0.50 };
        }
        if slab || layer.form == 0 {
            let at = if slab { [0.0; 3] } else { [-0.14, 0.0, 0.0] };
            let paper = Material::new(Color::rgb(232, 229, 222), 0.0, if slab { 0.22 } else { 0.62 });
            things.push(Thing {
                mesh: &sleeve[0].mesh,
                at,
                turn: [0.0; 3],
                size: [1.0; 3],
                material: paper,
                skin: Some(&*skin),
            });
        }
        studio.to = [if slab || layer.form == 1 { 0.0 } else { 0.15 }, if slab { -0.06 } else { 0.0 }, 0.0];
        // Far enough to see all of it, in both directions.
        let high = h.max(1.0) * if slab { 1.42 } else { 1.30 };
        let need = high.max(wide * 1.22 * r.h / r.w);
        studio.far = need / 2.0 / (studio.angle / 2.0f32).tan();
        self.scene(a, index, r, &studio, &things);
    }

    /// Sculptures. They stand still without sound.
    fn body(&mut self, a: &Act, index: u32, layer: &Layer, r: Rect, ink: Color) {
        let heard = a.p.heard.filter(|heard| !heard.is_silent());
        let part = |i: usize| heard.map_or(0.35, |heard| heard.parts[i]);
        let mut studio = a.studio(layer);
        studio.angle = 0.5;
        studio.around = (f32::from(layer.view.0) + 24.0).to_radians();
        studio.above = (f32::from(layer.view.1) + 16.0).to_radians();
        studio.shadow = if a.c.dark { 0.7 } else { 0.42 };
        let other = a.material(layer.stuff, a.c.second);
        let main = a.material(layer.stuff, ink);
        let mut things: Vec<Thing> = Vec::new();
        let whole: Vec<Rc<Vec<Body>>>;
        match layer.form {
            0 => {
                // Three rings in each other, for deep, middle and high sounds.
                let sizes = [(1.0, 0.13), (0.70, 0.10), (0.44, 0.08)];
                whole = sizes
                    .iter()
                    .filter_map(|(r, t)| self.mesh(&format!("ring{r}"), || Solid::ring(*r, *t, 36)))
                    .collect();
                for (i, body) in whole.iter().enumerate() {
                    let tilt = 0.35 + 1.5 * part(i) * a.p.moves().far.min(10.0) / 10.0;
                    let lean = [0.4, -0.5, 0.9][i];
                    let material = if i == 1 { other } else { main };
                    things.push(Thing {
                        mesh: &body[0].mesh,
                        at: [0.0, 0.12, 0.0],
                        turn: [tilt, 0.0, lean],
                        size: [1.0; 3],
                        material,
                        skin: None,
                    });
                }
                (studio.floor, studio.far) = (-1.05, 5.2);
            }
            1 => {
                // A column for two bands each: a spectrum that you could walk around.
                let one = self.mesh("column", || {
                    let mut block = Solid::block(1.0, 1.0, 1.0);
                    block.shift([0.0, 0.5, 0.0]);
                    block
                });
                whole = one.into_iter().collect();
                let count = BANDS / 2;
                for i in 0..count {
                    let tall = heard.map_or(0.02, |heard| {
                        0.02 + 1.5 * (part_of(heard.db[i * 2]) + part_of(heard.db[i * 2 + 1])) / 2.0
                    });
                    let Some(body) = whole.first() else { break };
                    let x = (i as f32 - (count - 1) as f32 / 2.0) * 0.15;
                    let material = if i % 5 == 0 { other } else { main };
                    things.push(Thing {
                        mesh: &body[0].mesh,
                        at: [x, -0.8, 0.0],
                        turn: [0.0; 3],
                        size: [0.105, tall, 0.34],
                        material,
                        skin: None,
                    });
                }
                (studio.floor, studio.far, studio.to) = (-0.8, 5.6, [0.0, -0.1, 0.0]);
            }
            2 => {
                // An arcade that goes on into the depth.
                let one = self.mesh("arch", || {
                    let (faces, lines) = arch(1.5, 1.7, 0.95);
                    Solid::extruded(&faces, &lines, 0.26, 0.006)
                });
                whole = one.into_iter().collect();
                for i in 0..5u8 {
                    let Some(body) = whole.first() else { break };
                    let material = if i % 2 == 1 { other } else { main };
                    let at = [0.0, -0.85, 1.0 - 0.72 * f32::from(i)];
                    things.push(Thing {
                        mesh: &body[0].mesh,
                        at,
                        turn: [0.0; 3],
                        size: [1.0; 3],
                        material,
                        skin: None,
                    });
                }
                things.reverse();
                (studio.floor, studio.far) = (-0.85, 5.8);
            }
            _ => {
                let one = self.mesh("step", || Solid::block(1.0, 1.0, 1.0));
                whole = one.into_iter().collect();
                for i in 0..9u8 {
                    let Some(body) = whole.first() else { break };
                    let up = f32::from(i);
                    let high = 0.17 * (up + 1.0);
                    let at = [-0.95 + 0.235 * up, -0.85 + high / 2.0, 0.0];
                    let material = if i == 8 { other } else { main };
                    things.push(Thing {
                        mesh: &body[0].mesh,
                        at,
                        turn: [0.0; 3],
                        size: [0.235, high, 0.95],
                        material,
                        skin: None,
                    });
                }
                (studio.floor, studio.far) = (-0.85, 5.4);
            }
        }
        // Narrow stages need more distance.
        studio.far *= (1.05 * r.h / r.w).max(1.0);
        self.scene(a, index, r, &studio, &things);
    }

    /// The last ten seconds as a landscape: deep sounds at the left, now in front.
    fn land(&mut self, a: &Act, index: u32, layer: &Layer, r: Rect) {
        const ROWS: usize = 48;
        let mut heights = vec![0.0f32; BANDS * ROWS];
        if let Some(heard) = a.p.heard {
            for row in 0..ROWS {
                let back = (ROWS - 1 - row) * PAST / ROWS;
                let Some(bands) = heard.past.len().checked_sub(1 + back).and_then(|i| heard.past.get(i))
                else {
                    continue;
                };
                for (band, strong) in bands.iter().enumerate() {
                    // The edges of the map are level, so that it reads as a block of land.
                    let edge = (band.min(BANDS - 1 - band) as f32 / 1.5).min(1.0);
                    heights[row * BANDS + band] = strong.powf(1.25) * 0.62 * edge;
                }
            }
        }
        let Some(room) = self.room.as_ref() else { return };
        let Ok(mesh) = room.mesh(&Solid::land(&heights, BANDS, 2.6, 1.9)) else { return };
        let mut studio = a.studio(layer);
        (studio.angle, studio.floor) = (0.42, -0.02);
        studio.around = f32::from(layer.view.0).to_radians();
        studio.above = f32::from(layer.view.1).to_radians();
        studio.to = [0.0, 0.10, 0.0];
        studio.far = 4.6 * (1.85 * r.h / r.w).max(1.0);
        let ground = match a.p.heard {
            Some(_) => a.c.paper.mix(a.c.accent, if a.c.dark { 0.42 } else { 0.72 }),
            None => a.c.paper.mix(a.c.ink, 0.06),
        };
        let material = Material { grooves: -9.0, ..Material::new(ground, 0.0, 0.7) };
        let thing = Thing { mesh: &mesh, at: [0.0; 3], turn: [0.0; 3], size: [1.0; 3], material, skin: None };
        self.scene(a, index, r, &studio, &[thing]);
        // The scale is written where the edges of the land are seen.
        let label = |at: [f32; 3], text: &str, side: Side| {
            if r.h < a.small * 14.0 {
                return;
            }
            let (x, y) = studio.seen(at, r.w / r.h);
            a.small(text, r.x + x * r.w, r.y + y * r.h + a.small * 0.4, 0.0, a.c.soft, side);
        };
        label([-1.3, 0.0, 0.98], "45 Hz", Side::Middle);
        label([1.3, 0.0, 0.98], "14 kHz", Side::Middle);
        label([0.0, 0.0, 0.98], if a.p.heard.is_some() { "now" } else { "not measured" }, Side::Middle);
        label([1.36, 0.0, -0.95], "9.6 s ago", Side::Left);
    }
}

fn mix(from: Colours, to: Colours, part: f32) -> Colours {
    let part = glide(part);
    let one = |a: Color, b: Color| a.mix(b, part);
    Colours {
        paper: one(from.paper, to.paper),
        ink: one(from.ink, to.ink),
        soft: one(from.soft, to.soft),
        accent: one(from.accent, to.accent),
        second: one(from.second, to.second),
        dark: if part < 0.5 { from.dark } else { to.dark },
    }
}

impl Play<'_> {
    fn moves(&self) -> Moves {
        Moves::of(self.piece.motion, self.still)
    }

    fn is_untimed(&self) -> bool {
        self.lyrics.is_some_and(|lyrics| lyrics.sync == Sync::None && !lyrics.lines.is_empty())
    }

    /// A record only turns if much may move and the song runs.
    fn spins(&self) -> bool {
        self.piece.motion == super::Motion::Expressive && !self.still
    }

    fn names(&self) -> (String, String) {
        self.playing.map_or(("Nothing is playing".to_owned(), String::new()), |playing| {
            let title = if playing.track.title.trim().is_empty() { "Untitled" } else { &playing.track.title };
            (title.to_owned(), playing.track.artist.clone())
        })
    }

    /// The line that comes next.
    fn upcoming(&self) -> usize {
        let Some(lyrics) = self.lyrics else { return 0 };
        lyrics.lines.partition_point(|line| line.start <= self.now)
    }

    /// The one place where the clock becomes a line. No layer works this out for itself.
    fn turn(&self) -> Turn {
        let moves = self.moves();
        let none = Turn { shown: None, last: None, rest: None, come: 1.0, going: 0.0, coming: 0.0 };
        let Some(lyrics) = self.lyrics.filter(|l| !l.lines.is_empty() && l.sync != Sync::None) else {
            return none;
        };
        let lines = &lyrics.lines;
        let Some(at) = lyrics.line_at(self.now + moves.lead) else {
            return Turn { rest: Some((0.0, lines[0].start)), ..none };
        };
        // A line stays until the next one comes, unless nothing is sung for long.
        let breaks = |at: usize| {
            let next = lines.get(at + 1).map_or(f64::MAX, |next| next.start - moves.lead);
            next - lines[at].leave() > BREAK
        };
        let (line, pause) = (&lines[at], breaks(at));
        if pause && self.now >= line.leave() {
            return Turn { rest: lines.get(at + 1).map(|next| (line.leave(), next.start)), ..none };
        }
        let come = moves.come(self.now, line.start);
        let stay = if pause { moves.stay(self.now, line.leave()) } else { 1.0 };
        let last = at.checked_sub(1).filter(|at| !breaks(*at));
        let (going, coming) = Moves::swap(come);
        Turn {
            shown: Some(at),
            last,
            rest: None,
            come,
            going: if last.is_some() { going } else { 0.0 },
            coming: if last.is_some() { coming } else { come } * stay,
        }
    }

    /// Seconds of the song until `time`, as time on the clock.
    fn wait(&self, time: f64) -> Next {
        let Some(playing) = self.playing.filter(|playing| playing.runs()) else { return Next::Never };
        let rate = playing.clock.speed().max(0.01);
        Next::After((((time - self.now) / rate) as f32).max(0.004))
    }

    /// Between two changes nothing is drawn at all.
    fn wake(&self) -> Next {
        let runs = self.playing.is_some_and(Playing::runs);
        let mut next = Next::Never;
        if !runs {
            return next;
        }
        let moves = self.moves();
        if let Some(lyrics) = self.lyrics.filter(|l| l.sync != Sync::None && !l.lines.is_empty()) {
            let mut span = |from: f64, length: f64| {
                if self.now < from {
                    next = next.sooner(self.wait(from));
                } else if self.now < from + length + 0.02 {
                    next = next.sooner(Next::Frame);
                }
            };
            let first = lyrics.line_at(self.now + moves.lead).unwrap_or(0);
            for line in lyrics.lines.iter().skip(first).take(2) {
                span(line.start - moves.lead - moves.leave, moves.leave);
                span(line.start - moves.lead, moves.line);
                let leave = line.leave();
                span(leave - moves.leave, moves.leave + moves.line);
                for word in line.words.iter().filter(|_| line.timed) {
                    span(word.start, moves.word);
                }
            }
        }
        if let Some(heard) = self.heard.filter(|_| self.piece.measures()) {
            let tick = if heard.is_silent() { 0.12 } else { self.quality.tick() };
            let tick = if self.still { 0.25 } else { tick };
            next = next.sooner(if tick > 0.0 { Next::After(tick) } else { Next::Frame });
        }
        if self.turn().rest.is_some_and(|(from, until)| until - from > 2.5) {
            next = next.sooner(Next::After(0.1));
        }
        let position = self.playing.map_or(0.0, Playing::position);
        for layer in self.piece.seen() {
            match layer.kind {
                // The next full second.
                Kind::Number if layer.form == 1 || self.lyrics.is_none() => {
                    next = next.sooner(Next::After((1.0 - position.fract() as f32).max(0.02)));
                }
                Kind::Progress => next = next.sooner(Next::After(0.25)),
                Kind::Record if self.spins() => next = next.sooner(Next::After(0.033)),
                // The record is on its way out of the sleeve.
                Kind::Record if position < 1.5 && moves.far > 0.0 => next = next.sooner(Next::Frame),
                _ => {}
            }
        }
        next
    }
}

/// What all layers of one picture have in common.
struct Act<'a> {
    p: &'a Play<'a>,
    c: Colours,
    /// The colours when the change of the song is over. Pictures are made with these.
    goal: Colours,
    seed: usize,
    turn: Turn,
    pace: Option<f32>,
    format: Format,
    /// The size of small type on this stage.
    small: f32,
    /// Nothing lies behind it.
    bare: bool,
    /// There are no lyrics.
    quiet: bool,
}

impl Act<'_> {
    fn place(&self, layer: &Layer) -> Rect {
        let [x, y, w, h] = layer.on(self.format).map(|v| f32::from(v) / 1000.0);
        let (area, safe) = (self.p.area, self.p.safe);
        // What touches an edge of the stage goes to the edge of the screen. Everything else
        // stays clear of the taskbar.
        let edge = |v: f32, from: f32, size: f32, whole: f32| match v {
            v if v <= 0.0 => v * size,
            v if v >= 1.0 => whole + (v - 1.0) * size,
            v => from + v * size,
        };
        let (left, right) = (edge(x, safe.x, safe.w, area.w), edge(x + w, safe.x, safe.w, area.w));
        let (top, bottom) = (edge(y, safe.y, safe.h, area.h), edge(y + h, safe.y, safe.h, area.h));
        let mut r = Rect::new(left, top, (right - left).max(1.0), (bottom - top).max(1.0));
        // A rule stays a rule on a small stage.
        if layer.kind == Kind::Block && layer.form == 1 {
            (r.w, r.h) = (r.w.max(1.0), r.h.max(1.0));
        }
        r
    }

    /// The place of a layer with room for shadows, and with the same middle.
    fn around(&self, r: Rect) -> Rect {
        let half = |from: f32, size: f32, stage: f32| {
            let middle = from + size / 2.0;
            middle.max(stage - middle).clamp(size * 0.5, size * 0.85)
        };
        let (w, h) = (half(r.x, r.w, self.p.area.w), half(r.y, r.h, self.p.area.h));
        Rect::new(r.x + r.w / 2.0 - w, r.y + r.h / 2.0 - h, w * 2.0, h * 2.0)
    }

    fn drawn(&self, r: Rect) -> Drawn<'_> {
        let moves = match self.p.piece.motion {
            _ if self.p.still => 0.0,
            super::Motion::Subtle => 0.4,
            super::Motion::Balanced => 0.8,
            super::Motion::Expressive => 1.0,
        };
        Drawn { canvas: self.p.canvas, at: r, colours: &self.c, seed: self.seed, heard: self.p.heard, moves }
    }

    /// A line of the lyrics, in parts that must not be torn. This is the only way to words
    /// for everything that sings.
    fn line(&self, at: usize) -> Option<Vec<Bit>> {
        Some(bits_of(self.p.lyrics?.lines.get(at)?))
    }

    /// The same as plain text.
    fn text(&self, at: usize) -> String {
        let line = self.p.lyrics.and_then(|lyrics| lyrics.lines.get(at));
        line.map_or(String::new(), |line| {
            line.words.iter().map(|word| word.text.as_str()).collect::<String>().trim().to_owned()
        })
    }

    /// Where the line that is sung stands, from 0 to 1.
    fn words(&self) -> Rect {
        let area = self.p.area;
        // With the lines around it.
        let sings =
            self.p.piece.seen().filter(|l| l.kind.leads() || matches!(l.kind, Kind::Before | Kind::Next));
        let all = sings.map(|layer| self.place(layer)).reduce(|a, b| {
            let (x, y) = (a.x.min(b.x), a.y.min(b.y));
            Rect::new(x, y, a.right().max(b.right()) - x, a.bottom().max(b.bottom()) - y)
        });
        let r = all.unwrap_or(area);
        Rect::new(r.x / area.w, r.y / area.h, r.w / area.w, r.h / area.h)
    }

    /// Rows on strips of paper, each laid down by hand.
    fn strips(&self, set: &Set, x: f32, y: f32, ink: Color, part: f32, now: f64) {
        let canvas = self.p.canvas;
        for (index, row) in set.rows.iter().enumerate() {
            let pad = row.size * 0.22;
            let high = set.rows.get(index + 1).map_or(set.h, |next| next.y) - row.y;
            let strip =
                Rect::new(x + row.x - pad, y + row.y + high * 0.03, row.block.width + pad * 2.0, high * 0.94);
            let tilt = [-1.1f32, 0.8, -0.5, 1.2][index % 4].to_radians();
            let (cx, cy) = (strip.x + strip.w / 2.0, strip.y + strip.h / 2.0);
            canvas.turned(cx, cy, tilt, || {
                canvas.fill(strip, 0.0, ink.fade(part));
                let (left, top) = (x + row.x, y + row.y);
                if row.parts.is_empty() || now == f64::MAX {
                    return canvas.block(&row.block, left, top, self.c.paper.fade(part));
                }
                canvas.block(&row.block, left, top, ink.mix(self.c.paper, 0.45).fade(part));
                for word in &row.parts {
                    let light = self.p.moves().light(now, word.start);
                    let clip = Rect::new(left + word.at.x - 2.0, strip.y, word.at.w + 4.0, strip.h);
                    if light > 0.0 {
                        let color = self.c.paper.fade(light * part);
                        canvas.clipped(clip, || canvas.block(&row.block, left, top, color));
                    }
                }
            });
        }
    }

    /// Where set words begin in their place: near the edge of the stage that they are at.
    fn top(&self, layer: &Layer, set: &Set, r: Rect) -> f32 {
        let middle = (r.y + r.h / 2.0) / self.p.area.h;
        if layer.side == Side::Middle || r.h > self.p.area.h * 0.5 {
            (r.h - set.h) / 2.0
        } else if middle > 0.62 && r.h > self.p.area.h * 0.12 {
            r.h - set.h
        } else {
            0.0
        }
    }

    /// Straight on a wallpaper, words bring their own contrast.
    fn readable(&self, draw: impl FnOnce()) {
        if self.bare {
            let shade = if self.c.dark { Color::BLACK.fade(0.6) } else { Color::WHITE.fade(0.7) };
            self.p.canvas.halo(shade, 5.0, draw);
        } else {
            draw();
        }
    }

    /// `now` lights up the words that have been sung, if they have times of their own.
    fn print(&self, set: &Set, x: f32, y: f32, ink: Color, now: Option<f64>) {
        let canvas = self.p.canvas;
        let moves = self.p.moves();
        for row in &set.rows {
            let (left, top) = (x + row.x, y + row.y);
            let Some(now) = now.filter(|_| set.timed) else {
                canvas.block(&row.block, left, top, ink);
                continue;
            };
            let quiet = self.c.paper.mix(ink, 0.42);
            let quiet = if self.bare { ink.fade(0.45) } else { quiet.fade(ink.opacity()) };
            canvas.block(&row.block, left, top, quiet);
            for part in &row.parts {
                let light = moves.light(now, part.start);
                if light > 0.0 {
                    // Letters lean over their own width a little.
                    let extra = row.size * 0.06;
                    let clip = Rect::new(
                        left + part.at.x - extra,
                        top - row.size * 0.2,
                        part.at.w + extra * 2.0,
                        row.size * 1.6,
                    );
                    canvas.clipped(clip, || canvas.block(&row.block, left, top, ink.fade(light)));
                }
            }
        }
    }

    /// One line of small type. `w` is only needed to align it to the right or the middle.
    fn small(&self, text: &str, x: f32, y: f32, w: f32, color: Color, side: Side) {
        let how = mochi_paint::Lettering {
            font: &self.p.design.font,
            size: self.small,
            weight: 500,
            narrow: false,
            spacing: 0.0,
        };
        let make = |text: &str| self.p.canvas.try_make(|| self.p.res.letters(text, &how));
        let Some(mut block) = make(text) else { return };
        if w > 0.0 && block.width > w {
            // It ends with dots where the place ends.
            let count = text.chars().count();
            let mut keep = (count as f32 * w / block.width) as usize;
            loop {
                let short: String = text.chars().take(keep).collect();
                let Some(made) = make(&format!("{}…", short.trim_end_matches([' ', ',', '(']))) else {
                    return;
                };
                block = made;
                if block.width <= w || keep == 0 {
                    break;
                }
                keep -= 1;
            }
        }
        let x = match side {
            Side::Left => x,
            Side::Middle => x + (w - block.width) / 2.0,
            Side::Right => x + w - block.width,
        };
        self.p.canvas.block(&block, x, y, color);
    }

    /// The names in small type, in as many rows as there is room for.
    fn facts(&self, layer: &Layer, r: Rect, ink: Color) {
        let (title, artist) = self.p.names();
        let album = self.p.playing.map(|playing| playing.track.album.clone()).unwrap_or_default();
        let row = self.small * 1.36;
        let count = ((r.h + 2.0) / row).floor().max(1.0) as usize;
        let mut rows: Vec<(String, Color)> = if count == 1 {
            let both = if artist.is_empty() { title } else { format!("{title}, {artist}") };
            vec![(both, ink)]
        } else {
            vec![(title, ink), (artist, self.c.soft), (album, self.c.soft)]
        };
        rows.retain(|(text, _)| !text.trim().is_empty());
        self.p.canvas.clipped(Rect { h: r.h + row, ..r }, || {
            for (index, (text, color)) in rows.into_iter().take(count).enumerate() {
                self.small(&text, r.x, r.y + row * index as f32, r.w, color, layer.side);
            }
        });
    }

    fn number(&self, layer: &Layer) -> String {
        let count = self.p.lyrics.map_or(0, |lyrics| lyrics.lines.len());
        if layer.form == 0 && count > 0 {
            let at = match self.turn.shown {
                Some(at) => at + 1,
                None if self.p.is_untimed() => self.p.page + 1,
                None => self.p.upcoming().max(1),
            };
            return format!("{at:02}/{count:02}");
        }
        let Some(playing) = self.p.playing else { return String::new() };
        let position = clock(playing.position());
        if playing.track.duration > 0.0 {
            format!("{position} / {}", clock(playing.track.duration))
        } else {
            position
        }
    }

    fn progress(&self, r: Rect, ink: Color) {
        let middle = r.y + r.h / 2.0;
        self.p.canvas.fill(Rect::new(r.x, middle - 0.5, r.w, 1.0), 0.0, ink.fade(0.4));
        let Some(playing) = self.p.playing.filter(|playing| playing.track.duration > 0.0) else { return };
        let part = (playing.position() / playing.track.duration).clamp(0.0, 1.0) as f32;
        let thick = (self.small * 0.22).max(2.0);
        self.p.canvas.fill(Rect::new(r.x, middle - thick / 2.0, r.w * part, thick), 0.0, self.c.accent);
    }

    fn studio(&self, layer: &Layer) -> Studio {
        let c = &self.c;
        // The room takes some of the colour of the ground, so that things belong there.
        let base = Studio {
            sky: Color::rgb(150, 156, 168).mix(c.paper, 0.45),
            ground: Color::rgb(30, 30, 36).mix(c.paper, if c.dark { 0.3 } else { 0.42 }),
            ..Studio::default()
        };
        match layer.light {
            Light::Studio => base,
            Light::Low => Studio {
                key: [-1.0, 0.62, 0.78],
                color: if self.p.piece.scheme == Scheme::Grey {
                    Color::WHITE
                } else {
                    Color::rgb(255, 236, 208)
                },
                strength: 4.0,
                fill: 0.42,
                rim: 0.5,
                soft: 0.30,
                ..base
            },
            Light::Noir => Studio {
                key: [1.0, 0.42, 0.18],
                strength: 5.0,
                fill: 0.14,
                rim: 1.6,
                soft: 0.2,
                sky: Color::rgb(64, 64, 72),
                ground: Color::rgb(4, 4, 5),
                ..base
            },
            Light::Even => {
                Studio { key: [0.1, 0.7, 1.0], strength: 1.9, fill: 0.95, rim: 0.3, soft: 1.0, ..base }
            }
        }
    }

    fn material(&self, stuff: Stuff, color: Color) -> Material {
        let alpha = color.opacity();
        let tint = |base: Color, part: f32| base.mix(Color { a: 255, ..color }, part).fade(alpha);
        match stuff {
            Stuff::Ceramic => Material::new(color, 0.0, 0.36),
            Stuff::Chalk => Material::new(color, 0.0, 0.92),
            Stuff::Lacquer => Material::new(color, 0.0, 0.20),
            Stuff::Steel => Material::new(tint(Color::rgb(206, 210, 218), 0.18), 1.0, 0.24),
            Stuff::Gold => Material::new(tint(Color::rgb(222, 176, 98), 0.10), 1.0, 0.28),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::verse::piece::Start;
    use mochi_design::Preferences;

    fn play<'a>(
        canvas: &'a Canvas<'a>,
        res: &'a Resources,
        design: &'a Design,
        piece: &'a Piece,
        lyrics: &'a Arc<Lyrics>,
        playing: &'a Playing,
        now: f64,
    ) -> Play<'a> {
        Play {
            canvas,
            res,
            design,
            piece,
            area: Rect::new(0.0, 0.0, 960.0, 540.0),
            safe: Rect::new(0.0, 0.0, 960.0, 540.0),
            why: Why::Missing,
            wall: None,
            playing: Some(playing),
            lyrics: Some(lyrics),
            now,
            page: 0,
            keys: "",
            trio: None,
            heard: None,
            light: false,
            still: false,
            quality: Quality::Balanced,
            time: 0.0,
        }
    }

    /// The compositions ask the song's clock as every other look does: at its time a line
    /// can be read, never two at once, and none before its time.
    #[test]
    fn lines_come_at_their_time_in_a_composition() {
        let res = Resources::new().expect("graphics");
        let design = Preferences::default().resolve(true);
        let png = mochi_paint::PngWriter::new().expect("graphics");
        let text = "[00:10.00]one\n[00:12.00]two\n[00:30.00]three";
        let lyrics = Arc::new(Lyrics::parse(text, 60.0));
        let playing = crate::verse::sample_song(0.0);
        png.pixels(&res, (64, 64), |target| {
            let canvas = Canvas::begin(target, &res, &design)?;
            for start in Start::ALL {
                let mut piece = start.piece();
                for motion in super::super::Motion::ALL {
                    piece.motion = *motion;
                    let turn = |now: f64| play(&canvas, &res, &design, &piece, &lyrics, &playing, now).turn();
                    assert_eq!(
                        (turn(2.0).shown, turn(2.0).rest),
                        (None, Some((0.0, 10.0))),
                        "before the first line"
                    );
                    let at = turn(10.0);
                    assert_eq!(at.shown, Some(0));
                    assert!(at.coming >= 0.6, "{motion:?}: {}", at.coming);
                    let next = turn(12.0);
                    assert_eq!(next.shown, Some(1));
                    assert!(next.coming >= 0.7 && next.going == 0.0, "{motion:?} {next:?}");
                    assert_eq!(turn(11.7).shown, Some(0), "not before its time");
                    for step in 0..400 {
                        let turn = turn(9.0 + f64::from(step) * 0.06);
                        assert!(turn.going * turn.coming < 0.05, "two at once: {turn:?}");
                    }
                    // The song goes on for long without words.
                    assert!(turn(26.0).shown.is_none() && turn(26.0).rest.is_some(), "in a break");
                    assert_eq!(turn(30.0).shown, Some(2));
                }
            }
            canvas.finish()
        })
        .expect("draws");
    }

    /// The name of a song once stood in the place of its lyric, as large as the screen,
    /// because nothing was sung yet or no lyrics were found. That can never happen again:
    /// whatever sings shows a line of the lyrics, or nothing.
    #[test]
    fn a_title_never_stands_in_the_place_of_the_lyric() {
        let res = Resources::new().expect("graphics");
        let design = Preferences::default().resolve(true);
        let png = mochi_paint::PngWriter::new().expect("graphics");
        let text = "[00:10.00]first words of the song\n[00:12.00]<00:12.00>and <00:12.50>more <00:13.50>\n[00:40.00]after a while";
        let timed = Arc::new(Lyrics::parse(text, 60.0));
        let plain = Arc::new(Lyrics::parse("first words of the song\nand more\nafter a while", 60.0));
        let known = ["first words of the song", "and more", "after a while"];
        let mut playing = crate::verse::sample_song(0.0);
        (playing.track.title, playing.track.artist) = ("Khwab".into(), "Somebody".into());
        png.pixels(&res, (96, 54), |target| {
            let canvas = Canvas::begin(target, &res, &design)?;
            for start in Start::ALL {
                let piece = start.piece();
                // Before the first line, in it, in a word, in a long break, at the end.
                for now in [2.0, 9.99, 10.4, 12.6, 25.0, 41.0, 300.0] {
                    for lyrics in [&timed, &plain] {
                        let mut props = Props::default();
                        props.draw(&play(&canvas, &res, &design, &piece, lyrics, &playing, now));
                        for (kind, text, _) in &props.said {
                            let sung = known.contains(&text.as_str())
                                || (*kind == Kind::Fragment && known.iter().any(|line| line.contains(text)));
                            assert!(!kind.sings() || sung, "{start:?} at {now}: {kind:?} shows {text:?}");
                        }
                        let leads: Vec<_> = props.said.iter().filter(|(kind, ..)| kind.leads()).collect();
                        // In a break these two show what comes, and that is of the song too.
                        let looks_ahead =
                            piece.seen().any(|layer| matches!(layer.kind, Kind::Space | Kind::Verse));
                        let pause = Arc::ptr_eq(lyrics, &timed) && [2.0, 25.0, 300.0].contains(&now);
                        assert!(leads.is_empty() == pause || looks_ahead, "{start:?} {now}");
                        // The lyric is the largest thing that can be read.
                        let large = leads.iter().map(|(.., size)| *size).fold(0.0, f32::max);
                        for (kind, text, size) in props.said.iter().filter(|(kind, ..)| !kind.sings()) {
                            assert!(
                                leads.is_empty() || *size < large,
                                "{start:?}: {kind:?} {text:?} is larger"
                            );
                        }
                    }
                }
                // No lyrics at all, for any reason.
                for why in [Why::Off, Why::Searching, Why::Missing, Why::Instrumental, Why::Offline] {
                    let mut props = Props::default();
                    let show = play(&canvas, &res, &design, &piece, &timed, &playing, 20.0);
                    props.draw(&Play { lyrics: None, why, ..show });
                    assert!(props.said.iter().all(|(kind, ..)| !kind.sings()), "{start:?} {why:?}");
                }
            }
            canvas.finish()
        })
        .expect("draws");
    }

    #[test]
    fn nothing_is_drawn_between_two_changes_and_the_next_one_is_not_missed() {
        let res = Resources::new().expect("graphics");
        let design = Preferences::default().resolve(true);
        let png = mochi_paint::PngWriter::new().expect("graphics");
        let lyrics = Arc::new(Lyrics::parse("[00:10.00]one\n[00:14.00]two\n[00:18.00]three", 60.0));
        let playing = crate::verse::sample_song(0.0);
        png.pixels(&res, (64, 64), |target| {
            let canvas = Canvas::begin(target, &res, &design)?;
            let piece = Start::Pure.piece();
            let at = |now: f64| play(&canvas, &res, &design, &piece, &lyrics, &playing, now).wake();
            assert_eq!(at(14.05), Next::Frame);
            let Next::After(wait) = at(11.5) else { panic!("draws while nothing changes") };
            let moves = Moves::of(piece.motion, false);
            assert!(f64::from(wait) <= 2.5 - moves.lead + 0.01 && wait > 0.5, "{wait}");
            canvas.finish()
        })
        .expect("draws");
    }

    #[test]
    fn the_pace_comes_from_times_and_not_from_guesses() {
        let slow = "[00:00.00]la la la\n[00:05.00]la la la\n[00:10.00]la la la\n[00:15.00]x";
        assert!(pace(&Lyrics::parse(slow, 60.0)).is_some_and(|pace| pace < 1.0));
        assert_eq!(pace(&Lyrics::parse("no times\nat all\nof any kind", 60.0)), None);
    }
}
