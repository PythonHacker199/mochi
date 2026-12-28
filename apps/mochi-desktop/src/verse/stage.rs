//! Draws a composition.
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
use super::piece::{Format, Kind, Layer, Light, Piece, Scheme, Side, Stuff};
use super::shapes::{Drawn, arch};
use super::style::{Moves, glide};
use crate::apps::Pixels;
use crate::colors::Trio;
use crate::media::Playing;
use crate::player::{Next, clock};
use crate::sound::{BANDS, Heard, PAST, part_of};

/// So much is kept of what was set and built.
const KEPT: usize = 48;
/// A new song's colours and artwork take so many seconds to come.
const CHANGE: f32 = 0.7;

/// Everything that a composition is made from.
#[derive(Clone, Copy)]
pub struct Play<'a> {
    pub canvas: &'a Canvas<'a>,
    pub res: &'a Resources,
    pub design: &'a Design,
    pub piece: &'a Piece,
    pub area: Rect,
    pub playing: Option<&'a Playing>,
    pub lyrics: Option<&'a Arc<Lyrics>>,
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

/// Which words are shown now, and how far they have come.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Turn {
    shown: Option<Words>,
    /// The words before, while they go.
    last: Option<Words>,
    /// From 0 to 1; more than half at the time of the line.
    come: f32,
    going: f32,
    coming: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Words {
    Line(usize),
    /// The name of the song: before the first line, in long breaks, and without lyrics.
    Name,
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
        let goal = Colours::of(p.piece.scheme, p.trio, seed, p.light);
        let (colours, changing) = self.colours(goal, p);
        let known = p.lyrics.map(|lyrics| Arc::as_ptr(lyrics) as usize).unwrap_or(0);
        if self.pace.is_none_or(|(of, _)| of != known) {
            self.pace = Some((known, p.lyrics.and_then(|lyrics| pace(lyrics))));
        }
        let (canvas, area) = (p.canvas, p.area);
        let act = Act {
            p,
            c: colours,
            seed,
            turn: p.turn(),
            pace: self.pace.and_then(|(_, pace)| pace),
            format: Format::of(area.w, area.h),
            small: (area.h.min(area.w * 0.9) * 0.024).clamp(10.5, 22.0),
            // In small type it is only a note, and the name may be shown large as well.
            named: p.piece.seen().any(|l| l.kind == Kind::Title && (l.most == 0 || l.most >= 30)),
        };
        let mut next = if changing { Next::Frame } else { Next::Never };
        canvas.clipped(area, || {
            self.ground(&act);
            canvas.placed(area.x, area.y, 1.0, || {
                for (index, layer) in p.piece.layers.iter().enumerate().filter(|(_, l)| !l.hidden) {
                    let r = act.place(layer);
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
        next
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
        match a.p.piece.scheme {
            Scheme::Clear => {}
            Scheme::Cover => {
                canvas.fill(area, 0.0, a.c.paper);
                let art = self.art(a);
                let soft = kept(&mut self.pictures, key(("soft", Arc::as_ptr(&art) as usize)), || {
                    let soft = crate::art::backdrop(&art);
                    canvas.make_picture(soft.width, soft.height, &soft.data)
                });
                if let Some(soft) = soft {
                    canvas.picture(&soft, area, 0.0, 0.9);
                }
                // Dark enough for white words on any artwork.
                canvas.fill(area, 0.0, a.c.paper.fade(0.52));
            }
            _ => canvas.fill(area, 0.0, a.c.paper),
        }
    }

    /// The artwork, or a sleeve made for the song.
    fn art(&mut self, a: &Act) -> Arc<Pixels> {
        if let Some(art) = a.p.playing.and_then(|playing| playing.art.clone()) {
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
            Kind::Next => self.next_line(a, layer, r, ink),
            Kind::Verse => self.verse(a, layer, r, ink),
            Kind::Title | Kind::Artist | Kind::Text => {
                let text = match layer.kind {
                    Kind::Title => a.p.names().0,
                    Kind::Artist => a.p.names().1,
                    _ => layer.words.clone(),
                };
                if let Some(set) = &*self.set(a, layer, &bits(&text), r) {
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

    fn lyric(&mut self, a: &Act, layer: &Layer, r: Rect, ink: Color) {
        if a.p.is_untimed() {
            return self.page(a, layer, r, ink);
        }
        let far = a.p.moves().far * (a.p.area.h / 540.0);
        a.readable(|| {
            if let Some(last) = a.turn.last.filter(|_| a.turn.going > 0.0)
                && let Some(bits) = a.bits(last)
                && let Some(set) = &*self.set(a, layer, &bits, r)
            {
                let y = r.y + a.top(layer, set, r) - far * a.turn.come;
                a.print(set, r.x, y, ink.fade(a.turn.going), Some(f64::MAX));
            }
            if let Some(shown) = a.turn.shown
                && let Some(bits) = a.bits(shown)
                && let Some(set) = &*self.set(a, layer, &bits, r)
            {
                let y = r.y + a.top(layer, set, r) + far * (1.0 - a.turn.come);
                a.print(set, r.x, y, ink.fade(a.turn.coming), Some(a.p.now));
            }
        });
    }

    fn next_line(&mut self, a: &Act, layer: &Layer, r: Rect, ink: Color) {
        let Some(lyrics) = a.p.lyrics.filter(|_| !a.p.is_untimed()) else { return };
        let next = match a.turn.shown {
            Some(Words::Line(at)) => at + 1,
            _ => a.p.upcoming(),
        };
        let Some(line) = lyrics.lines.get(next) else { return };
        // Without its own times: it is not sung yet.
        let bits: Vec<Bit> = bits_of(line).into_iter().map(|bit| Bit { start: None, ..bit }).collect();
        if let Some(set) = &*self.set(a, layer, &bits, r) {
            let part = if matches!(a.turn.shown, Some(Words::Line(_))) { a.turn.come } else { 1.0 };
            a.readable(|| a.print(set, r.x, r.y + a.top(layer, set, r), ink.fade(part), None));
        }
    }

    /// The line in a column with its neighbours. The column moves on by one line.
    fn verse(&mut self, a: &Act, layer: &Layer, r: Rect, ink: Color) {
        let Some(lyrics) = a.p.lyrics.filter(|lyrics| !lyrics.lines.is_empty()) else {
            return self.lyric(a, layer, r, ink);
        };
        if a.p.is_untimed() {
            return self.page(a, layer, r, ink);
        }
        let at = match a.turn.shown {
            Some(Words::Line(at)) => at,
            // After the last line it stays there.
            _ => a.p.upcoming().min(lyrics.lines.len() - 1),
        };
        let most = (r.h * 0.15).max(12.0);
        let gap = most * 0.42;
        let go = if at == 0 { 1.0 } else { glide(a.turn.come) };
        let canvas = a.p.canvas;
        let one = |props: &mut Self, index: usize| {
            let bits = bits_of(&lyrics.lines[index]);
            props.set_as(a, layer, &bits, (r.w, r.h * 0.5), false, Some(most))
        };
        canvas.clipped(r, || {
            a.readable(|| {
                let first = at.saturating_sub(3);
                let mut heights = Vec::new();
                for index in first..=at {
                    heights.push((*one(self, index)).as_ref().map_or(0.0, |set| set.h) + gap);
                }
                let above = |count: usize| heights[..count].iter().sum::<f32>();
                let count = at - first;
                // From where the line before stood to where this one stands.
                let before = above(count.saturating_sub(1));
                let shift = before + (above(count) - before) * go;
                let mut y = r.y + r.h * 0.34 - shift;
                for index in first..lyrics.lines.len().min(at + 8) {
                    let set = one(self, index);
                    let Some(set) = &*set else { continue };
                    let light = match index {
                        i if i == at => a.turn.come,
                        i if i + 1 == at => 1.0 - a.turn.come,
                        _ => 0.0,
                    };
                    let color = a.c.soft.mix(ink, light).fade(0.5 + 0.5 * light);
                    let time = if index == at { Some(a.p.now) } else { None };
                    a.print(set, r.x, y, color, time);
                    y += set.h + gap;
                    if y > r.bottom() {
                        break;
                    }
                }
            });
        });
    }

    /// Lyrics without times: a page to read, that the person turns.
    fn page(&mut self, a: &Act, layer: &Layer, r: Rect, ink: Color) {
        let Some(lyrics) = a.p.lyrics else { return };
        let first = a.p.page.min(lyrics.lines.len().saturating_sub(1));
        let most = (r.h / 8.0).clamp(12.0, 44.0);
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
        let tones = (a.c.paper, a.c.ink, a.c.second);
        let form = layer.form;
        let name =
            key((form, Arc::as_ptr(&art) as usize, if form == 4 { side } else { 0 }, format!("{tones:?}")));
        let picture = kept(&mut self.pictures, name, || {
            let (dark, light) =
                if a.c.dark { (a.c.paper, a.c.ink) } else { (a.c.ink, a.c.paper.mix(Color::WHITE, 0.3)) };
            let made = match form {
                1 => colours::two_tones(&art, Color::rgb(10, 10, 11), Color::rgb(240, 238, 233)),
                2 => {
                    let light =
                        if a.c.second.luminance() > dark.luminance() + 0.15 { a.c.second } else { light };
                    colours::two_tones(
                        &art,
                        if a.c.dark { a.c.paper.mix(Color::BLACK, 0.6) } else { dark },
                        light,
                    )
                }
                4 => colours::half_tone(&art, side, (side as f32 / 130.0).max(4.0), a.c.paper, a.c.ink),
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
        canvas.picture(&picture, r, 0.0, 1.0);
        if form == 4 {
            // The light falls off towards the words.
            let ground = a.c.paper;
            let stops =
                [(0.0, ground), (0.25, ground.fade(0.82)), (0.75, ground.fade(0.0)), (1.0, ground.fade(0.0))];
            let (w, h) = (a.p.area.w, a.p.area.h);
            if r.w >= w * 0.95 {
                canvas.gradient(r.inset(-1.0), 0.0, &stops, (0.0, r.bottom()), (0.0, r.y));
            } else if r.right() >= w * 0.98 && r.h > h * 0.5 {
                canvas.gradient(r.inset(-1.0), 0.0, &stops, (r.x, 0.0), (r.right(), 0.0));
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
            let edge = r.h * 0.08;
            self.page(a, &page, Rect::new(r.x + edge, r.y + edge, r.w - edge * 2.0, r.h * 0.80), ink);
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
        let most = most * 1e6 / count as f32;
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
        let Some(words) = (if old { a.turn.last } else { a.turn.shown }) else { return };
        let Some(bits) = a.bits(words) else { return };
        // Turned letters need some air around them.
        let inner = Rect::new(0.0, 0.0, r.w * 0.86, r.h * 0.84);
        let set = self.set(a, layer, &bits, inner);
        let Some(set) = &*set else { return };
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
        let side = if let Words::Line(at) = words { if at % 2 == 0 { 1.0 } else { -0.35 } } else { 1.0 };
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
        let Some(lyrics) = a.p.lyrics.filter(|lyrics| !lyrics.lines.is_empty()) else {
            return self.standing(a, index, layer, r, ink);
        };
        let at = match a.turn.shown {
            Some(Words::Line(at)) => at,
            _ => a.p.upcoming(),
        };
        let sung = matches!(a.turn.shown, Some(Words::Line(_)));
        let go = if sung { glide(a.turn.come) } else { 0.0 };
        let place = at as f32 - 1.0 + go;
        let (deep, moves) = (r.h * 0.95, a.p.moves());
        let mut all: Vec<(Rc<Vec<Body>>, usize, f32)> = Vec::new();
        let from = if go < 1.0 { at.saturating_sub(1) } else { at };
        for (line, words) in lyrics.lines.iter().enumerate().take(at + 5).skip(from) {
            let bits = bits_of(words);
            let set = self.set_as(a, layer, &bits, (r.w * 0.76, r.h * 0.40), false, Some(r.h * 0.19));
            let Some(set) = &*set else { continue };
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

    fn turn(&self) -> Turn {
        let moves = self.moves();
        let name = |come: f32, stay: f32| Turn {
            shown: Some(Words::Name),
            last: None,
            come,
            going: 0.0,
            coming: come * stay,
        };
        let Some(lyrics) = self.lyrics.filter(|l| !l.lines.is_empty() && l.sync != Sync::None) else {
            return name(1.0, 1.0);
        };
        let lines = &lyrics.lines;
        // The name goes before a line comes, so that they are never there together.
        let until = |at: usize| lines.get(at).map_or(f64::MAX, |line| line.start - moves.lead);
        let Some(at) = lyrics.line_at(self.now + moves.lead) else {
            return name(1.0, moves.stay(self.now, until(0)));
        };
        let line = &lines[at];
        let leave = line.leave();
        let pause = until(at + 1) - leave > 4.0;
        if pause && self.now >= leave {
            // A long break: the name of the song comes back.
            return name(moves.come(self.now, leave + moves.lead), moves.stay(self.now, until(at + 1)));
        }
        let come = moves.come(self.now, line.start);
        let follows = lines.get(at + 1).is_some_and(|next| next.start - leave < 0.5);
        let stay = if follows { 1.0 } else { moves.stay(self.now, leave) };
        // The line before is only still there if there was no break after it.
        let before = at.checked_sub(1).filter(|at| line.start - lines[*at].leave() < 0.5);
        let (going, coming) = Moves::swap(come);
        Turn {
            shown: Some(Words::Line(at)),
            last: before.map(Words::Line),
            come,
            going: if before.is_some() { going } else { 0.0 },
            coming: if before.is_some() { coming } else { come } * stay,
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
    seed: usize,
    turn: Turn,
    pace: Option<f32>,
    format: Format,
    /// The size of small type on this stage.
    small: f32,
    /// A layer shows the title already.
    named: bool,
}

impl Act<'_> {
    fn place(&self, layer: &Layer) -> Rect {
        let [x, y, w, h] = layer.on(self.format).map(|v| f32::from(v) / 1000.0);
        let (sw, sh) = (self.p.area.w, self.p.area.h);
        let mut r = Rect::new(x * sw, y * sh, w * sw, h * sh);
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

    /// The words to show, in parts that must not be torn.
    fn bits(&self, words: Words) -> Option<Vec<Bit>> {
        match words {
            Words::Line(at) => Some(bits_of(self.p.lyrics?.lines.get(at)?)),
            Words::Name if self.named => None,
            Words::Name => Some(bits(&self.p.names().0)),
        }
    }

    /// Where set words begin in their place: near the edge of the stage that they are at.
    fn top(&self, layer: &Layer, set: &Set, r: Rect) -> f32 {
        let middle = (r.y + r.h / 2.0) / self.p.area.h;
        if layer.side == Side::Middle || r.h > self.p.area.h * 0.6 {
            (r.h - set.h) / 2.0
        } else if middle > 0.62 && r.h > self.p.area.h * 0.12 {
            r.h - set.h
        } else {
            0.0
        }
    }

    /// Straight on a wallpaper, words bring their own contrast.
    fn readable(&self, draw: impl FnOnce()) {
        if self.p.piece.scheme == Scheme::Clear {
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
            let quiet =
                if self.p.piece.scheme == Scheme::Clear { ink.fade(0.45) } else { quiet.fade(ink.opacity()) };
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
                Some(Words::Line(at)) => at + 1,
                _ if self.p.is_untimed() => self.p.page + 1,
                _ => self.p.upcoming(),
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
                    assert_eq!(turn(2.0).shown, Some(Words::Name), "before the first line");
                    let at = turn(10.0);
                    assert_eq!(at.shown, Some(Words::Line(0)));
                    assert!(at.coming >= 0.6, "{motion:?}: {}", at.coming);
                    let next = turn(12.0);
                    assert_eq!(next.shown, Some(Words::Line(1)));
                    assert!(next.coming >= 0.7 && next.going == 0.0, "{motion:?} {next:?}");
                    assert_eq!(turn(11.7).shown, Some(Words::Line(0)), "not before its time");
                    for step in 0..400 {
                        let turn = turn(9.0 + f64::from(step) * 0.06);
                        assert!(turn.going * turn.coming < 0.05, "two at once: {turn:?}");
                    }
                    // The song goes on for long without words.
                    assert_eq!(turn(26.0).shown, Some(Words::Name), "in a break");
                    assert_eq!(turn(30.0).shown, Some(Words::Line(2)));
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
