//! Compositions in the gallery: the library, and the canvas where they are made.
//!
//! The canvas works on a draft. Nothing on the desktop changes until the person uses it,
//! and every step can be taken back.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use mochi_design::tokens::Text;
use mochi_music::Lyrics;
use mochi_paint::{Align, Picture, Rect};

use super::{MAIN, MAST, Next, SIZE, Stage, Studio, WIDE};
use crate::media::{Playing, Words};
use crate::menu::Choice;
use crate::touch::{Action, Touch};
use crate::verse::piece::{
    Back, Font, Format, Ink, Kind, Layer, Light, MOST as MOST_LAYERS, Piece, Place, Scheme, Shape, Side,
    Start, Stuff,
};
use crate::verse::stage::{Play, Props, Why};
use crate::verse::{self, Change, Motion, Quality, Room, Work};

/// Where a composition on the canvas comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Source {
    /// The one that is in use, or was last.
    #[default]
    Used,
    Start(Start),
    /// A theme of the person, by number.
    Mine(usize),
}

/// One step on the canvas. Numbers are steps and not values, so holding on to a button
/// never jumps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stroke {
    Open(Source),
    Choose(Option<usize>),
    Undo,
    Redo,
    Guides,
    /// Show the elements that can be added, or stop.
    Adding,
    Format(Format),
    Add(Kind),
    Remove,
    Double,
    Forward,
    Back,
    Hide(usize),
    /// The layer, or all of it, as it was in the ready-made piece.
    AsItCame,
    Scheme(Scheme),
    Shape(Shape),
    Behind(Back),
    /// How solid what lies behind is.
    Ground(i16),
    Motion(Motion),
    Form(u8),
    Ink(Ink),
    Font(Font),
    Room(Room),
    Side(Side),
    Capitals,
    Stuff(Stuff),
    Light(Light),
    Weight(i16),
    Size(i16),
    Air(i16),
    Solid(i16),
    Turn(i16),
    Depth(i16),
    Around(i8),
    Above(i8),
}

/// More steps than this cannot be taken back.
const MOST: usize = 100;
/// The distance at which something snaps, and the size of a handle, in DIPs.
const NEAR: f32 = 6.0;
const HANDLE: f32 = 8.0;
/// The board on the page.
const BOARD: (f32, f32) = (568.0, 319.5);

struct Held {
    index: usize,
    /// Which edges move: -1 for left or upper, 1 for right or lower. Both 0 to move it all.
    edges: (i8, i8),
    /// Where it was taken, in thousandths.
    from: (f32, f32),
    place: Place,
    before: Piece,
    moved: bool,
}

#[derive(Default)]
pub struct Easel {
    pub draft: Option<Piece>,
    pub source: Source,
    pub chosen: Option<usize>,
    pub format: Format,
    pub changed: bool,
    pub adding: bool,
    pub no_guides: bool,
    past: Vec<Piece>,
    future: Vec<Piece>,
    /// How many steps behind the present the saved state is. `None` if it is gone.
    steps: Option<usize>,
    held: Option<Held>,
    /// Lines that say why something snapped: upright or not, and where in thousandths.
    lines: Vec<(bool, f32)>,
    /// Where the canvas was drawn.
    board: Rect,
    live: Props,
    /// The library as pictures.
    shots: HashMap<u64, Picture>,
    shooting: Props,
}

/// A new layer, where it is easy to find.
fn fresh(kind: Kind) -> Layer {
    let (place, form): (Place, u8) = match kind {
        Kind::Block => ([80, 500, 840, 4], 1),
        Kind::Progress => ([80, 900, 840, 30], 0),
        Kind::Facts => ([60, 860, 500, 90], 0),
        Kind::Number => ([700, 860, 240, 80], 0),
        Kind::Cover => ([360, 250, 280, 498], 0),
        Kind::Shapes => ([200, 60, 600, 880], 0),
        Kind::Wheel => ([340, 220, 320, 569], 0),
        kind if kind.measures() && !kind.is_solid() => ([80, 600, 840, 260], 0),
        kind if kind.is_solid() => ([100, 60, 800, 880], 0),
        _ => ([80, 360, 840, 280], 0),
    };
    let mut layer = Layer::new(kind, place);
    layer.form = form;
    if kind == Kind::Text {
        layer.words = "Your own words".to_owned();
    }
    if kind.is_solid() {
        (layer.light, layer.view) = (Light::Low, (-18, 8));
    }
    layer
}

impl Easel {
    pub fn forget(&mut self) {
        self.live.forget();
        self.shooting.forget();
        self.shots.clear();
    }

    /// The canvas always has something on it.
    fn follow(&mut self, stage: &Stage) {
        if let Source::Mine(index) = self.source
            && stage.music.mine.get(index).is_none_or(|saved| saved.stage.is_none())
        {
            (self.source, self.draft) = (Source::Used, None);
        }
        let options = &stage.settings.verse;
        // What is held is not a change yet, but it must not jump back either.
        let used = self.source == Source::Used && !self.changed && self.held.is_none();
        if self.draft.is_none() || (used && options.stage.is_some() && self.draft != options.stage) {
            let mine = |index: usize| stage.music.mine.get(index).and_then(|saved| saved.stage.clone());
            let piece = match self.source {
                Source::Used => options.stage.clone().unwrap_or_default(),
                Source::Start(start) => start.piece(),
                Source::Mine(index) => mine(index).unwrap_or_default(),
            };
            self.put(piece);
        }
        let count = self.draft.as_ref().map_or(0, |draft| draft.layers.len());
        self.chosen = self.chosen.filter(|index| *index < count);
    }

    pub fn open(&mut self, source: Source) {
        let old = std::mem::take(self);
        *self = Self { source, no_guides: old.no_guides, shots: old.shots, ..Self::default() };
        if let Source::Start(start) = source {
            self.put(start.piece());
        }
    }

    /// Something new is on the canvas, as it was saved.
    fn put(&mut self, piece: Piece) {
        self.format = piece.shape.size().map_or(Format::Wide, |(w, h)| Format::of(w, h));
        self.draft = Some(piece);
        self.settle();
    }

    /// The theme it came from has another number now, or is gone.
    pub fn belongs_to(&mut self, mine: Option<usize>) {
        self.source = match (mine, &self.draft) {
            (Some(index), _) => Source::Mine(index),
            (None, Some(draft)) => {
                // What is on the canvas is not lost, only not saved anywhere.
                (self.steps, self.changed) = (None, true);
                Source::Start(draft.from)
            }
            (None, None) => Source::Used,
        };
    }

    fn keep(&mut self, before: Piece) {
        // The saved state was one of the steps that can only be done again, and those go.
        if self.steps.is_some_and(|steps| steps > self.past.len()) {
            self.steps = None;
        }
        self.past.push(before);
        if self.past.len() > MOST {
            self.past.remove(0);
            self.steps = self.steps.and_then(|steps| steps.checked_sub(1));
        }
        self.future.clear();
        self.compare();
    }

    fn compare(&mut self) {
        self.changed = self.steps != Some(self.past.len());
    }

    /// What is there now was used or saved.
    pub fn settle(&mut self) {
        self.steps = Some(self.past.len());
        self.changed = false;
    }

    fn undo(&mut self) {
        if let Some(before) = self.past.pop() {
            self.future.extend(self.draft.replace(before));
            self.compare();
        }
    }

    fn redo(&mut self) {
        if let Some(after) = self.future.pop() {
            self.past.extend(self.draft.replace(after));
            self.compare();
        }
    }

    /// The words of the chosen layer were typed.
    pub fn write(&mut self, words: String) {
        self.change(|layer| layer.words = words);
    }

    pub fn words(&self) -> Option<String> {
        let layer = self.draft.as_ref()?.layers.get(self.chosen?)?;
        (layer.kind == Kind::Text).then(|| layer.words.clone())
    }

    fn change(&mut self, change: impl FnOnce(&mut Layer)) {
        let Some((draft, index)) = self.draft.as_mut().zip(self.chosen) else { return };
        let before = draft.clone();
        if let Some(layer) = draft.layers.get_mut(index) {
            change(layer);
        }
        draft.tame();
        if *draft != before {
            self.keep(before);
        }
    }

    pub fn stroke(&mut self, stroke: Stroke) {
        match stroke {
            Stroke::Open(source) => return self.open(source),
            Stroke::Choose(index) => return (self.chosen, self.adding) = (index, false),
            Stroke::Undo => return self.undo(),
            Stroke::Redo => return self.redo(),
            Stroke::Guides => return self.no_guides = !self.no_guides,
            Stroke::Adding => return self.adding = !self.adding,
            Stroke::Format(format) => return self.format = format,
            _ => {}
        }
        let step = |value: u16, by: i16, from: u16, to: u16| value.saturating_add_signed(by).clamp(from, to);
        match stroke {
            Stroke::Form(form) => return self.change(|l| l.form = form),
            Stroke::Ink(ink) => return self.change(|l| l.ink = ink),
            Stroke::Font(font) => return self.change(|l| (l.font, l.weight) = (font, 0)),
            Stroke::Room(room) => return self.change(|l| l.room = room),
            Stroke::Side(side) => return self.change(|l| l.side = side),
            Stroke::Capitals => return self.change(|l| l.capitals = !l.capitals),
            Stroke::Stuff(stuff) => return self.change(|l| l.stuff = stuff),
            Stroke::Light(light) => return self.change(|l| l.light = light),
            Stroke::Weight(by) => {
                return self
                    .change(|l| l.weight = step(if l.weight == 0 { 500 } else { l.weight }, by, 100, 900));
            }
            Stroke::Size(by) => {
                return self.change(|l| {
                    // Beyond the largest there is "as large as the place allows", and back.
                    l.most = match (l.most, by) {
                        (0, by) if by > 0 => 0,
                        (0, _) => 400,
                        (most, by) if most >= 400 && by > 0 => 0,
                        (most, by) => step(most, by.signum() * (most as i16 / 8).max(2), 16, 400),
                    };
                });
            }
            Stroke::Air(by) => return self.change(|l| l.air += by),
            Stroke::Solid(by) => return self.change(|l| l.solid = step(l.solid.into(), by, 5, 100) as u8),
            Stroke::Turn(by) => return self.change(|l| l.turn += by),
            Stroke::Depth(by) => return self.change(|l| l.depth = step(l.depth.into(), by, 10, 250) as u8),
            Stroke::Around(by) => return self.change(|l| l.view.0 = l.view.0.saturating_add(by)),
            Stroke::Above(by) => return self.change(|l| l.view.1 = l.view.1.saturating_add(by)),
            _ => {}
        }
        let Some(draft) = &mut self.draft else { return };
        let before = draft.clone();
        let count = draft.layers.len();
        match (stroke, self.chosen) {
            (Stroke::Scheme(scheme), _) => draft.scheme = scheme,
            (Stroke::Shape(shape), _) => {
                draft.shape = shape;
                self.format = shape.size().map_or(self.format, |(w, h)| Format::of(w, h));
            }
            (Stroke::Behind(back), _) => draft.back = Some(back),
            (Stroke::Ground(by), _) => draft.ground = step(draft.ground.into(), by, 20, 100) as u8,
            (Stroke::Motion(motion), _) => draft.motion = motion,
            (Stroke::Hide(index), _) => {
                if let Some(layer) = draft.layers.get_mut(index) {
                    layer.hidden = !layer.hidden;
                }
            }
            (Stroke::Add(kind), _) if count < MOST_LAYERS => {
                draft.layers.push(fresh(kind));
                (self.chosen, self.adding) = (Some(count), false);
            }
            (Stroke::Double, Some(index)) if count < MOST_LAYERS => {
                let mut copy = draft.layers[index].clone();
                let [x, y, w, h] = copy.on(self.format);
                copy.put(self.format, [x + 20, y + 20, w, h]);
                draft.layers.insert(index + 1, copy);
                self.chosen = Some(index + 1);
            }
            (Stroke::Remove, Some(index)) => {
                draft.layers.remove(index);
                self.chosen = None;
            }
            (Stroke::Forward, Some(index)) if index + 1 < count => {
                draft.layers.swap(index, index + 1);
                self.chosen = Some(index + 1);
            }
            (Stroke::Back, Some(index)) if index > 0 => {
                draft.layers.swap(index, index - 1);
                self.chosen = Some(index - 1);
            }
            (Stroke::AsItCame, None) => *draft = draft.from.piece(),
            (Stroke::AsItCame, Some(index)) => {
                // The layer of the same kind, counted in the same way.
                let kind = draft.layers[index].kind;
                let number = draft.layers[..index].iter().filter(|layer| layer.kind == kind).count();
                let mut all = draft.from.piece().layers.into_iter().filter(|layer| layer.kind == kind);
                if let Some(first) = all.nth(number) {
                    draft.layers[index] = first;
                }
            }
            _ => {}
        }
        draft.tame();
        if *draft != before {
            self.keep(before);
        }
    }

    /// From the window to thousandths of the stage.
    fn on_stage(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let b = self.board;
        ((x - b.x) / b.w.max(1.0) * 1000.0, (y - b.y) / b.h.max(1.0) * 1000.0)
    }

    fn on_board(&self, [x, y, w, h]: Place) -> Rect {
        let b = self.board;
        let part = |v: i16, room: f32| f32::from(v) / 1000.0 * room;
        Rect::new(b.x + part(x, b.w), b.y + part(y, b.h), part(w, b.w), part(h, b.h))
    }

    /// The smallest layer at this place, because large ones lie behind everything.
    fn under(&self, at: (f32, f32)) -> Option<usize> {
        let draft = self.draft.as_ref()?;
        let here =
            draft.layers.iter().enumerate().filter(|(_, layer)| !layer.hidden).filter_map(|(i, layer)| {
                let place = layer.on(self.format);
                // Fine rules need a little help.
                let r = self.on_board(place);
                let r = Rect::new(r.x - 3.0, r.y - 3.0, r.w + 6.0, r.h + 6.0);
                r.contains(at.0, at.1).then_some((i, r.w * r.h))
            });
        here.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(index, _)| index)
    }

    /// The handles around the chosen layer, and which edges they move.
    fn handles(r: Rect) -> [((f32, f32), (i8, i8)); 8] {
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        [
            ((r.x, r.y), (-1, -1)),
            ((r.right(), r.y), (1, -1)),
            ((r.x, r.bottom()), (-1, 1)),
            ((r.right(), r.bottom()), (1, 1)),
            ((cx, r.y), (0, -1)),
            ((cx, r.bottom()), (0, 1)),
            ((r.x, cy), (-1, 0)),
            ((r.right(), cy), (1, 0)),
        ]
    }

    /// Takes hold of a layer or one of its handles. Returns false if there is nothing.
    pub fn grab(&mut self, at: (f32, f32)) -> bool {
        let Some(draft) = &self.draft else { return false };
        let around = self.board.inset(-HANDLE);
        if !around.contains(at.0, at.1) {
            return false;
        }
        let place = |index: usize| draft.layers.get(index).map(|layer| layer.on(self.format));
        let chosen = self.chosen.and_then(|index| Some((index, place(index)?)));
        let grip = chosen.and_then(|(index, place)| {
            let near = |(x, y): (f32, f32)| (x - at.0).abs() < HANDLE && (y - at.1).abs() < HANDLE;
            let handle = Self::handles(self.on_board(place)).into_iter().find(|(spot, _)| near(*spot));
            handle.map(|(_, edges)| (index, place, edges))
        });
        let grip = grip
            // The chosen one can be moved even where a smaller one lies on it.
            .or_else(|| {
                let (index, place) = chosen?;
                self.on_board(place).contains(at.0, at.1).then_some((index, place, (0, 0)))
            })
            .or_else(|| {
                let index = self.under(at)?;
                Some((index, place(index)?, (0, 0)))
            });
        let Some((index, place, edges)) = grip else {
            self.chosen = None;
            return false;
        };
        (self.chosen, self.adding) = (Some(index), false);
        let before = draft.clone();
        self.held = Some(Held { index, edges, from: self.on_stage(at), place, before, moved: false });
        true
    }

    /// Moves what is held. Returns whether something changed.
    pub fn drag(&mut self, at: (f32, f32)) -> bool {
        let now = self.on_stage(at);
        let Some(held) = &self.held else { return false };
        let (dx, dy) = (now.0 - held.from.0, now.1 - held.from.1);
        let (index, (ex, ey), [x, y, w, h]) = (held.index, held.edges, held.place);
        // A click is not a move.
        if !held.moved && (dx / 1000.0 * self.board.w).hypot(dy / 1000.0 * self.board.h) < 4.0 {
            return false;
        }
        let [x, y, w, h] = [x, y, w, h].map(f32::from);
        let span = |edge: i8, from: f32, long: f32, by: f32| match edge {
            0 => (from + by, long),
            -1 => (from + by.min(long - 10.0), (long - by).max(10.0)),
            _ => (from, (long + by).max(10.0)),
        };
        // An edge in the middle of a side leaves the other direction as it is.
        let whole = (ex, ey) == (0, 0);
        let (mut x, mut w) = if ex == 0 && !whole { (x, w) } else { span(ex, x, w, dx) };
        let (mut y, mut h) = if ey == 0 && !whole { (y, h) } else { span(ey, y, h, dy) };
        self.lines.clear();
        if !self.no_guides {
            if ex != 0 || whole {
                (x, w) = self.snapped(index, true, ex, (x, w));
            }
            if ey != 0 || whole {
                (y, h) = self.snapped(index, false, ey, (y, h));
            }
        }
        let format = self.format;
        if let Some(draft) = &mut self.draft {
            if let Some(layer) = draft.layers.get_mut(index) {
                layer.put(format, [x, y, w, h].map(|v| v.round().clamp(-2000.0, 2000.0) as i16));
            }
            draft.tame();
        }
        if let Some(held) = &mut self.held {
            held.moved = true;
        }
        true
    }

    /// The nearest edge or middle of the stage or of another layer.
    fn snapped(&mut self, index: usize, upright: bool, edge: i8, (from, long): (f32, f32)) -> (f32, f32) {
        let room = if upright { self.board.w } else { self.board.h };
        let near = NEAR / room.max(1.0) * 1000.0;
        // The margin of the ready-made pieces, and the thirds of the stage.
        let mut lines = vec![0.0, 44.0, 333.3, 500.0, 666.7, 956.0, 1000.0];
        if let Some(draft) = &self.draft {
            let others = draft.layers.iter().enumerate().filter(|(i, layer)| *i != index && !layer.hidden);
            lines.extend(others.flat_map(|(_, layer)| {
                let [x, y, w, h] = layer.on(self.format).map(f32::from);
                let (from, long) = if upright { (x, w) } else { (y, h) };
                [from, from + long / 2.0, from + long]
            }));
        }
        // What may touch a line: the edge that moves, or edges and middle of all of it.
        let own: &[f32] = match edge {
            0 => &[0.0, 0.5, 1.0],
            -1 => &[0.0],
            _ => &[1.0],
        };
        let mut best: Option<(f32, f32)> = None;
        for part in own {
            for line in &lines {
                let by = line - (from + long * part);
                if by.abs() <= near && best.is_none_or(|(old, _)| by.abs() < old.abs()) {
                    best = Some((by, *line));
                }
            }
        }
        let Some((by, line)) = best else { return (from, long) };
        self.lines.push((upright, line));
        match edge {
            0 => (from + by, long),
            -1 => (from + by, (long - by).max(10.0)),
            _ => (from, (long + by).max(10.0)),
        }
    }

    pub fn drop(&mut self, at: Option<(f32, f32)>) -> bool {
        self.lines.clear();
        let Some(held) = self.held.take() else { return false };
        if held.moved {
            self.keep(held.before);
        } else if held.edges == (0, 0) {
            // A click takes the smallest one there, which may lie on the chosen one.
            self.chosen = at.and_then(|at| self.under(at)).or(self.chosen);
        }
        true
    }

    /// With the keyboard, in thousandths.
    pub fn nudge(&mut self, (dx, dy): (i16, i16)) -> bool {
        let format = self.format;
        let some = self.chosen.is_some();
        self.change(|layer| {
            let [x, y, w, h] = layer.on(format);
            layer.put(format, [x + dx, y + dy, w, h]);
        });
        some
    }
}

/// The song that the gallery shows: the one that plays, or a sample.
struct Song<'a> {
    playing: &'a Playing,
    lyrics: &'a Arc<Lyrics>,
}

/// A moment at which a line of a good length is sung.
fn moment(lyrics: &Lyrics) -> f64 {
    let good = |line: &&mochi_music::Line| (3..=7).contains(&line.words.len());
    let line = lyrics.lines.iter().skip(1).find(good).or(lyrics.lines.first());
    // Late enough for all of its words, and early enough that it is still there.
    line.map_or(0.0, |line| (line.leave() - 0.6).max(line.start + 0.05).min(line.start + 3.0))
}

fn key(parts: impl Hash) -> u64 {
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut hash);
    hash.finish()
}

/// How large the stage is that a format is shown on, in DIPs.
fn size_of(format: Format, screen: (f32, f32)) -> (f32, f32) {
    // The immersive screen has the shape of the monitor it is on.
    let size = screen;
    if Format::of(size.0, size.1) == format {
        return size;
    }
    match format {
        Format::Wide => (960.0, 540.0),
        Format::Tall => (560.0, 740.0),
        Format::Band => (1240.0, 340.0),
    }
}

/// As large as it fits into `room`, in the middle.
fn fit((w, h): (f32, f32), room: Rect) -> Rect {
    let scale = (room.w / w).min(room.h / h);
    let (w, h) = (w * scale, h * scale);
    Rect::new(room.x + (room.w - w) / 2.0, room.y + (room.h - h) / 2.0, w, h)
}

impl Studio {
    /// The first page: which of the two MusicVerse is, and the library for the large one.
    pub(super) fn stages(&mut self, stage: &Stage, touch: &mut Touch) -> Next {
        let (canvas, color) = (stage.canvas, &stage.design.theme.color);
        let options = &stage.settings.verse;
        let mut y = MAST + 24.0 - self.scroll;
        let used = options.piece();
        let music = |change: Change| Action::Choose(Choice::Music(change));
        let says = match (used, stage.music.immersive) {
            (Some(_), true) => "The lyrics fill your screen now".to_owned(),
            (Some(piece), false) => format!("Immersive lyrics, with {}", self.piece_name(stage, piece)),
            (None, _) => "The compact player is chosen".to_owned(),
        };
        canvas.text(Rect::new(MAIN, y, WIDE, 30.0), &says, Text::Heading, color.text, Align::Left);
        y += 36.0;
        // One strong button: into the lyrics, or out of them.
        let (label, change) = match stage.music.immersive {
            true => ("Leave (Esc)", Change::Full),
            false => ("Enter immersive lyrics", Change::Full),
        };
        let mut x = MAIN + stage.button(touch, (MAIN, y), label, true, music(change)) + 26.0;
        let mut row: Vec<(&str, Action)> = Vec::new();
        if used.is_some() {
            row.push(("Change it on the canvas", Action::Paint(Stroke::Open(Source::Used))));
            row.push(("Use the compact player", music(Change::Compact)));
        } else {
            row.push(("Choose immersive lyrics", music(Change::Staged)));
        }
        row.push(("Empty canvas", Action::Paint(Stroke::Open(Source::Start(Start::Empty)))));
        for (label, action) in row {
            x += stage.button(touch, (x, y), label, false, action) + 26.0;
        }
        y += 48.0;
        let about = "It fills one screen in front of your apps and leaves the taskbar alone. It never takes the \
                     keyboard. Esc leaves it; the lower edge has the controls.";
        y += canvas.paragraph(MAIN, y, WIDE, about, Text::Body, color.text_secondary) + 22.0;

        let sample = verse::sample_song(0.0);
        let own = self.verse.lyrics.clone();
        let song = song(stage, &sample, &own);
        let gap = 22.0;
        let w = (WIDE - gap) / 2.0;
        // In the shape of the screen that they are for.
        let shape = size_of(Format::Wide, stage.lyric_screen().0);
        let h = (w * shape.1 / shape.0).round();
        let mut next = Next::Never;
        let mut made = 0;
        let mine = stage.music.mine.iter().enumerate();
        let mine = mine.filter_map(|(index, saved)| Some((index, saved, saved.stage.as_ref()?)));
        let ready: Vec<_> = Start::READY.iter().map(|start| (*start, start.piece())).collect();
        let ready = ready.iter().map(|(start, piece)| {
            let change = Change::Stage(*start);
            (Source::Start(*start), change, piece, start.label(), start.about())
        });
        let all: Vec<_> = mine
            .map(|(index, saved, piece)| {
                (Source::Mine(index), Change::Mine(index), piece, &*saved.name, "Yours.")
            })
            .chain(ready)
            .collect();
        for (index, (source, change, piece, name, about)) in all.into_iter().enumerate() {
            if index % 2 == 0 && index > 0 {
                y += h + 78.0;
            }
            let tile = Rect::new(MAIN + (w + gap) * (index % 2) as f32, y, w, h);
            let action = Action::Choose(Choice::Music(change));
            let hover = stage.reach(touch, tile, action);
            if stage.is_seen(tile) {
                let ready = self.shot(stage, &song, piece, tile, made < 1);
                made += usize::from(ready == Some(true));
                if ready.is_none() {
                    canvas.fill(tile, 0.0, color.text.fade(0.06));
                    next = Next::Frame;
                }
                stage.frame(tile, hover > 0.0 || self.is_lit(touch, tile), used == Some(piece));
            }
            let words = Rect::new(tile.x, tile.bottom() + 8.0, tile.w - 70.0, 24.0);
            canvas.text(words, name, Text::Heading, color.text, Align::Left);
            let edit = stage.canvas.measure("Edit", Text::Label);
            let open = Action::Paint(Stroke::Open(source));
            stage.button(touch, (tile.right() - edit.ceil(), tile.bottom()), "Edit", false, open);
            let line = Rect::new(tile.x, tile.bottom() + 32.0, tile.w, 22.0);
            canvas.text(line, about, Text::Caption, color.text_secondary, Align::Left);
        }
        y += h + 78.0;
        if next == Next::Never {
            // Everything is a picture now, so nothing solid has to be kept.
            self.easel.shooting.forget();
        }
        self.length = y + self.scroll - MAST + 10.0;
        next
    }

    /// A composition as a still picture. `None` if there is none yet, and `Some(true)` if
    /// it was made just now: one for each frame, so that the window stays quick.
    fn shot(&mut self, stage: &Stage, song: &Song, piece: &Piece, tile: Rect, may: bool) -> Option<bool> {
        let art = song.playing.art.as_ref().map_or(0, |art| Arc::as_ptr(art) as usize);
        let name = verse::song_name(&song.playing.track);
        let id = key((format!("{piece:?}"), name, art, Arc::as_ptr(song.lyrics) as usize, tile.w as u32));
        let fresh = !self.easel.shots.contains_key(&id);
        if fresh {
            if !may {
                return None;
            }
            if self.easel.shots.len() > 48 {
                self.easel.shots.clear();
            }
            let size = size_of(Format::Wide, stage.lyric_screen().0);
            let trio = song.playing.art.as_deref().and_then(crate::colors::of_cover);
            let props = &mut self.easel.shooting;
            let picture = stage.canvas.snapshot((tile.w, tile.h), |canvas| {
                let area = Rect::new(0.0, 0.0, size.0, size.1);
                let play = Play {
                    trio,
                    still: true,
                    heard: None,
                    ..play(stage, song, piece, area, moment(song.lyrics))
                };
                let scale = (tile.w / size.0).max(tile.h / size.1);
                canvas.placed(0.0, 0.0, scale, || {
                    props.draw(&Play { canvas, ..play });
                });
            })?;
            self.easel.shots.insert(id, picture);
        }
        stage.canvas.picture(&self.easel.shots[&id], tile, 0.0, 1.0);
        Some(fresh)
    }

    fn piece_name(&self, stage: &Stage, piece: &Piece) -> String {
        let mine = stage.music.mine.iter().find(|saved| saved.stage.as_ref() == Some(piece));
        let changed = *piece != piece.from.piece();
        mine.map_or_else(
            || format!("{}{}", piece.from.label(), if changed { ", changed" } else { "" }),
            |saved| saved.name.clone(),
        )
    }

    /// The canvas with everything around it.
    pub(super) fn canvas(&mut self, stage: &Stage, touch: &mut Touch) -> Next {
        self.easel.follow(stage);
        let Some(draft) = self.easel.draft.clone() else { return Next::Never };
        let (canvas, color) = (stage.canvas, &stage.design.theme.color);
        let paint = Action::Paint;
        let top = MAST + 18.0;

        // What it is, and what can be done with all of it.
        let name = match self.easel.source {
            Source::Used => self.piece_name(stage, &draft),
            Source::Start(start) => start.label().to_owned(),
            Source::Mine(index) => stage.music.mine.get(index).map(|m| m.name.clone()).unwrap_or_default(),
        };
        let name = name.trim_end_matches(", changed").to_owned();
        let shown = if self.easel.changed { format!("{name}, changed") } else { name };
        canvas.text(Rect::new(MAIN, top, 236.0, 30.0), &shown, Text::Heading, color.text, Align::Left);
        let mut x = MAIN + BOARD.0;
        let formats = [Format::Band, Format::Tall, Format::Wide];
        for format in formats {
            x -= stage.wide(format.label());
            let on = format == self.easel.format;
            stage.option(touch, (x, top), format.label(), on, paint(Stroke::Format(format)));
            x -= 6.0;
        }
        x -= 12.0;
        for (label, free, stroke) in [
            ("Redo", !self.easel.future.is_empty(), Stroke::Redo),
            ("Undo", !self.easel.past.is_empty(), Stroke::Undo),
        ] {
            x -= stage.wide(label);
            if free {
                stage.option(touch, (x, top), label, false, paint(stroke));
            } else {
                let rect = Rect::new(x, top, stage.wide(label), 30.0);
                canvas.text(rect, label, Text::Label, color.text.fade(0.35), Align::Center);
            }
            x -= 6.0;
        }

        // The canvas itself, with the song that plays.
        let mat = Rect::new(MAIN, top + 40.0, BOARD.0, BOARD.1);
        canvas.fill(mat, 0.0, color.text.fade(0.07));
        let (screen, free) = stage.lyric_screen();
        let size = size_of(self.easel.format, screen);
        let board = fit(size, mat);
        self.easel.board = board;
        let time = self.started.elapsed().as_secs_f32();
        let sample = verse::sample_song(f64::from(time) % verse::SAMPLE_LENGTH);
        let own = self.verse.lyrics.clone();
        let song = song(stage, &sample, &own);
        let now = song.playing.sung();
        let area = Rect::new(0.0, 0.0, size.0, size.1);
        self.verse.keep.player.take_cover(canvas, Some(song.playing));
        let trio = self.verse.keep.player.colors();
        if draft.is_clear() {
            canvas.fill(board, 0.0, color.surface_sunken);
        }
        let scale = board.w / size.0;
        // The taskbar keeps its place here too.
        let safe = if size == screen { free } else { area };
        let play = Play { trio, time, safe, ..play(stage, &song, &draft, area, now) };
        let mut next = Next::Never;
        let live = &mut self.easel.live;
        canvas.placed(board.x, board.y, scale, || {
            next = live.draw(&play);
            if safe.bottom() < area.bottom() {
                let bar = Rect::new(0.0, safe.bottom(), area.w, area.bottom() - safe.bottom());
                canvas.fill(bar, 0.0, mochi_design::Color::rgb(28, 30, 38).fade(0.72));
            }
        });
        self.on_canvas(stage, board, &draft, touch);
        stage.frame(board, false, false);

        self.layers(stage, touch, &draft, Rect::new(mat.right() + 24.0, top, WIDE - BOARD.0 - 24.0, 0.0));
        let y = mat.bottom() + 14.0;
        if self.easel.adding {
            self.elements(stage, touch, y);
        } else if let Some(layer) = self.easel.chosen.and_then(|index| draft.layers.get(index)) {
            stage.properties(touch, y, layer, &draft);
        } else {
            self.whole(stage, touch, y, &draft);
        }
        next
    }

    /// Frames, handles and guides over the canvas.
    fn on_canvas(&mut self, stage: &Stage, board: Rect, draft: &Piece, touch: &mut Touch) {
        let easel = &self.easel;
        let (canvas, line) = (stage.canvas, stage.design.accent_ink);
        let hit = touch.pointer.filter(|(x, y)| board.contains(*x, *y));
        let over = hit.and_then(|at| easel.under(at)).filter(|_| easel.held.is_none());
        let both = |r: Rect, width: f32| {
            // Seen on every colour: light around dark.
            canvas.outline(r.inset(-width), 0.0, width, mochi_design::Color::WHITE.fade(0.85));
            canvas.outline(r, 0.0, width, line);
        };
        canvas.clipped(board.inset(-HANDLE), || {
            for (upright, at) in &easel.lines {
                let part = at / 1000.0;
                let rect = if *upright {
                    Rect::new(board.x + board.w * part - 0.75, board.y, 1.5, board.h)
                } else {
                    Rect::new(board.x, board.y + board.h * part - 0.75, board.w, 1.5)
                };
                canvas.fill(rect, 0.0, line);
            }
            if let Some(layer) =
                over.filter(|over| Some(*over) != easel.chosen).and_then(|i| draft.layers.get(i))
            {
                both(easel.on_board(layer.on(easel.format)), 1.0);
            }
            let Some(layer) = easel.chosen.and_then(|index| draft.layers.get(index)) else { return };
            let r = easel.on_board(layer.on(easel.format));
            both(r, 1.5);
            for ((x, y), _) in Easel::handles(r) {
                let knob = Rect::new(x - 4.0, y - 4.0, 8.0, 8.0);
                canvas.fill(knob, 0.0, mochi_design::Color::WHITE);
                canvas.outline(knob, 0.0, 1.5, line);
            }
        });
    }

    /// All layers, the one in front first.
    fn layers(&mut self, stage: &Stage, touch: &mut Touch, draft: &Piece, at: Rect) {
        let (canvas, color) = (stage.canvas, &stage.design.theme.color);
        let paint = Action::Paint;
        let use_it = Action::Choose(Choice::Music(Change::Work(Work::Use)));
        let options = &stage.settings.verse;
        if options.piece() == Some(draft) {
            let label = if stage.music.immersive { "Leave (Esc)" } else { "Fill the screen" };
            let full = Action::Choose(Choice::Music(Change::Full));
            stage.button(touch, (at.x, at.y - 5.0), label, true, full);
        } else {
            stage.button(touch, (at.x, at.y - 5.0), "Use it", true, use_it);
        }
        let mut y = at.y + 42.0;
        let all = Rect::new(at.x, y, at.w - 70.0, 26.0);
        let whole = self.easel.chosen.is_none() && !self.easel.adding;
        let row = |touch: &mut Touch, rect: Rect, label: &str, on: bool, quiet: bool, action: Action| {
            let hover = stage.reach(touch, rect, action);
            if on {
                canvas.fill(Rect::new(rect.x, rect.y + 5.0, 3.0, rect.h - 10.0), 0.0, color.text);
            }
            let shift = if on { 12.0 } else { 0.0 };
            let strong = if on { 1.0 } else { 0.66 + 0.34 * hover };
            let ink = color.text.fade(if quiet { strong * 0.5 } else { strong });
            let words = Rect { x: rect.x + shift, w: rect.w - shift, ..rect };
            canvas.text(words, label, Text::Label, ink, Align::Left);
        };
        row(touch, all, "Whole composition", whole, false, paint(Stroke::Choose(None)));
        y += 30.0;
        stage.rule(at.x, y, at.w);
        y += 5.0;
        // Every layer has room, also when there are many.
        let high = (232.0 / draft.layers.len().max(1) as f32).clamp(9.5, 25.0);
        for (index, layer) in draft.layers.iter().enumerate().rev() {
            let rect = Rect::new(at.x, y, at.w - 52.0, high);
            let on = self.easel.chosen == Some(index) && !self.easel.adding;
            let label = match layer.kind {
                Kind::Text if !layer.words.is_empty() => layer.words.as_str(),
                kind => kind.label(),
            };
            row(touch, rect, label, on, layer.hidden, paint(Stroke::Choose(Some(index))));
            let eye = Rect::new(at.x + at.w - 46.0, y, 46.0, high);
            let word = if layer.hidden { "Show" } else { "Hide" };
            let hover = stage.reach(touch, eye, paint(Stroke::Hide(index)));
            let ink = color.text.fade(0.45 + 0.55 * hover);
            canvas.text(eye, word, Text::Caption, ink, Align::Right);
            y += high;
        }
        let add = if self.easel.adding { "Stop adding" } else { "Add an element…" };
        if draft.layers.len() < MOST_LAYERS {
            stage.button(touch, (at.x, at.y + 40.0 + BOARD.1 - 38.0), add, false, paint(Stroke::Adding));
        }
    }

    /// Everything that can be put on the canvas.
    fn elements(&self, stage: &Stage, touch: &mut Touch, mut y: f32) {
        let color = &stage.design.theme.color;
        let group = |kind: Kind| match kind {
            kind if kind.sings() && !kind.is_solid() => 0,
            kind if kind.is_solid() => 1,
            kind if kind.measures() => 2,
            Kind::Cover | Kind::Shapes | Kind::Block | Kind::Progress => 3,
            _ => 0,
        };
        for (number, name) in ["Words", "Solid", "Sound", "Pictures"].into_iter().enumerate() {
            let words = Rect::new(MAIN, y, 96.0, 30.0);
            stage.canvas.text(words, name, Text::Body, color.text_secondary, Align::Left);
            let kinds = Kind::ALL.iter().filter(|kind| group(**kind) == number);
            let all = kinds.map(|kind| (kind.label(), false, Action::Paint(Stroke::Add(*kind))));
            y = stage.options(touch, Rect::new(MAIN + 96.0, y, WIDE - 96.0, 0.0), all.collect()) + 6.0;
        }
        let about =
            "Sound is only measured if you allowed it under Sound. Until then these say so and stay empty.";
        stage.canvas.paragraph(MAIN, y + 4.0, WIDE, about, Text::Body, color.text_secondary);
    }

    /// What counts for the whole composition, and its files.
    fn whole(&self, stage: &Stage, touch: &mut Touch, mut y: f32, draft: &Piece) {
        let color = &stage.design.theme.color;
        let paint = Action::Paint;
        stage.line(touch, &mut y, "Colours", |stage, touch, at| {
            let all = Scheme::ALL.iter().map(|s| (s.label(), *s == draft.scheme, paint(Stroke::Scheme(*s))));
            stage.options(touch, at, all.collect());
        });
        stage.line(touch, &mut y, "Behind it", |stage, touch, at| {
            let mut x = at.x;
            for back in Back::ALL {
                let on = *back == draft.backing();
                x += stage.option(touch, (x, at.y), back.label(), on, paint(Stroke::Behind(*back))) + 6.0;
            }
            let solid = format!("Solid {} %", draft.ground);
            stage.stepper(touch, (x + 10.0, at.y), &solid, Stroke::Ground(-10), Stroke::Ground(10));
        });
        stage.line(touch, &mut y, "Movement", |stage, touch, at| {
            let all = Motion::ALL.iter().map(|m| (m.label(), *m == draft.motion, paint(Stroke::Motion(*m))));
            stage.options(touch, at, all.collect());
        });
        stage.line(touch, &mut y, "On the desktop", |stage, touch, at| {
            let all = Shape::ALL.iter().map(|s| (s.label(), *s == draft.shape, paint(Stroke::Shape(*s))));
            stage.options(touch, at, all.collect());
        });
        y += 8.0;
        stage.rule(MAIN, y, WIDE);
        y += 6.0;
        let work = |work: Work| Action::Choose(Choice::Music(Change::Work(work)));
        let music = |change: Change| Action::Choose(Choice::Music(change));
        let mut list: Vec<(&str, Action)> = Vec::new();
        if let Source::Mine(index) = self.easel.source {
            if self.easel.changed {
                list.push(("Save", work(Work::Save)));
            }
            list.push(("Rename…", music(Change::Rename(index))));
            list.push(("Duplicate", music(Change::Copy(index))));
            list.push(("Delete…", music(Change::Forget(index))));
        }
        list.push(("Save as…", work(Work::SaveAs)));
        list.push(("Export…", work(Work::Export)));
        list.push(("Import…", music(Change::Bring)));
        list.push(("Folder…", music(Change::Folder)));
        if *draft != draft.from.piece() {
            list.push(("As it came", paint(Stroke::AsItCame)));
        }
        let options = &stage.settings.verse;
        if options.piece().is_some_and(|piece| piece.shape != Shape::Whole) && options.on {
            list.push(("Move it…", music(Change::MoveLyrics)));
        }
        list.push((if self.easel.no_guides { "Guides on" } else { "Guides off" }, paint(Stroke::Guides)));
        let mut x = MAIN;
        for (label, action) in list {
            x += stage.button(touch, (x, y), label, false, action) + 26.0;
        }
        y += 48.0;
        let about = match (stage.view.playing, stage.view.words) {
            (Some(_), Words::Found(_)) | (None, _) => {
                "Click a layer on the canvas to change it. Upright and very wide stages have places of their own, \
                 so look at all three."
            }
            _ => "This song has no lyrics, so the canvas shows a sample. Click a layer to change it.",
        };
        stage.canvas.paragraph(MAIN, y, WIDE, about, Text::Body, color.text_secondary);
    }
}

/// The song that plays, if its words are known. Otherwise the sample shows more.
fn song<'a>(stage: &Stage<'a>, sample: &'a Playing, own: &'a Arc<Lyrics>) -> Song<'a> {
    match (stage.view.playing, stage.view.words) {
        (Some(playing), Words::Found(lyrics)) if !lyrics.lines.is_empty() => Song { playing, lyrics },
        _ => Song { playing: sample, lyrics: own },
    }
}

fn play<'a>(stage: &Stage<'a>, song: &Song<'a>, piece: &'a Piece, area: Rect, now: f64) -> Play<'a> {
    Play {
        canvas: stage.canvas,
        res: stage.res,
        design: stage.design,
        piece,
        area,
        safe: Rect::new(0.0, 0.0, area.w, area.h),
        why: Why::Missing,
        wall: stage.backdrop.and_then(|b| b.behind(area)).map(|behind| behind.light),
        playing: Some(song.playing),
        lyrics: Some(song.lyrics),
        now,
        page: song.playing.page,
        keys: "",
        trio: None,
        heard: stage.heard,
        light: false,
        still: stage.design.animation == 0.0,
        quality: Quality::Balanced,
        time: 0.0,
    }
}

impl Stage<'_> {
    /// The screen that the lyrics fill, in DIPs, and the part of it without the taskbar.
    fn lyric_screen(&self) -> ((f32, f32), Rect) {
        let Some(screen) = self.outside.screen(&self.settings.verse.screen) else {
            return (self.screen, self.free);
        };
        let (whole, free, scale) = (screen.whole, screen.free, screen.scale);
        let safe =
            Rect::new((free.x - whole.x) / scale, (free.y - whole.y) / scale, free.w / scale, free.h / scale);
        ((whole.w / scale, whole.h / scale), safe)
    }

    /// A row of the canvas page: a name, and what `draw` puts behind it.
    fn line(&self, touch: &mut Touch, y: &mut f32, name: &str, draw: impl FnOnce(&Self, &mut Touch, Rect)) {
        let color = self.design.theme.color.text_secondary;
        self.canvas.text(Rect::new(MAIN, *y, 104.0, 30.0), name, Text::Body, color, Align::Left);
        draw(self, touch, Rect::new(MAIN + 104.0, *y, WIDE - 104.0, 0.0));
        *y += 34.0;
    }

    /// A number with less and more. Returns its width.
    fn stepper(&self, touch: &mut Touch, (x, y): (f32, f32), name: &str, less: Stroke, more: Stroke) -> f32 {
        let (canvas, color) = (self.canvas, &self.design.theme.color);
        let w = canvas.measure(name, Text::Label).ceil();
        canvas.text(Rect::new(x, y, w + 4.0, 30.0), name, Text::Label, color.text, Align::Left);
        let mut at = x + w + 8.0;
        for (sign, stroke) in [("−", less), ("+", more)] {
            let rect = Rect::new(at, y + 3.0, 24.0, 24.0);
            let hover = self.reach(touch, rect, Action::Paint(stroke));
            canvas.fill(rect, 3.0, color.text.fade(0.05 * hover));
            canvas.outline(rect.inset(0.5), 3.0, 1.0, color.text.fade(0.24 + 0.4 * hover));
            canvas.text(rect, sign, Text::Label, color.text, Align::Center);
            at += 27.0;
        }
        at + 14.0 - x
    }

    /// Everything that can be changed about one layer. Only what has an effect is there.
    fn properties(&self, touch: &mut Touch, mut y: f32, layer: &Layer, draft: &Piece) {
        let paint = Action::Paint;
        let kind = layer.kind;
        if kind.forms().len() > 1 {
            self.line(touch, &mut y, kind.label(), |stage, touch, at| {
                let forms = kind.forms().iter().enumerate();
                let all =
                    forms.map(|(i, label)| (*label, i as u8 == layer.form, paint(Stroke::Form(i as u8))));
                stage.options(touch, at, all.collect());
            });
        }
        if kind.is_type() {
            self.line(touch, &mut y, "Font", |stage, touch, at| {
                let all = Font::ALL.iter().map(|f| (f.label(), *f == layer.font, paint(Stroke::Font(*f))));
                stage.options(touch, at, all.collect());
            });
            self.line(touch, &mut y, "Letters", |stage, touch, at| {
                let weight = if layer.weight == 0 { "own".to_owned() } else { layer.weight.to_string() };
                let size = if layer.most == 0 { "largest".to_owned() } else { layer.most.to_string() };
                let mut x = at.x;
                for (name, less, more) in [
                    (format!("Weight {weight}"), Stroke::Weight(-100), Stroke::Weight(100)),
                    (format!("Size {size}"), Stroke::Size(-1), Stroke::Size(1)),
                    (format!("Air {}", layer.air), Stroke::Air(-10), Stroke::Air(10)),
                ] {
                    x += stage.stepper(touch, (x, at.y), &name, less, more);
                }
                stage.option(touch, (x, at.y), "Capitals", layer.capitals, paint(Stroke::Capitals));
            });
            self.line(touch, &mut y, "Lines", |stage, touch, at| {
                let mut x = at.x;
                for side in Side::ALL {
                    let on = *side == layer.side;
                    x += stage.option(touch, (x, at.y), side.label(), on, paint(Stroke::Side(*side))) + 6.0;
                }
                x += 14.0;
                for room in Room::ALL {
                    let on = *room == layer.room;
                    x += stage.option(touch, (x, at.y), room.label(), on, paint(Stroke::Room(*room))) + 6.0;
                }
            });
        }
        if kind.is_solid() {
            let made = !matches!(kind, Kind::Record | Kind::Slab | Kind::Land);
            if made {
                self.line(touch, &mut y, "Made of", |stage, touch, at| {
                    let all =
                        Stuff::ALL.iter().map(|s| (s.label(), *s == layer.stuff, paint(Stroke::Stuff(*s))));
                    stage.options(touch, at, all.collect());
                });
            }
            self.line(touch, &mut y, "Light", |stage, touch, at| {
                let all = Light::ALL.iter().map(|l| (l.label(), *l == layer.light, paint(Stroke::Light(*l))));
                stage.options(touch, at, all.collect());
            });
            self.line(touch, &mut y, "Camera", |stage, touch, at| {
                let mut x = at.x;
                let (around, above) = layer.view;
                for (name, less, more) in [
                    (format!("Side {around}°"), Stroke::Around(-4), Stroke::Around(4)),
                    (format!("Height {above}°"), Stroke::Above(-3), Stroke::Above(3)),
                    (format!("Depth {} %", layer.depth), Stroke::Depth(-10), Stroke::Depth(10)),
                ] {
                    // These have a thickness of their own.
                    if name.starts_with("Depth") && matches!(kind, Kind::Land | Kind::Body) {
                        continue;
                    }
                    x += stage.stepper(touch, (x, at.y), &name, less, more);
                }
            });
        }
        self.line(touch, &mut y, "Colour", |stage, touch, at| {
            let mut x = at.x;
            if !matches!(kind, Kind::Cover | Kind::Record | Kind::Slab | Kind::Land | Kind::Shapes) {
                for ink in Ink::ALL {
                    let on = *ink == layer.ink;
                    x += stage.option(touch, (x, at.y), ink.label(), on, paint(Stroke::Ink(*ink))) + 6.0;
                }
                x += 14.0;
            }
            let solid = format!("Solid {} %", layer.solid);
            x += stage.stepper(touch, (x, at.y), &solid, Stroke::Solid(-10), Stroke::Solid(10));
            let turn = format!("Turn {}°", layer.turn);
            stage.stepper(touch, (x, at.y), &turn, Stroke::Turn(-5), Stroke::Turn(5));
        });
        let mut x = MAIN;
        let mut list = vec![
            ("Forward", paint(Stroke::Forward)),
            ("Back", paint(Stroke::Back)),
            ("Duplicate", paint(Stroke::Double)),
            ("Remove", paint(Stroke::Remove)),
        ];
        if kind == Kind::Text {
            list.insert(0, ("Change the words…", Action::Choose(Choice::Music(Change::Work(Work::Words)))));
        }
        if draft.from.piece().layers.iter().any(|one| one.kind == kind) {
            list.push(("As it came", paint(Stroke::AsItCame)));
        }
        y = y.min(SIZE.1 - 46.0);
        for (label, action) in list {
            x += self.button(touch, (x, y - 2.0), label, false, action) + 26.0;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn easel() -> Easel {
        let mut easel = Easel {
            draft: Some(Start::Editorial.piece()),
            board: Rect::new(100.0, 100.0, 800.0, 450.0),
            ..Easel::default()
        };
        easel.settle();
        easel
    }

    #[test]
    fn every_step_can_be_taken_back_and_done_again() {
        let mut easel = easel();
        let first = easel.draft.clone();
        let strokes = [
            Stroke::Scheme(Scheme::Night),
            Stroke::Shape(Shape::Upright),
            Stroke::Behind(Back::Artwork),
            Stroke::Ground(-10),
            Stroke::Motion(Motion::Expressive),
            Stroke::Add(Kind::Record),
            Stroke::Stuff(Stuff::Gold),
            Stroke::Light(Light::Noir),
            Stroke::Around(4),
            Stroke::Depth(10),
            Stroke::Double,
            Stroke::Back,
            Stroke::Add(Kind::Text),
            Stroke::Font(Font::Heavy),
            Stroke::Weight(-100),
            Stroke::Size(-1),
            Stroke::Air(10),
            Stroke::Capitals,
            Stroke::Side(Side::Right),
            Stroke::Room(Room::Airy),
            Stroke::Ink(Ink::Accent),
            Stroke::Turn(-5),
            Stroke::Solid(-10),
            Stroke::Form(1),
            Stroke::Hide(0),
            Stroke::Remove,
        ];
        for stroke in strokes {
            let before = easel.draft.clone();
            easel.stroke(stroke);
            assert_ne!(easel.draft, before, "{stroke:?} does nothing");
            let mut tamed = easel.draft.clone().expect("a draft");
            tamed.tame();
            assert_eq!(Some(tamed), easel.draft, "{stroke:?}");
        }
        assert!(easel.changed);
        let last = easel.draft.clone();
        for _ in strokes {
            easel.stroke(Stroke::Undo);
        }
        assert_eq!(easel.draft, first);
        assert!(!easel.changed);
        easel.stroke(Stroke::Undo);
        assert_eq!(easel.draft, first, "there is nothing more to take back");
        for _ in strokes {
            easel.stroke(Stroke::Redo);
        }
        assert_eq!(easel.draft, last);
        easel.settle();
        easel.stroke(Stroke::Undo);
        assert!(easel.changed, "going back from what was saved is a change");
        easel.stroke(Stroke::Scheme(Scheme::Colour));
        easel.stroke(Stroke::Undo);
        assert!(easel.changed, "what was saved cannot be reached any more");
        // The ready-made one comes back.
        easel.stroke(Stroke::Choose(None));
        easel.stroke(Stroke::AsItCame);
        assert_eq!(easel.draft, Some(Start::Editorial.piece()));
    }

    #[test]
    fn layers_are_moved_and_sized_with_the_pointer_in_one_step() {
        let mut easel = easel();
        let cover =
            Start::Editorial.piece().layers.iter().position(|l| l.kind == Kind::Cover).expect("a cover");
        let place = |easel: &Easel| easel.draft.as_ref().expect("a draft").layers[cover].on(Format::Wide);
        let r = easel.on_board(place(&easel));
        let middle = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        assert!(!easel.grab((5.0, 5.0)), "outside of the canvas");
        assert!(easel.grab(middle));
        assert_eq!(easel.chosen, Some(cover));
        assert!(!easel.drag((middle.0 + 1.0, middle.1)), "a click is not a move");
        assert!(easel.drop(Some(middle)) && !easel.changed);
        // Moved with the pointer, in one step.
        easel.no_guides = true;
        let old = place(&easel);
        easel.grab(middle);
        easel.drag((middle.0 + 40.0, middle.1));
        easel.drag((middle.0 + 80.0, middle.1 - 45.0));
        assert!(easel.drop(None) && easel.changed);
        assert_eq!(place(&easel), [old[0] + 100, old[1] - 100, old[2], old[3]]);
        easel.stroke(Stroke::Undo);
        assert_eq!(place(&easel), old);
        // The lower right corner changes the size and leaves the upper left where it was.
        let corner = (r.right(), r.bottom());
        easel.grab(corner);
        easel.drag((corner.0 + 80.0, corner.1 - 45.0));
        easel.drop(None);
        assert_eq!(place(&easel), [old[0], old[1], old[2] + 100, old[3] - 100]);
        // It can never be turned inside out, or be lost outside.
        easel.grab({
            let r = easel.on_board(place(&easel));
            (r.right(), r.bottom())
        });
        easel.drag((-5000.0, -5000.0));
        easel.drop(None);
        let now = place(&easel);
        assert!(now[2] >= 2 && now[3] >= 2);
        // Near the middle of the stage it snaps, and says why.
        easel.stroke(Stroke::Undo);
        easel.no_guides = false;
        let r = easel.on_board(place(&easel));
        let from = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        easel.grab(from);
        easel.drag((500.0 + 3.0, from.1));
        assert!(easel.lines.iter().any(|(upright, _)| *upright));
        easel.drop(None);
        assert!(easel.nudge((1, 0)));
    }

    #[test]
    fn other_formats_have_places_of_their_own() {
        let mut easel = easel();
        easel.chosen = Some(1);
        easel.stroke(Stroke::Format(Format::Tall));
        let wide = easel.draft.as_ref().expect("a draft").layers[1].on(Format::Wide);
        assert!(easel.nudge((0, 40)));
        let layer = &easel.draft.as_ref().expect("a draft").layers[1];
        assert_eq!(layer.on(Format::Wide), wide);
        assert_ne!(layer.on(Format::Tall), Start::Editorial.piece().layers[1].on(Format::Tall));
    }
}
