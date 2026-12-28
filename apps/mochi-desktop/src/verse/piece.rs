//! Compositions: what a song looks like when it fills a stage.
//!
//! A piece is a list of layers, and nothing about it is code: the ready-made ones are the
//! same kind of data that people make in the studio, save and give away. Places are in
//! thousandths of the stage. A layer can have another place on upright stages and on very
//! wide ones, because making everything smaller is not a layout.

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
        /// The one after it.
        Next "Next line",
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
                | Self::Next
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
        matches!(self, Self::Lyric | Self::Next | Self::Verse | Self::Letters | Self::Space)
    }

    /// What its different forms are called. The first is the usual one.
    pub const fn forms(self) -> &'static [&'static str] {
        match self {
            Self::Lyric | Self::Title | Self::Artist | Self::Text => &["Set in lines", "Rows of one width"],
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
        /// Nothing: the desktop shows through.
        Clear "Nothing",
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
        #[default]
        Wide "Wide",
        Square "Square",
        Upright "Upright",
        Band "Band",
        /// Everything that is free.
        Whole "The whole desktop",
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
}

list! {
    /// The ready-made pieces, and an empty stage.
    Start {
        #[default]
        Monument "Typographic Monument",
        Record "The 3D Record",
        Noir "Cinema Noir",
        Geometry "Generative Geometry",
        Editorial "Editorial Giant",
        Spatial "Spatial Verse",
        Data "Data Sonic",
        Abstract "Abstract Canvas",
        Pure "Pure Lyric",
        Universe "Album Universe",
        Poster "Music Poster",
        Empty "Your own canvas",
    }
}

impl Start {
    /// All but the empty stage.
    pub const READY: &[Self] = Self::ALL.split_at(Self::ALL.len() - 1).0;

    /// The idea of it in one sentence.
    pub const fn about(self) -> &'static str {
        match self {
            Self::Monument => "The line stands there as a building does: solid, lit, and larger than you.",
            Self::Record => "Sleeve and record as you would hold them, and the words beside them.",
            Self::Noir => "One lamp, a face half in the dark, and credits.",
            Self::Geometry => "Circles that share one middle. Each hears its own part of the music.",
            Self::Editorial => "A spread in a music magazine: headline, picture, and a lot of white.",
            Self::Spatial => "The verse as a room. The next lines wait further back.",
            Self::Data => "An instrument: everything has a scale, and nothing is made up.",
            Self::Abstract => "Cut paper in the colours of the song, laid out new for each one.",
            Self::Pure => "The words. Nothing else.",
            Self::Universe => "The artwork is the place, and lights everything in it.",
            Self::Poster => "The bill on the wall of a small venue.",
            Self::Empty => "One line on paper. The rest is up to you.",
        }
    }

    pub fn piece(self) -> Piece {
        use Font::*;
        use Kind as K;
        use Side::{Middle, Right};
        let layer = Layer::new;
        let (scheme, shape, layers) = match self {
            // The letters are the artwork, so nothing competes with them.
            Self::Monument => (
                Scheme::Paper,
                Shape::Wide,
                vec![
                    layer(K::Letters, [15, 5, 970, 905])
                        .tall([40, 120, 920, 660])
                        .band([20, 20, 760, 960])
                        .set(Heavy, 900)
                        .air(-18)
                        .ink(Ink::Accent)
                        .made(Stuff::Lacquer, Light::Low)
                        .depth(120)
                        .view(-24, 10),
                    layer(K::Facts, [44, 905, 620, 52]).tall([60, 900, 700, 40]).band([850, 740, 140, 200]),
                    layer(K::Number, [800, 905, 156, 52])
                        .tall([760, 900, 180, 40])
                        .band([800, 120, 180, 120])
                        .side(Right)
                        .most(26)
                        .set(Grotesk, 600),
                ],
            ),
            Self::Record => (
                Scheme::Night,
                Shape::Wide,
                vec![
                    layer(K::Record, [0, 20, 590, 960])
                        .tall([40, 30, 920, 500])
                        .band([0, 0, 380, 1000])
                        .made(Stuff::Ceramic, Light::Studio)
                        .view(26, 9),
                    layer(K::Title, [612, 96, 340, 100])
                        .tall([80, 560, 840, 60])
                        .band([400, 90, 380, 120])
                        .set(Grotesk, 600)
                        .most(40),
                    layer(K::Artist, [612, 208, 340, 60])
                        .tall([80, 605, 840, 40])
                        .band([400, 200, 380, 90])
                        .ink(Ink::Soft)
                        .set(Grotesk, 400)
                        .most(30),
                    layer(K::Block, [612, 290, 340, 3])
                        .tall([80, 660, 840, 2])
                        .band([400, 330, 560, 5])
                        .form(1)
                        .ink(Ink::Soft)
                        .solid(40),
                    layer(K::Lyric, [612, 330, 350, 400])
                        .tall([80, 690, 840, 210])
                        .band([400, 390, 560, 520])
                        .set(Didone, 400)
                        .most(104),
                    layer(K::Next, [612, 780, 350, 90])
                        .tall([80, 920, 840, 50])
                        .band([800, 90, 160, 200])
                        .ink(Ink::Soft)
                        .set(Didone, 400)
                        .most(38),
                ],
            ),
            Self::Noir => (
                Scheme::Grey,
                Shape::Wide,
                vec![
                    layer(K::Cover, [520, 0, 480, 1000])
                        .tall([0, 0, 1000, 560])
                        .band([660, 0, 340, 1000])
                        .form(4),
                    layer(K::Artist, [70, 96, 380, 44])
                        .tall([80, 610, 840, 28])
                        .band([50, 120, 500, 80])
                        .set(Grotesk, 500)
                        .air(320)
                        .capitals()
                        .ink(Ink::Soft)
                        .most(25),
                    layer(K::Lyric, [66, 420, 430, 390])
                        .tall([76, 670, 850, 220])
                        .band([46, 280, 590, 520])
                        .set(Didone, 400)
                        .air(30)
                        .capitals()
                        .room(Room::Airy)
                        .most(92),
                    layer(K::Title, [70, 880, 380, 40])
                        .tall([80, 930, 840, 26])
                        .band([50, 850, 500, 80])
                        .set(Grotesk, 400)
                        .air(320)
                        .capitals()
                        .ink(Ink::Soft)
                        .most(23),
                ],
            ),
            Self::Geometry => (
                Scheme::Colour,
                Shape::Wide,
                vec![
                    layer(K::Shapes, [470, -160, 760, 1320])
                        .tall([-120, 330, 1240, 760])
                        .band([560, -300, 460, 1600]),
                    layer(K::Lyric, [56, 90, 420, 640])
                        .tall([70, 70, 860, 300])
                        .band([40, 100, 540, 640])
                        .set(Grotesk, 700)
                        .air(-30)
                        .room(Room::Tight)
                        .most(120),
                    layer(K::Facts, [58, 880, 300, 56]).tall([72, 920, 500, 36]).band([42, 800, 300, 140]),
                ],
            ),
            Self::Editorial => (
                Scheme::Paper,
                Shape::Wide,
                vec![
                    layer(K::Block, [44, 56, 912, 9]).tall([60, 40, 880, 6]).band([30, 60, 940, 12]).form(1),
                    layer(K::Title, [38, 78, 918, 320])
                        .tall([56, 60, 888, 200])
                        .band([26, 90, 420, 420])
                        .set(Didone, 600)
                        .air(-34)
                        .most(400),
                    layer(K::Artist, [44, 436, 240, 60])
                        .tall([60, 282, 420, 36])
                        .band([30, 540, 300, 110])
                        .set(Grotesk, 600)
                        .most(27),
                    layer(K::Cover, [44, 510, 236, 400]).tall([60, 700, 420, 260]).band([780, 130, 190, 760]),
                    layer(K::Block, [312, 446, 644, 2])
                        .tall([60, 336, 880, 2])
                        .band([470, 130, 2, 760])
                        .form(1)
                        .solid(50),
                    layer(K::Lyric, [308, 474, 640, 310])
                        .tall([56, 356, 890, 300])
                        .band([500, 110, 260, 640])
                        .set(Didone, 400)
                        .air(-10)
                        .ink(Ink::Accent)
                        .most(128),
                    layer(K::Next, [312, 812, 470, 98])
                        .tall([520, 700, 420, 160])
                        .band([500, 780, 260, 130])
                        .set(Book, 400)
                        .ink(Ink::Soft)
                        .most(32),
                    layer(K::Number, [820, 850, 136, 60])
                        .tall([700, 900, 240, 50])
                        .band([30, 780, 200, 130])
                        .side(Right)
                        .set(Didone, 400)
                        .most(46),
                ],
            ),
            Self::Spatial => (
                Scheme::Night,
                Shape::Wide,
                vec![
                    layer(K::Space, [0, 0, 1000, 1000])
                        .set(Grotesk, 700)
                        .air(-24)
                        .made(Stuff::Chalk, Light::Low)
                        .depth(40)
                        .view(-16, 6),
                    layer(K::Facts, [44, 915, 420, 46]).tall([60, 930, 700, 32]).band([30, 830, 260, 110]),
                ],
            ),
            Self::Data => (
                Scheme::Night,
                Shape::Wide,
                vec![
                    layer(K::Title, [44, 48, 420, 58])
                        .tall([60, 34, 880, 40])
                        .band([24, 60, 240, 120])
                        .set(Grotesk, 600)
                        .most(38),
                    layer(K::Number, [700, 48, 256, 58])
                        .tall([60, 76, 880, 30])
                        .band([24, 190, 240, 110])
                        .form(1)
                        .side(Right)
                        .set(Typed, 400)
                        .ink(Ink::Accent)
                        .most(34),
                    layer(K::Wave, [44, 128, 912, 130]).tall([60, 120, 880, 90]).band([280, 60, 460, 250]),
                    layer(K::Land, [20, 250, 640, 440])
                        .tall([30, 210, 940, 320])
                        .band([270, 250, 480, 740])
                        .view(24, 30),
                    layer(K::Spectrum, [668, 286, 288, 396])
                        .tall([60, 545, 880, 180])
                        .band([770, 60, 210, 560]),
                    layer(K::Loudness, [44, 716, 596, 136])
                        .tall([60, 755, 880, 80])
                        .band([24, 380, 230, 280]),
                    layer(K::Parts, [668, 716, 288, 136]).tall([60, 855, 420, 60]).band([770, 680, 210, 250]),
                    layer(K::Lyric, [44, 880, 912, 76])
                        .tall([60, 930, 880, 50])
                        .band([24, 740, 230, 200])
                        .set(Typed, 400)
                        .most(36),
                ],
            ),
            Self::Abstract => (
                Scheme::Paper,
                Shape::Wide,
                vec![
                    layer(K::Shapes, [0, 0, 1000, 1000]).form(2),
                    layer(K::Lyric, [80, 630, 580, 290])
                        .tall([80, 660, 840, 250])
                        .band([40, 200, 420, 640])
                        .set(Heavy, 900)
                        .air(-36)
                        .room(Room::Tight)
                        .most(116),
                ],
            ),
            Self::Pure => (
                Scheme::Paper,
                Shape::Wide,
                vec![
                    layer(K::Lyric, [80, 130, 840, 740])
                        .tall([80, 180, 840, 640])
                        .band([50, 100, 900, 800])
                        .most(190),
                ],
            ),
            Self::Universe => (
                Scheme::Cover,
                Shape::Wide,
                vec![
                    layer(K::Slab, [40, 0, 520, 1000])
                        .tall([60, 20, 880, 520])
                        .band([0, 0, 380, 1000])
                        .made(Stuff::Ceramic, Light::Low)
                        .view(-30, 6),
                    layer(K::Lyric, [560, 230, 390, 440])
                        .tall([80, 580, 840, 260])
                        .band([400, 140, 540, 560])
                        .set(Grotesk, 600)
                        .air(-16)
                        .most(100),
                    layer(K::Facts, [562, 760, 390, 60]).tall([82, 890, 800, 40]).band([402, 780, 540, 120]),
                ],
            ),
            Self::Poster => (
                Scheme::Colour,
                Shape::Upright,
                vec![
                    layer(K::Title, [44, 40, 912, 380])
                        .tall([50, 34, 900, 150])
                        .band([24, 40, 440, 920])
                        .form(1)
                        .set(Poster, 400)
                        .capitals(),
                    layer(K::Cover, [560, 450, 400, 510])
                        .tall([250, 210, 700, 550])
                        .band([480, 0, 260, 1000])
                        .form(2),
                    layer(K::Block, [44, 510, 480, 6])
                        .tall([50, 210, 160, 5])
                        .band([770, 90, 200, 10])
                        .form(1),
                    layer(K::Artist, [44, 540, 480, 70])
                        .tall([54, 230, 180, 90])
                        .band([770, 130, 200, 200])
                        .set(Grotesk, 700)
                        .most(40),
                    layer(K::Lyric, [44, 650, 480, 240])
                        .tall([54, 780, 890, 140])
                        .band([770, 360, 200, 420])
                        .set(Grotesk, 800)
                        .air(-20)
                        .room(Room::Tight)
                        .ink(Ink::Paper)
                        .most(84),
                    layer(K::Facts, [44, 920, 480, 44]).tall([54, 935, 890, 32]).band([770, 840, 200, 110]),
                ],
            ),
            Self::Empty => {
                (Scheme::Paper, Shape::Wide, vec![layer(K::Lyric, [100, 300, 800, 400]).side(Middle)])
            }
        };
        let motion = if matches!(self, Self::Noir | Self::Pure) { Motion::Subtle } else { Motion::Balanced };
        Piece { from: self, scheme, shape, motion, layers }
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
        assert!(layer.place[0] <= 980 && layer.place[2] >= 2 && layer.form == 1 && layer.turn == 180);
        assert!(toml::from_str::<Piece>("layers = [{ kind = \"virus\", place = [0, 0, 1, 1] }]").is_err());
        let many = vec![Layer::new(Kind::Lyric, [0, 0, 100, 100]); 90];
        let mut piece = Piece { layers: many, ..Piece::default() };
        piece.tame();
        assert_eq!(piece.layers.len(), MOST);
    }
}
