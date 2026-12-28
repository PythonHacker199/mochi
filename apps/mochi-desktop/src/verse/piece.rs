//! Compositions: what a song looks like when it fills a stage.
//!
//! A piece is a list of layers, and nothing about it is code: the ready-made ones are the
//! same kind of data that people make in the studio, save and give away. Places are in
//! thousandths of the stage. A layer can have another place on upright stages and on very
//! wide ones, because making everything smaller is not a layout.

use std::borrow::Cow;

use mochi_design::prefs::DEFAULT_FONT;
use serde::{Deserialize, Serialize};

use super::{Motion, Room};

/// More layers than this are not a composition any more.
pub const MOST: usize = 24;
/// The longest text that somebody can write on a layer.
const LONGEST: usize = 200;

list! {
    /// What a layer shows.
    Kind {
        /// The line that is sung.
        #[default]
        Lyric "Lyric",
        /// The one before it, and the one after it.
        Before "Line before",
        Next "Next line",
        /// The line in rows that move against each other.
        Kinetic "Moving rows",
        /// One word of the line, far too large.
        Fragment "One large word",
        /// The line with those around it.
        Verse "Verse",
        Title "Title",
        Artist "Artist",
        /// Names and time in small type.
        Facts "Facts",
        /// Which line this is, or how far the song is.
        Number "Number",
        /// Something that the person wrote.
        Text "Own words",
        Cover "Artwork",
        /// The line as solid letters.
        Letters "Solid letters",
        /// Lines one behind the other in space.
        Space "Lines in space",
        Record "Record",
        /// The artwork as an object with thickness.
        Slab "Artwork as object",
        Body "Sculpture",
        Wave "Waveform",
        Spectrum "Spectrum",
        Wheel "Round spectrum",
        Past "Sound over time",
        Land "Landscape of sound",
        Loudness "Loudness",
        Parts "Deep, middle, high",
        Shapes "Geometry",
        Block "Block or rule",
        Progress "Progress",
    }
}

impl Kind {
    /// Drawn with depth, in a scene of its own.
    pub const fn is_solid(self) -> bool {
        matches!(self, Self::Letters | Self::Space | Self::Record | Self::Slab | Self::Body | Self::Land)
    }

    /// Shows measurements, and nothing without them.
    pub const fn measures(self) -> bool {
        matches!(
            self,
            Self::Wave
                | Self::Spectrum
                | Self::Wheel
                | Self::Past
                | Self::Land
                | Self::Loudness
                | Self::Parts
        )
    }

    /// Made of letters, so that a font means something.
    pub const fn is_type(self) -> bool {
        matches!(
            self,
            Self::Lyric
                | Self::Before
                | Self::Next
                | Self::Kinetic
                | Self::Fragment
                | Self::Verse
                | Self::Title
                | Self::Artist
                | Self::Facts
                | Self::Number
                | Self::Text
                | Self::Letters
                | Self::Space
        )
    }

    /// Shows the words of the song.
    pub const fn sings(self) -> bool {
        self.leads() || matches!(self, Self::Before | Self::Next | Self::Fragment)
    }

    /// Shows the line that is sung, so that it can be read.
    pub const fn leads(self) -> bool {
        matches!(self, Self::Lyric | Self::Kinetic | Self::Verse | Self::Letters | Self::Space)
    }

    /// Shows the artwork.
    pub const fn pictures(self) -> bool {
        matches!(self, Self::Cover | Self::Record | Self::Slab)
    }

    /// What its different forms are called. The first is the usual one.
    pub const fn forms(self) -> &'static [&'static str] {
        match self {
            Self::Lyric => &["Set in lines", "Rows of one width", "Composed by length", "On strips"],
            Self::Title | Self::Artist | Self::Text => &["Set in lines", "Rows of one width"],
            Self::Verse => &["All of one size", "Larger in the middle"],
            Self::Letters => &["Rows of one width", "Set in lines"],
            Self::Number => &["Line", "Time"],
            Self::Cover => &["As it is", "Greys", "Two colours", "Round", "Half-tone"],
            Self::Record => &["With its sleeve", "Alone"],
            Self::Body => &["Rings", "Columns", "Arches", "Stairs"],
            Self::Wave => &["Line", "Mirrored", "Scrolling, last minute"],
            Self::Spectrum => &["Curve with scale", "Curve", "Columns"],
            Self::Past => &["Field", "Ridges"],
            Self::Shapes => &["Circles", "Grid", "Cut paper", "Arcs", "Bars"],
            Self::Block => &["Block", "Rule", "Frame"],
            _ => &["As it is"],
        }
    }
}

list! {
    /// The colours of the stage. They come from the artwork, or from the song's name.
    Scheme {
        /// Dark ink on warm paper.
        #[default]
        Paper "Paper",
        Night "Night",
        /// The strongest colour covers everything.
        Colour "Full colour",
        /// The artwork, soft and large.
        Cover "Artwork",
        Grey "Greys",
        /// For words straight on the desktop.
        Clear "For the desktop",
    }
}

list! {
    /// What lies behind everything.
    Back {
        Plain "Plain",
        /// The colours of the artwork, soft and large.
        #[default]
        Atmosphere "Atmosphere",
        /// The artwork itself, over the whole stage.
        Artwork "Artwork",
        Cinema "Low light",
        Wallpaper "Your wallpaper",
        /// Nothing: whatever is there shows through.
        Desktop "See-through",
    }
}

list! {
    /// Which of the stage's colours a layer has.
    Ink {
        #[default]
        Main "Ink",
        Soft "Quiet ink",
        Accent "Accent",
        Second "Second colour",
        Paper "Paper",
    }
}

list! {
    /// A family of letters. Only fonts that every Windows 11 has.
    Font {
        /// Chosen from how fast the song is sung.
        #[default]
        Song "By the song",
        Grotesk "Grotesk",
        Narrow "Narrow",
        Heavy "Heavy",
        Didone "Display serif",
        Book "Book serif",
        Typed "Typed",
        Poster "Poster",
    }
}

impl Font {
    /// The family, and whether its narrow cut is meant.
    pub const fn family(self) -> (&'static str, bool) {
        match self {
            Self::Song | Self::Grotesk => (DEFAULT_FONT, false),
            Self::Narrow => ("Bahnschrift", true),
            Self::Heavy => ("Segoe UI Black", false),
            Self::Didone => ("Sitka Banner", false),
            Self::Book => ("Georgia", false),
            Self::Typed => ("Cascadia Mono", false),
            Self::Poster => ("Impact", false),
        }
    }
}

list! {
    Side { #[default] Left "Left", Middle "Middle", Right "Right" }
}

list! {
    /// What a solid thing is made of.
    Stuff {
        #[default]
        Ceramic "Ceramic",
        Chalk "Chalk",
        Steel "Steel",
        Gold "Brass",
        Lacquer "Lacquer",
    }
}

list! {
    /// Where the light comes from.
    Light {
        #[default]
        Studio "Studio",
        Low "Low sun",
        Noir "One lamp",
        Even "Even",
    }
}

list! {
    /// The form of the stage on the desktop.
    Shape {
        /// Only the immersive screen, and nothing on the desktop.
        #[default]
        Whole "Immersive only",
        Wide "Wide panel",
        Square "Square panel",
        Upright "Upright panel",
        Band "Band",
    }
}

impl Shape {
    /// The size in DIPs. `None` for all the room there is.
    pub const fn size(self) -> Option<(f32, f32)> {
        match self {
            Self::Wide => Some((960.0, 540.0)),
            Self::Square => Some((680.0, 680.0)),
            Self::Upright => Some((560.0, 740.0)),
            Self::Band => Some((1240.0, 340.0)),
            Self::Whole => None,
        }
    }
}

/// A place in thousandths of the stage: from the left, from the top, width and height.
pub type Place = [i16; 4];

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

fn hundred() -> u8 {
    100
}

fn is_hundred(value: &u8) -> bool {
    *value == 100
}

/// One element of a composition.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Layer {
    pub kind: Kind,
    pub place: Place,
    /// On upright stages, and on very wide ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tall: Option<Place>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band: Option<Place>,
    /// One of [`Kind::forms`].
    #[serde(default, skip_serializing_if = "is_default")]
    pub form: u8,
    #[serde(default, skip_serializing_if = "is_default")]
    pub ink: Ink,
    /// In percent.
    #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
    pub solid: u8,
    /// In degrees, clockwise.
    #[serde(default, skip_serializing_if = "is_default")]
    pub turn: i16,
    #[serde(default, skip_serializing_if = "is_default")]
    pub font: Font,
    /// From 100 to 900, or 0 for what suits the font.
    #[serde(default, skip_serializing_if = "is_default")]
    pub weight: u16,
    /// Air between letters, in thousandths of their size.
    #[serde(default, skip_serializing_if = "is_default")]
    pub air: i16,
    #[serde(default, skip_serializing_if = "is_default")]
    pub room: Room,
    #[serde(default, skip_serializing_if = "is_default")]
    pub side: Side,
    #[serde(default, skip_serializing_if = "is_default")]
    pub capitals: bool,
    /// How large the letters may be, in thousandths of the stage's height. 0 for as large
    /// as the place allows.
    #[serde(default, skip_serializing_if = "is_default")]
    pub most: u16,
    #[serde(default, skip_serializing_if = "is_default")]
    pub stuff: Stuff,
    #[serde(default, skip_serializing_if = "is_default")]
    pub light: Light,
    /// How thick solid things are, in percent of the usual.
    #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
    pub depth: u8,
    /// Where the camera stands, in degrees to the side and up.
    #[serde(default, skip_serializing_if = "is_default")]
    pub view: (i8, i8),
    #[serde(default, skip_serializing_if = "is_default")]
    pub hidden: bool,
    /// For [`Kind::Text`].
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub words: String,
}

impl Layer {
    pub const fn new(kind: Kind, place: Place) -> Self {
        Self {
            kind,
            place,
            tall: None,
            band: None,
            form: 0,
            ink: Ink::Main,
            solid: 100,
            turn: 0,
            font: Font::Song,
            weight: 0,
            air: 0,
            room: Room::Normal,
            side: Side::Left,
            capitals: false,
            most: 0,
            stuff: Stuff::Ceramic,
            light: Light::Studio,
            depth: 100,
            view: (0, 0),
            hidden: false,
            words: String::new(),
        }
    }

    /// Where it goes on a stage of this form.
    pub fn on(&self, format: Format) -> Place {
        match format {
            Format::Wide => self.place,
            Format::Tall => self.tall.unwrap_or(self.place),
            Format::Band => self.band.unwrap_or(self.place),
        }
    }

    /// Puts it somewhere else on stages of this form only.
    pub fn put(&mut self, format: Format, place: Place) {
        match format {
            Format::Wide => self.place = place,
            Format::Tall => self.tall = Some(place),
            Format::Band => self.band = Some(place),
        }
    }

    // Short names for the pieces below.
    const fn tall(mut self, place: Place) -> Self {
        self.tall = Some(place);
        self
    }

    const fn band(mut self, place: Place) -> Self {
        self.band = Some(place);
        self
    }

    const fn form(mut self, form: u8) -> Self {
        self.form = form;
        self
    }

    const fn ink(mut self, ink: Ink) -> Self {
        self.ink = ink;
        self
    }

    const fn set(mut self, font: Font, weight: u16) -> Self {
        (self.font, self.weight) = (font, weight);
        self
    }

    const fn air(mut self, air: i16) -> Self {
        self.air = air;
        self
    }

    const fn side(mut self, side: Side) -> Self {
        self.side = side;
        self
    }

    const fn capitals(mut self) -> Self {
        self.capitals = true;
        self
    }

    const fn most(mut self, most: u16) -> Self {
        self.most = most;
        self
    }

    const fn made(mut self, stuff: Stuff, light: Light) -> Self {
        (self.stuff, self.light) = (stuff, light);
        self
    }

    const fn view(mut self, side: i8, up: i8) -> Self {
        self.view = (side, up);
        self
    }

    const fn depth(mut self, depth: u8) -> Self {
        self.depth = depth;
        self
    }

    const fn room(mut self, room: Room) -> Self {
        self.room = room;
        self
    }

    const fn turn(mut self, turn: i16) -> Self {
        self.turn = turn;
        self
    }

    const fn solid(mut self, solid: u8) -> Self {
        self.solid = solid;
        self
    }

    fn tame(&mut self) {
        for place in [Some(&mut self.place), self.tall.as_mut(), self.band.as_mut()].into_iter().flatten() {
            let [x, y, w, h] = place;
            (*w, *h) = ((*w).clamp(2, 2000), (*h).clamp(2, 2000));
            // Some of it stays on the stage, so that it can always be taken hold of.
            *x = (*x).clamp(20 - *w, 980);
            *y = (*y).clamp(20 - *h, 980);
        }
        self.form = self.form.min(self.kind.forms().len() as u8 - 1);
        self.solid = self.solid.clamp(5, 100);
        self.turn %= 360;
        self.weight = if self.weight == 0 { 0 } else { self.weight.clamp(100, 900) };
        self.air = self.air.clamp(-80, 400);
        self.depth = self.depth.clamp(10, 250);
        self.view = (self.view.0.clamp(-60, 60), self.view.1.clamp(-30, 60));
        self.words = self.words.chars().filter(|c| !c.is_control() || *c == '\n').take(LONGEST).collect();
    }
}

/// The form of a stage, which decides about the layout.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    #[default]
    Wide,
    Tall,
    Band,
}

impl Format {
    pub fn of(w: f32, h: f32) -> Self {
        match w / h.max(1.0) {
            aspect if aspect < 0.92 => Self::Tall,
            aspect if aspect > 2.6 => Self::Band,
            _ => Self::Wide,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Wide => "Wide",
            Self::Tall => "Upright",
            Self::Band => "Band",
        }
    }
}

/// A whole composition.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Piece {
    /// Where it came from, for its name and to go back.
    #[serde(default)]
    pub from: Start,
    #[serde(default)]
    pub scheme: Scheme,
    /// What lies behind it. Without one it is what suits the colours, as in 0.8.0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub back: Option<Back>,
    /// How solid that is, in percent.
    #[serde(default = "hundred", skip_serializing_if = "is_hundred")]
    pub ground: u8,
    /// Whether it is also a panel on the desktop.
    #[serde(default)]
    pub shape: Shape,
    #[serde(default)]
    pub motion: Motion,
    pub layers: Vec<Layer>,
}

impl Default for Piece {
    fn default() -> Self {
        Start::default().piece()
    }
}

impl Piece {
    /// A file can hold anything.
    pub fn tame(&mut self) {
        self.layers.truncate(MOST);
        self.ground = self.ground.clamp(20, 100);
        self.layers.iter_mut().for_each(Layer::tame);
    }

    /// Whether anything of it needs the sound.
    pub fn measures(&self) -> bool {
        self.seen().any(|layer| layer.kind.measures() || Self::sways(layer))
    }

    /// Layers that can stand still, and move with the sound if it is measured.
    pub fn sways(layer: &Layer) -> bool {
        matches!(layer.kind, Kind::Shapes | Kind::Body)
    }

    pub fn seen(&self) -> impl Iterator<Item = &Layer> {
        self.layers.iter().filter(|layer| !layer.hidden)
    }

    /// What lies behind it.
    pub fn backing(&self) -> Back {
        self.back.unwrap_or(match self.scheme {
            Scheme::Cover => Back::Atmosphere,
            Scheme::Clear => Back::Desktop,
            _ => Back::Plain,
        })
    }

    /// Whether something that lies behind it can be seen through it.
    pub fn is_clear(&self) -> bool {
        self.backing() == Back::Desktop || self.ground < 100
    }

    pub fn shows_art(&self) -> bool {
        self.backing() == Back::Artwork || self.seen().any(|layer| layer.kind.pictures())
    }

    pub fn shows_graphs(&self) -> bool {
        self.seen().any(|layer| layer.kind.measures())
    }

    /// The same with or without artwork and graphs, as the person wants them everywhere.
    /// `None` leaves it as it is composed.
    pub fn dressed(&self, art: Option<bool>, graphs: Option<bool>) -> Cow<'_, Self> {
        let art = art.filter(|art| *art != self.shows_art());
        let graphs = graphs.filter(|graphs| *graphs != self.shows_graphs());
        if art.is_none() && graphs.is_none() {
            return Cow::Borrowed(self);
        }
        let mut new = self.clone();
        match art {
            Some(true) if self.layers.iter().any(|layer| layer.kind.pictures()) => {
                new.layers.iter_mut().filter(|l| l.kind.pictures()).for_each(|l| l.hidden = false);
            }
            Some(true) => new.back = Some(Back::Artwork),
            Some(false) => {
                new.layers.iter_mut().filter(|l| l.kind.pictures()).for_each(|l| l.hidden = true);
                if new.backing() == Back::Artwork {
                    new.back = Some(Back::Atmosphere);
                }
            }
            None => {}
        }
        match graphs {
            Some(true) if self.layers.iter().any(|layer| layer.kind.measures()) => {
                new.layers.iter_mut().filter(|l| l.kind.measures()).for_each(|l| l.hidden = false);
            }
            // Along the lower edge, behind the words.
            Some(true) => {
                let mut graph = Layer::new(Kind::Spectrum, [0, 800, 1000, 200]).form(2).ink(Ink::Accent);
                graph.solid = 45;
                new.layers.insert(0, graph);
            }
            Some(false) => {
                new.layers.iter_mut().filter(|l| l.kind.measures()).for_each(|l| l.hidden = true);
            }
            None => {}
        }
        Cow::Owned(new)
    }
}

list! {
    /// The ready-made pieces, and an empty stage. In all of them the lyric is the largest
    /// thing that can be read; the name of the song is only a note.
    Start {
        #[default]
        Verse "Monumental Verse",
        Monument "3D Sculptural Lyrics",
        Noir "Cinema Noir",
        Editorial "Editorial Spread",
        Spatial "Spatial Verse",
        Kinetic "Kinetic Typography",
        Cascade "Vertical Cascade",
        Split "Split-Screen Verse",
        Universe "Album Immersion",
        Data "Data Sonic",
        Collage "Experimental Collage",
        Record "The 3D Record",
        Object "The Album Object",
        Geometry "Generative Geometry",
        Abstract "Abstract Canvas",
        Pure "Pure Lyric",
        Poster "Music Poster",
        Empty "Universal Canvas",
    }
}

impl Start {
    /// All but the empty stage.
    pub const READY: &[Self] = Self::ALL.split_at(Self::ALL.len() - 1).0;

    /// The idea of it in one sentence.
    pub const fn about(self) -> &'static str {
        match self {
            Self::Verse => "The line as large as the screen, set anew for how long it is.",
            Self::Monument => "The line stands there as a building does: solid, lit, and larger than you.",
            Self::Noir => "One lamp, a face half in the dark, and the line as a subtitle.",
            Self::Editorial => "A spread in a magazine. The line is the headline.",
            Self::Spatial => "The verse as a room. The next lines wait further back.",
            Self::Kinetic => "Rows that slide against each other, half of them on bars of colour.",
            Self::Cascade => "What was sung above, what comes below, and the line between them.",
            Self::Split => "Words on one side, the artwork on the other.",
            Self::Universe => "The artwork from edge to edge, and the line in its light.",
            Self::Data => "The line over an instrument: everything has a scale, nothing is made up.",
            Self::Collage => "One word far too large, torn artwork, and the line on strips of paper.",
            Self::Record => "Sleeve and record as you would hold them, and the words beside them.",
            Self::Object => "The artwork as a thing on a dark floor that it lights itself.",
            Self::Geometry => "Circles that share one middle. Each hears its own part of the music.",
            Self::Abstract => "Cut paper in the colours of the song, laid out new for each one.",
            Self::Pure => "The words. Nothing else.",
            Self::Poster => "The bill on the wall of a small venue, with the line on it.",
            Self::Empty => "A stage for your own layers.",
        }
    }

    pub fn piece(self) -> Piece {
        use Font::*;
        use Kind as K;
        use Side::Right;
        let layer = Layer::new;
        let note = |place: Place, tall: Place, band: Place| layer(K::Facts, place).tall(tall).band(band);
        let (scheme, back, layers) = match self {
            // One voice, and its echo before and after it.
            Self::Verse => (
                Scheme::Cover,
                None,
                vec![
                    layer(K::Before, [44, 54, 560, 66])
                        .tall([60, 60, 880, 70])
                        .band([30, 50, 640, 110])
                        .ink(Ink::Soft)
                        .set(Song, 500)
                        .solid(70)
                        .most(38),
                    layer(K::Lyric, [40, 138, 920, 690])
                        .tall([54, 160, 892, 640])
                        .band([28, 190, 944, 600])
                        .form(2)
                        .air(-30)
                        .room(Room::Tight),
                    layer(K::Next, [44, 872, 640, 74])
                        .tall([60, 836, 880, 70])
                        .band([30, 830, 640, 120])
                        .ink(Ink::Accent)
                        .set(Song, 500)
                        .most(44),
                    note([724, 896, 232, 50], [60, 928, 880, 36], [760, 846, 212, 100])
                        .side(Right)
                        .ink(Ink::Soft),
                ],
            ),
            // The letters are the artwork, so nothing competes with them.
            Self::Monument => (
                Scheme::Paper,
                None,
                vec![
                    layer(K::Letters, [10, 10, 980, 880])
                        .tall([30, 90, 940, 740])
                        .band([10, 10, 800, 980])
                        .set(Heavy, 900)
                        .air(-18)
                        .ink(Ink::Accent)
                        .made(Stuff::Lacquer, Light::Low)
                        .depth(130)
                        .view(-24, 10),
                    layer(K::Next, [44, 888, 600, 66])
                        .tall([60, 868, 880, 60])
                        .band([826, 90, 150, 420])
                        .ink(Ink::Soft)
                        .set(Grotesk, 500)
                        .most(36),
                    note([700, 900, 256, 52], [60, 936, 880, 32], [826, 760, 150, 180]).side(Right),
                ],
            ),
            Self::Noir => (
                Scheme::Grey,
                None,
                vec![
                    layer(K::Cover, [520, 0, 480, 1000])
                        .tall([0, 0, 1000, 580])
                        .band([660, 0, 340, 1000])
                        .form(4),
                    layer(K::Lyric, [66, 330, 480, 500])
                        .tall([76, 630, 850, 250])
                        .band([46, 160, 590, 660])
                        .set(Didone, 400)
                        .air(24)
                        .capitals()
                        .room(Room::Airy)
                        .most(112),
                    layer(K::Artist, [70, 890, 380, 40])
                        .tall([80, 930, 840, 28])
                        .band([50, 860, 500, 80])
                        .set(Grotesk, 500)
                        .air(320)
                        .capitals()
                        .ink(Ink::Soft)
                        .most(23),
                ],
            ),
            // Everything that a magazine has: folio, column, picture. The lyric is the headline.
            Self::Editorial => (
                Scheme::Paper,
                None,
                vec![
                    layer(K::Block, [44, 58, 912, 9]).tall([60, 40, 880, 6]).band([30, 60, 940, 12]).form(1),
                    note([44, 84, 420, 40], [60, 58, 600, 28], [30, 100, 180, 200]),
                    layer(K::Number, [820, 80, 136, 44])
                        .tall([700, 56, 240, 30])
                        .band([30, 780, 180, 130])
                        .side(Right)
                        .set(Didone, 400)
                        .most(36),
                    layer(K::Lyric, [276, 160, 690, 560])
                        .tall([54, 120, 892, 440])
                        .band([232, 110, 540, 780])
                        .set(Didone, 400)
                        .air(-24)
                        .room(Room::Tight)
                        .most(230),
                    layer(K::Cover, [44, 168, 196, 340]).tall([60, 640, 400, 250]).band([800, 110, 170, 780]),
                    layer(K::Block, [276, 776, 680, 2])
                        .tall([60, 600, 880, 2])
                        .band([214, 110, 2, 780])
                        .form(1)
                        .solid(50),
                    layer(K::Before, [44, 800, 196, 130])
                        .tall([500, 640, 440, 100])
                        .band([30, 330, 170, 300])
                        .ink(Ink::Soft)
                        .set(Book, 400)
                        .most(28),
                    layer(K::Next, [276, 800, 560, 130])
                        .tall([500, 780, 440, 110])
                        .band([30, 640, 170, 120])
                        .ink(Ink::Accent)
                        .set(Didone, 400)
                        .most(50),
                ],
            ),
            Self::Spatial => (
                Scheme::Cover,
                None,
                vec![
                    layer(K::Space, [0, 0, 1000, 1000])
                        .set(Grotesk, 700)
                        .air(-24)
                        .made(Stuff::Chalk, Light::Low)
                        .depth(50)
                        .view(-16, 6),
                    note([700, 924, 256, 40], [60, 940, 880, 30], [760, 860, 212, 90])
                        .side(Right)
                        .ink(Ink::Soft),
                ],
            ),
            Self::Kinetic => (
                Scheme::Colour,
                None,
                vec![
                    layer(K::Kinetic, [0, 60, 1000, 800])
                        .tall([0, 120, 1000, 720])
                        .band([0, 40, 1000, 820])
                        .set(Narrow, 800)
                        .air(-14)
                        .capitals(),
                    layer(K::Next, [44, 896, 620, 60])
                        .tall([60, 880, 880, 50])
                        .band([30, 876, 640, 90])
                        .set(Narrow, 600)
                        .capitals()
                        .most(38),
                    note([724, 900, 232, 50], [60, 940, 880, 30], [760, 880, 212, 90]).side(Right),
                ],
            ),
            Self::Cascade => (
                Scheme::Night,
                Some(Back::Cinema),
                vec![
                    layer(K::Verse, [120, 0, 840, 1000])
                        .tall([70, 0, 880, 1000])
                        .band([120, 0, 850, 1000])
                        .form(1)
                        .set(Grotesk, 700)
                        .air(-22),
                    layer(K::Block, [70, 0, 2, 1000])
                        .tall([36, 0, 3, 1000])
                        .band([60, 0, 2, 1000])
                        .form(1)
                        .ink(Ink::Accent),
                    layer(K::Number, [860, 50, 100, 40])
                        .tall([740, 40, 200, 30])
                        .band([880, 60, 96, 100])
                        .side(Right)
                        .ink(Ink::Accent)
                        .set(Typed, 400)
                        .most(24),
                ],
            ),
            Self::Split => (
                Scheme::Paper,
                None,
                vec![
                    layer(K::Cover, [560, 0, 440, 1000]).tall([0, 0, 1000, 460]).band([700, 0, 300, 1000]),
                    layer(K::Lyric, [44, 130, 480, 620])
                        .tall([60, 510, 880, 320])
                        .band([30, 90, 640, 660])
                        .air(-24)
                        .room(Room::Tight)
                        .most(170),
                    layer(K::Next, [44, 796, 480, 70])
                        .tall([60, 852, 880, 50])
                        .band([30, 800, 400, 130])
                        .ink(Ink::Soft)
                        .most(34),
                    layer(K::Progress, [44, 896, 480, 20])
                        .tall([60, 916, 880, 14])
                        .band([450, 850, 220, 30])
                        .ink(Ink::Soft),
                    note([44, 926, 480, 36], [60, 940, 880, 28], [450, 890, 220, 70]),
                ],
            ),
            Self::Universe => (
                Scheme::Cover,
                Some(Back::Artwork),
                vec![
                    layer(K::Lyric, [44, 420, 780, 420])
                        .tall([60, 520, 880, 330])
                        .band([30, 200, 760, 580])
                        .set(Grotesk, 700)
                        .air(-26)
                        .room(Room::Tight)
                        .most(190),
                    layer(K::Next, [44, 876, 620, 70])
                        .tall([60, 872, 880, 50])
                        .band([30, 830, 620, 120])
                        .ink(Ink::Soft)
                        .set(Grotesk, 500)
                        .most(38),
                    note([724, 896, 232, 50], [60, 936, 880, 30], [760, 846, 212, 100]).side(Right),
                ],
            ),
            // The line first, the instrument under it.
            Self::Data => (
                Scheme::Night,
                None,
                vec![
                    layer(K::Wave, [0, 560, 1000, 110]).tall([0, 470, 1000, 80]).band([0, 700, 640, 300]),
                    layer(K::Lyric, [44, 130, 912, 370])
                        .tall([60, 110, 880, 320])
                        .band([30, 150, 600, 500])
                        .set(Typed, 600)
                        .air(-20)
                        .room(Room::Tight)
                        .most(180),
                    note([44, 56, 500, 40], [60, 40, 880, 28], [30, 50, 400, 80]),
                    layer(K::Number, [700, 52, 256, 44])
                        .tall([60, 70, 880, 28])
                        .band([440, 46, 190, 90])
                        .form(1)
                        .side(Right)
                        .set(Typed, 400)
                        .ink(Ink::Accent)
                        .most(28),
                    layer(K::Land, [20, 640, 420, 310])
                        .tall([30, 560, 940, 210])
                        .band([640, 0, 360, 560])
                        .view(24, 30),
                    layer(K::Spectrum, [470, 690, 280, 250])
                        .tall([60, 780, 420, 170])
                        .band([670, 590, 140, 360]),
                    layer(K::Loudness, [784, 690, 172, 110])
                        .tall([530, 780, 410, 80])
                        .band([836, 590, 136, 160]),
                    layer(K::Parts, [784, 830, 172, 110])
                        .tall([530, 880, 410, 70])
                        .band([836, 780, 136, 170]),
                ],
            ),
            Self::Collage => (
                Scheme::Paper,
                None,
                vec![
                    layer(K::Shapes, [430, -60, 640, 1100])
                        .tall([-60, 200, 1120, 760])
                        .band([560, -200, 480, 1400])
                        .form(2)
                        .solid(92),
                    layer(K::Fragment, [-20, -60, 1040, 620])
                        .tall([-40, 20, 1080, 360])
                        .band([-10, -200, 700, 1100])
                        .set(Poster, 400)
                        .capitals()
                        .ink(Ink::Second)
                        .solid(90),
                    layer(K::Cover, [648, 130, 268, 476])
                        .tall([420, 300, 500, 300])
                        .band([760, 110, 200, 730])
                        .form(1)
                        .turn(5),
                    layer(K::Lyric, [60, 420, 720, 440])
                        .tall([60, 600, 860, 280])
                        .band([40, 220, 660, 620])
                        .form(3)
                        .set(Heavy, 900)
                        .air(-16)
                        .most(120),
                    note([60, 908, 420, 44], [60, 930, 860, 30], [40, 880, 400, 90]),
                ],
            ),
            Self::Record => (
                Scheme::Night,
                None,
                vec![
                    layer(K::Record, [0, 20, 590, 960])
                        .tall([40, 30, 920, 500])
                        .band([0, 0, 380, 1000])
                        .made(Stuff::Ceramic, Light::Studio)
                        .view(26, 9),
                    layer(K::Lyric, [600, 170, 362, 560])
                        .tall([80, 570, 840, 280])
                        .band([400, 110, 560, 580])
                        .set(Didone, 400)
                        .most(130),
                    layer(K::Next, [602, 780, 360, 90])
                        .tall([80, 872, 840, 50])
                        .band([400, 740, 560, 110])
                        .ink(Ink::Soft)
                        .set(Didone, 400)
                        .most(38),
                    note([602, 896, 360, 60], [80, 936, 840, 34], [400, 870, 560, 100]).ink(Ink::Soft),
                ],
            ),
            Self::Object => (
                Scheme::Cover,
                None,
                vec![
                    layer(K::Slab, [40, 0, 520, 1000])
                        .tall([60, 20, 880, 520])
                        .band([0, 0, 380, 1000])
                        .made(Stuff::Ceramic, Light::Low)
                        .view(-30, 6),
                    layer(K::Lyric, [560, 170, 400, 560])
                        .tall([80, 570, 840, 280])
                        .band([400, 110, 560, 620])
                        .set(Grotesk, 600)
                        .air(-16)
                        .most(130),
                    note([562, 800, 390, 60], [82, 890, 800, 40], [402, 800, 540, 120]),
                ],
            ),
            Self::Geometry => (
                Scheme::Colour,
                None,
                vec![
                    layer(K::Shapes, [470, -160, 760, 1320])
                        .tall([-120, 330, 1240, 760])
                        .band([560, -300, 460, 1600]),
                    layer(K::Lyric, [56, 90, 420, 700])
                        .tall([70, 60, 860, 220])
                        .band([40, 100, 540, 640])
                        .set(Grotesk, 700)
                        .air(-30)
                        .room(Room::Tight)
                        .most(150),
                    note([58, 890, 380, 56], [72, 292, 860, 30], [42, 800, 300, 140]),
                ],
            ),
            Self::Abstract => (
                Scheme::Paper,
                None,
                vec![
                    layer(K::Shapes, [0, 0, 1000, 1000]).form(2),
                    layer(K::Lyric, [44, 640, 560, 310])
                        .tall([80, 660, 840, 250])
                        .band([40, 200, 420, 640])
                        .set(Heavy, 900)
                        .air(-36)
                        .room(Room::Tight)
                        .most(150),
                ],
            ),
            Self::Pure => (
                Scheme::Paper,
                None,
                vec![
                    layer(K::Lyric, [80, 110, 840, 780])
                        .tall([80, 180, 840, 640])
                        .band([50, 100, 900, 800])
                        .most(230),
                ],
            ),
            Self::Poster => (
                Scheme::Colour,
                None,
                vec![
                    layer(K::Lyric, [44, 40, 912, 520])
                        .tall([50, 34, 900, 420])
                        .band([24, 40, 560, 920])
                        .form(1)
                        .set(Poster, 400)
                        .capitals(),
                    layer(K::Cover, [560, 600, 400, 360])
                        .tall([250, 500, 700, 390])
                        .band([610, 0, 200, 1000])
                        .form(2),
                    layer(K::Block, [44, 604, 480, 6])
                        .tall([50, 500, 160, 5])
                        .band([830, 90, 146, 10])
                        .form(1),
                    layer(K::Title, [44, 636, 480, 100])
                        .tall([54, 520, 180, 120])
                        .band([830, 130, 146, 220])
                        .set(Grotesk, 700)
                        .most(44),
                    layer(K::Artist, [44, 744, 480, 50])
                        .tall([54, 650, 180, 60])
                        .band([830, 380, 146, 120])
                        .set(Grotesk, 500)
                        .most(28),
                    layer(K::Next, [44, 870, 480, 86])
                        .tall([54, 916, 890, 50])
                        .band([830, 640, 146, 320])
                        .ink(Ink::Paper)
                        .set(Grotesk, 700)
                        .most(40),
                ],
            ),
            Self::Empty => (
                Scheme::Cover,
                None,
                vec![
                    layer(K::Lyric, [80, 240, 840, 480])
                        .tall([80, 280, 840, 440])
                        .band([50, 120, 900, 640])
                        .most(170),
                    layer(K::Next, [80, 780, 840, 90])
                        .tall([80, 760, 840, 80])
                        .band([50, 800, 900, 130])
                        .ink(Ink::Soft)
                        .most(38),
                ],
            ),
        };
        let motion = match self {
            Self::Noir | Self::Pure => Motion::Subtle,
            Self::Kinetic => Motion::Expressive,
            _ => Motion::Balanced,
        };
        Piece { from: self, scheme, back, ground: 100, shape: Shape::Whole, motion, layers }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_piece_is_whole_and_survives_a_file() {
        for start in Start::ALL {
            let piece = start.piece();
            let mut tamed = piece.clone();
            tamed.tame();
            assert_eq!(tamed, piece, "{start:?} breaks its own rules");
            let text = toml::to_string(&piece).expect("text");
            assert_eq!(toml::from_str::<Piece>(&text).expect("reads"), piece, "{text}");
            assert!(piece.layers.iter().any(|layer| layer.kind.sings()), "{start:?} shows no words");
        }
    }

    /// Upright and very wide stages have layouts of their own, not a squeezed one.
    #[test]
    fn every_ready_made_layer_has_a_place_on_each_form_of_stage() {
        for start in Start::ALL.iter().filter(|start| **start != Start::Empty) {
            for layer in start.piece().layers {
                let whole = layer.place == [0, 0, 1000, 1000];
                assert!(
                    whole || (layer.tall.is_some() && layer.band.is_some()),
                    "{start:?} {:?}",
                    layer.kind
                );
            }
        }
        assert_eq!(Format::of(1920.0, 1080.0), Format::Wide);
        assert_eq!(Format::of(1000.0, 1000.0), Format::Wide);
        assert_eq!(Format::of(1080.0, 1920.0), Format::Tall);
        assert_eq!(Format::of(1240.0, 340.0), Format::Band);
    }

    #[test]
    fn files_with_nonsense_are_tamed_and_unknown_words_refused() {
        let text = "layers = [{ kind = \"lyric\", place = [9000, -9000, 0, 30000], form = 200, turn = 900 }]";
        let mut piece: Piece = toml::from_str(text).expect("reads");
        piece.tame();
        let layer = &piece.layers[0];
        assert!(layer.place[0] <= 980 && layer.place[2] >= 2 && layer.form == 3 && layer.turn == 180);
        assert!(toml::from_str::<Piece>("layers = [{ kind = \"virus\", place = [0, 0, 1, 1] }]").is_err());
        let many = vec![Layer::new(Kind::Lyric, [0, 0, 100, 100]); 90];
        let mut piece = Piece { layers: many, ..Piece::default() };
        piece.tame();
        assert_eq!(piece.layers.len(), MOST);
    }
}
