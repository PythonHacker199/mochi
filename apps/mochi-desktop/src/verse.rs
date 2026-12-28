//! MusicVerse: a player and large lyrics on the desktop.
//!
//! A [`Mix`] says how it looks. Themes are ready-made mixes, and people keep
//! their own as small files. The song, its lyrics and the sound come from the
//! same places as for the notch and the widgets.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use mochi_design::prefs::Design;
use mochi_music::{Lyrics, Track};
use mochi_paint::{Canvas, Picture, Rect, Resources};
use serde::{Deserialize, Serialize};

use crate::backdrop::Behind;
use crate::colors::{Gradient, Trio};
use crate::effects::Effect;
use crate::layout::nearest_free;
use crate::media::Playing;
use crate::mixer::Volume;
use crate::player::{Next, progress_wake};
use crate::settings::WidgetSize;
use crate::sound::{Bands, Heard};
use crate::touch::Touch;
use piece::{Back, Font, Piece, Shape, Start};
use stage::Why;
use style::{Moves, Palette};

/// Something with a fixed list of values, each with a name for the person.
macro_rules! list {
    ($(#[$about:meta])* $name:ident { $($(#[$note:meta])* $value:ident $label:literal),+ $(,)? }) => {
        $(#[$about])*
        #[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
        #[serde(rename_all = "kebab-case")]
        pub enum $name { $($(#[$note])* $value),+ }

        impl $name {
            pub const ALL: &[Self] = &[$(Self::$value),+];

            pub const fn label(self) -> &'static str {
                match self { $(Self::$value => $label),+ }
            }
        }
    };
}

pub mod colours;
pub mod controls;
pub mod desk;
pub mod graphs;
pub mod letters;
pub mod piece;
pub mod players;
pub mod shapes;
pub mod stage;
pub mod style;
pub mod visuals;
pub mod words;

list! {
    /// The player.
    Form {
        /// Artwork, names, time and buttons on one card.
        #[default]
        #[serde(rename = "glass")]
        Card "Floating card",
        /// Small, and larger under the pointer.
        Capsule "Capsule",
        /// The artwork is the player.
        #[serde(rename = "living")]
        Album "Album cover",
        /// One row of text on the wallpaper.
        #[serde(rename = "quiet")]
        Line "Minimal line",
        /// Wide, with the title in large type.
        Cinema "Cinematic",
        #[serde(rename = "console")]
        Receiver "Receiver",
        Side "Side panel",
        /// Older themes without a player. [`Mix::show_player`] says that now.
        None "No player",
    }
}

impl Form {
    /// The ones to choose from.
    pub const SHOWN: &[Self] = Self::ALL.split_at(Self::ALL.len() - 1).0;
}

list! {
    /// How the lyrics look and move. The other names are looks of version 0.5.0 that
    /// went, and lead to the one that comes closest.
    Look {
        #[default]
        #[serde(rename = "cinema", alias = "spotlight", alias = "tunnel")]
        Subtitle "Subtitle",
        #[serde(alias = "rain")]
        Poetry "Poetry",
        #[serde(rename = "kinetic", alias = "column", alias = "orbit", alias = "hologram")]
        Performance "Performance",
        Cover "Album art",
        #[serde(alias = "waves")]
        Karaoke "Karaoke",
        #[serde(alias = "floating", alias = "dust")]
        Dream "Dream",
        Magazine "Magazine",
        #[serde(alias = "liquid")]
        Pure "Pure type",
        #[serde(rename = "nerves", alias = "stars")]
        Linked "Linked words",
        Typewriter "Typewriter",
        Collage "Paper collage",
        Terminal "Terminal",
    }
}

list! {
    /// A place on the screen.
    Spot {
        TopLeft "Top left",
        Top "Top",
        TopRight "Top right",
        Left "Left",
        #[default]
        Middle "Middle",
        Right "Right",
        BottomLeft "Bottom left",
        Bottom "Bottom",
        BottomRight "Bottom right",
    }
}

list! {
    Face {
        /// The one that belongs to the look.
        #[default]
        Own "As the look",
        Theme "Theme",
        Serif "Serif",
        Typed "Typed",
        Sign "Road sign",
        Hand "Handwritten",
    }
}

impl Face {
    pub const fn font(self) -> Option<&'static str> {
        match self {
            Self::Own => None,
            Self::Theme => Some(mochi_design::prefs::DEFAULT_FONT),
            Self::Serif => Some("Sitka Display"),
            Self::Typed => Some("Cascadia Mono"),
            Self::Sign => Some("Bahnschrift"),
            Self::Hand => Some("Segoe Print"),
        }
    }
}

list! {
    /// What lies behind the lyrics.
    Ground {
        /// The one that belongs to the look.
        #[default]
        Own "As the look",
        Bare "Nothing",
        Shade "Soft shade",
        Panel "Panel",
        Cover "Colours of the cover",
    }
}

list! {
    /// How much moves when something changes. It never decides when that is.
    Motion { Subtle "Subtle", #[default] Balanced "Balanced", Expressive "Expressive" }
}

/// What version 0.5.0 had instead of [`Motion`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Pace {
    Slow,
    Normal,
    Quick,
}

list! {
    /// Room between lines.
    Room { Tight "Tight", #[default] Normal "Normal", Airy "Airy" }
}

impl Room {
    pub const fn factor(self) -> f32 {
        match self {
            Self::Tight => 0.86,
            Self::Normal => 1.0,
            Self::Airy => 1.24,
        }
    }
}

list! {
    /// What moves with the sound.
    Visual {
        #[default]
        None "None",
        Wave "Fine wave",
        #[serde(alias = "bars", alias = "towers")]
        Mirror "Mirrored bars",
        #[serde(alias = "loop", alias = "pulse")]
        Ring "Round spectrum",
        Field "Dot field",
        Lights "Cover light",
        Flow "Ridge lines",
        Shapes "Squares",
    }
}

list! {
    /// Pictures per second, and how much detail.
    Quality { Low "Low", #[default] Balanced "Balanced", High "High", Most "Maximum" }
}

impl Quality {
    /// Seconds between two pictures of something that moves all the time. 0 for every
    /// picture the screen shows. A line that comes in is always drawn smoothly.
    pub const fn tick(self) -> f32 {
        match self {
            Self::Low => 0.066,
            Self::Balanced => 0.033,
            Self::High | Self::Most => 0.0,
        }
    }

    pub const fn detail(self) -> f32 {
        match self {
            Self::Low => 0.5,
            Self::Balanced => 1.0,
            Self::High => 1.4,
            Self::Most => 1.8,
        }
    }
}

list! {
    /// The keys that hide and show it, from any app.
    Keys {
        Off "No shortcut",
        #[default]
        AltM "Ctrl + Alt + M",
        ShiftM "Ctrl + Shift + M",
        AltL "Ctrl + Alt + L",
    }
}

/// How solid it can be, in percent.
pub const SOLID: [u8; 4] = [100, 85, 70, 50];

/// How MusicVerse looks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Mix {
    /// The layers. What is off keeps its choices.
    pub show_player: bool,
    pub lyrics: bool,
    pub show_sound: bool,
    pub cover: bool,
    pub player: Form,
    pub player_at: Spot,
    /// What the player is made of.
    pub made_of: Effect,
    pub look: Look,
    pub lyrics_at: Spot,
    pub size: WidgetSize,
    pub face: Face,
    pub room: Room,
    pub ground: Ground,
    pub colors: Gradient,
    pub solid: u8,
    pub motion: Motion,
    pub visual: Visual,
    /// Only read, from older files.
    #[serde(skip_serializing)]
    pub pace: Option<Pace>,
}

impl Default for Mix {
    fn default() -> Self {
        Self {
            show_player: true,
            lyrics: true,
            show_sound: true,
            cover: true,
            player: Form::Card,
            player_at: Spot::BottomLeft,
            made_of: Effect::Acrylic,
            look: Look::Subtitle,
            lyrics_at: Spot::Middle,
            size: WidgetSize::Medium,
            face: Face::Own,
            room: Room::Normal,
            ground: Ground::Own,
            colors: Gradient::Cover,
            solid: 100,
            motion: Motion::Balanced,
            visual: Visual::None,
            pace: None,
        }
    }
}

list! {
    /// Ready-made mixes. They are only a start: everything can be changed after.
    Preset {
        #[default]
        MidnightGlass "Midnight Glass",
        AuroraDreams "Aurora Dreams",
        CyberpunkPulse "Cyberpunk Pulse",
        MinimalPoetry "Minimal Poetry",
        VelvetCinema "Velvet Cinema",
        NeonHorizon "Neon Horizon",
        SoftPastel "Soft Pastel",
        DarkAcademia "Dark Academia",
        CosmicDrift "Cosmic Drift",
        RetroWave "Retro Wave",
        LiquidDreams "Liquid Dreams",
        Monochrome "Monochrome Studio",
        JapaneseZen "Japanese Zen",
        ElectricBlue "Electric Blue",
        SunsetBoulevard "Sunset Boulevard",
    }
}

impl Preset {
    pub fn mix(self) -> Mix {
        let base = Mix::default();
        match self {
            Self::MidnightGlass => Mix { made_of: Effect::Glass, colors: Gradient::Moonlight, ..base },
            Self::AuroraDreams => Mix {
                player: Form::Line,
                player_at: Spot::Bottom,
                look: Look::Dream,
                colors: Gradient::Aurora,
                ..base
            },
            Self::CyberpunkPulse => Mix {
                player: Form::Receiver,
                player_at: Spot::BottomRight,
                look: Look::Performance,
                colors: Gradient::Candy,
                motion: Motion::Expressive,
                ..base
            },
            Self::MinimalPoetry => Mix {
                player: Form::Line,
                look: Look::Poetry,
                lyrics_at: Spot::Left,
                cover: false,
                colors: Gradient::Moonlight,
                motion: Motion::Subtle,
                ..base
            },
            Self::VelvetCinema => Mix {
                player: Form::Line,
                player_at: Spot::Bottom,
                look: Look::Cover,
                colors: Gradient::Cover,
                ..base
            },
            Self::NeonHorizon => Mix {
                player: Form::Capsule,
                player_at: Spot::Bottom,
                look: Look::Linked,
                colors: Gradient::Ocean,
                visual: Visual::Wave,
                ..base
            },
            Self::SoftPastel => Mix {
                made_of: Effect::Opaque,
                look: Look::Karaoke,
                ground: Ground::Panel,
                colors: Gradient::Candy,
                ..base
            },
            Self::DarkAcademia => Mix {
                player: Form::Side,
                player_at: Spot::Right,
                look: Look::Typewriter,
                colors: Gradient::Ember,
                ..base
            },
            Self::CosmicDrift => Mix {
                player: Form::Album,
                player_at: Spot::Right,
                look: Look::Dream,
                colors: Gradient::Cover,
                visual: Visual::Field,
                ..base
            },
            Self::RetroWave => {
                Mix { player: Form::Receiver, look: Look::Terminal, colors: Gradient::Sunset, ..base }
            }
            Self::LiquidDreams => Mix {
                player: Form::Album,
                player_at: Spot::Left,
                look: Look::Pure,
                colors: Gradient::Cover,
                visual: Visual::Flow,
                ..base
            },
            Self::Monochrome => Mix {
                player: Form::Cinema,
                player_at: Spot::Bottom,
                made_of: Effect::Opaque,
                look: Look::Karaoke,
                colors: Gradient::Moonlight,
                ..base
            },
            Self::JapaneseZen => Mix {
                player: Form::Line,
                player_at: Spot::BottomRight,
                look: Look::Poetry,
                lyrics_at: Spot::Right,
                colors: Gradient::Theme,
                motion: Motion::Subtle,
                room: Room::Airy,
                ..base
            },
            Self::ElectricBlue => Mix {
                player: Form::Capsule,
                player_at: Spot::Top,
                look: Look::Performance,
                colors: Gradient::Ocean,
                motion: Motion::Expressive,
                visual: Visual::Ring,
                ..base
            },
            Self::SunsetBoulevard => Mix { look: Look::Magazine, colors: Gradient::Sunset, ..base },
        }
    }
}

/// One row of settings, that can go back to how the theme has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Player,
    MadeOf,
    Size,
    Solid,
    Look,
    Face,
    Room,
    Ground,
    Colors,
    Motion,
    Visual,
}

impl Mix {
    /// Whether a row is as in the other mix.
    pub fn agrees(&self, other: &Self, part: Part) -> bool {
        let mut changed = *self;
        changed.take(other, part);
        changed == *self
    }

    /// Takes over one row from the other mix.
    pub fn take(&mut self, other: &Self, part: Part) {
        match part {
            Part::Player => (self.player, self.player_at) = (other.player, other.player_at),
            Part::MadeOf => self.made_of = other.made_of,
            Part::Size => self.size = other.size,
            Part::Solid => self.solid = other.solid,
            Part::Look => (self.look, self.lyrics_at) = (other.look, other.lyrics_at),
            Part::Face => self.face = other.face,
            Part::Room => self.room = other.room,
            Part::Ground => self.ground = other.ground,
            Part::Colors => self.colors = other.colors,
            Part::Motion => self.motion = other.motion,
            Part::Visual => self.visual = other.visual,
        }
    }

    /// Whether something moves with the sound.
    pub fn dances(&self) -> bool {
        (self.show_sound && self.visual != Visual::None) || (self.show_player && self.player.dances())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(default)]
pub struct Options {
    pub on: bool,
    /// In front of other windows, and not on the desktop.
    pub front: bool,
    /// Only while something plays.
    pub only_playing: bool,
    /// Less movement on battery.
    pub calm: bool,
    /// Listen to what the speakers play. Off until the person wants it.
    pub listen: bool,
    pub quality: Quality,
    pub keys: Keys,
    /// The name of the screen. Empty for the main one.
    pub screen: String,
    /// Where the person put them. These win over the places in the mix.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub player_moved: Option<(i32, i32)>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lyrics_moved: Option<(i32, i32)>,
    /// The theme that the mix began as.
    pub from: Preset,
    pub mix: Mix,
    /// Which of the two MusicVerse is: immersive, lyrics that fill a screen, or compact, the
    /// player and the lyrics of the mix. Files from before had no such word, and stay as
    /// they were.
    #[serde(default = "no")]
    pub staged: bool,
    /// Compositions of 0.8.0 were panels only because there was nothing else.
    #[serde(default = "no")]
    pub grown: bool,
    /// Artwork and graphs in every composition. `None` for as it is composed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub art: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub graphs: Option<bool>,
    /// The composition. It stays here while the mix is shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<Piece>,
    /// How much later all lyrics should be, in milliseconds. Speakers and headphones
    /// without a cable often play a little late.
    pub delay: i32,
    /// How much later the lyrics of a song should be, in milliseconds.
    pub later: Vec<Later>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Later {
    pub song: String,
    pub by: i32,
}

/// The largest correction for all songs, in milliseconds.
pub const MOST_DELAY: i32 = 2000;
/// Corrections for more songs than this are forgotten, oldest first.
const MOST_LATER: usize = 300;

impl Default for Options {
    fn default() -> Self {
        Self {
            on: false,
            front: false,
            only_playing: true,
            calm: true,
            listen: false,
            quality: Quality::default(),
            keys: Keys::default(),
            screen: String::new(),
            player_moved: None,
            lyrics_moved: None,
            from: Preset::default(),
            mix: Preset::default().mix(),
            staged: true,
            grown: true,
            art: None,
            graphs: None,
            stage: Some(Start::default().piece()),
            delay: 0,
            later: Vec::new(),
        }
    }
}

/// The answer of files that do not know the question.
fn no() -> bool {
    false
}

/// What the person can change about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    On,
    /// Out of sight until it is asked for again.
    Hide,
    /// Enter the immersive screen, or leave it.
    Full,
    /// The player and the lyrics of the mix from now on.
    Compact,
    /// Something about the composition that is shown.
    Dress(Dress),
    Front,
    OnlyPlaying,
    Calm,
    Listen,
    Quality(Quality),
    Keys(Keys),
    /// One of the screens, by number.
    Screen(usize),
    Player(Form),
    PlayerAt(Spot),
    MadeOf(Effect),
    Cover,
    Lyrics,
    Look(Look),
    LyricsAt(Spot),
    /// Let the pointer take hold of the lyrics.
    MoveLyrics,
    Size(WidgetSize),
    Face(Face),
    Room(Room),
    Ground(Ground),
    Colors(Gradient),
    Solid(u8),
    Motion(Motion),
    Visual(Visual),
    /// The layers.
    ShowPlayer,
    ShowSound,
    /// One row, or everything, as the theme has it.
    Reset(Part),
    ResetAll,
    Preset(Preset),
    /// One of the ready-made compositions.
    Stage(Start),
    /// The same, and the screen is filled with it.
    Enter(Start),
    /// Show the composition, or the player and the lyrics again.
    Staged,
    /// The form of the composition on the desktop.
    Shape(Shape),
    /// One of the person's own mixes.
    Mine(usize),
    Rename(usize),
    /// The same once more, to try something else with it.
    Copy(usize),
    Forget(usize),
    Save,
    /// A mix from a file.
    Bring,
    /// The mix that is shown, into a file somewhere.
    Export,
    /// The folder with the own mixes.
    Folder,
    /// How much later the lyrics of this song come, in milliseconds. Less than 0 is sooner.
    LaterTo(i32),
    /// All lyrics later, for speakers that play late.
    Delay(i32),
    /// Turn lyrics without times.
    Turn(i8),
    /// Something in the timing editor.
    Desk(Desk),
    /// Files and words of the composition on the canvas.
    Work(Work),
}

/// What can be changed while the lyrics fill the screen. Each click goes one further.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dress {
    Next,
    Previous,
    Font,
    Back,
    Ground,
    Motion,
    Art,
    Graphs,
}

/// The one after this, and then from the beginning.
fn after<T: Copy + PartialEq>(all: &[T], now: T) -> T {
    let at = all.iter().position(|one| *one == now).map_or(0, |at| at + 1);
    all[at % all.len()]
}

/// What the canvas cannot do alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// Show the draft on the desktop.
    Use,
    /// Write it into the theme it came from, or into a new one.
    Save,
    SaveAs,
    Export,
    /// Type the words of the chosen layer.
    Words,
}

/// What can be done with the lyrics in the timing editor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Desk {
    /// Open the editor with the lyrics of the song, and leave it.
    Open,
    Close,
    /// Take them from a file, or write a new page.
    Import,
    New,
    Save,
    /// As they were before they were saved the last time.
    Restore,
    /// As they were when the editor opened.
    Discard,
    Undo,
    Redo,
    /// The chosen row starts now.
    Tap,
    /// Work on this row.
    Row(usize),
    /// Play from a little before this row.
    Play(usize),
    /// This row starts now.
    Now(usize),
    /// This row starts so many milliseconds later.
    Nudge(usize, i32),
    /// Nobody knows when this row starts.
    Clear(usize),
    Text(usize),
    /// Type the time.
    Time(usize),
    Add(usize),
    Remove(usize),
    Up(usize),
    Down(usize),
    /// All rows, in milliseconds.
    Shift(i32),
    /// Up and down the page, in rows.
    Scroll(i32),
}

impl Options {
    /// Changes everything that is only a setting. Returns false for the rest.
    pub fn apply(&mut self, change: Change) -> bool {
        // Whoever chooses a player or a look wants to see it. The composition is kept.
        if matches!(
            change,
            Change::Player(_) | Change::Look(_) | Change::Visual(_) | Change::ShowPlayer | Change::ResetAll
        ) {
            self.staged = false;
        }
        let mix = &mut self.mix;
        match change {
            Change::On => self.on = !self.on,
            Change::Front => self.front = !self.front,
            Change::OnlyPlaying => self.only_playing = !self.only_playing,
            Change::Calm => self.calm = !self.calm,
            Change::Listen => self.listen = !self.listen,
            Change::Quality(quality) => self.quality = quality,
            Change::Keys(keys) => self.keys = keys,
            Change::Player(form) => {
                (mix.player, mix.show_player, self.player_moved) = (form, true, None);
            }
            Change::PlayerAt(spot) => (mix.player_at, self.player_moved) = (spot, None),
            Change::MadeOf(effect) => mix.made_of = effect,
            Change::Cover => mix.cover = !mix.cover,
            Change::Lyrics => mix.lyrics = !mix.lyrics,
            Change::Look(look) => (mix.look, mix.lyrics) = (look, true),
            Change::LyricsAt(spot) => (mix.lyrics_at, self.lyrics_moved) = (spot, None),
            Change::Size(size) => mix.size = size,
            Change::Face(face) => mix.face = face,
            Change::Room(room) => mix.room = room,
            Change::Ground(ground) => mix.ground = ground,
            Change::Colors(colors) => mix.colors = colors,
            Change::Solid(solid) => mix.solid = solid.clamp(30, 100),
            Change::Motion(motion) => mix.motion = motion,
            Change::Visual(visual) => (mix.visual, mix.show_sound) = (visual, true),
            Change::ShowPlayer => mix.show_player = !mix.show_player,
            Change::ShowSound => mix.show_sound = !mix.show_sound,
            Change::Reset(part) => {
                mix.take(&self.from.mix(), part);
                match part {
                    Part::Player => self.player_moved = None,
                    Part::Look => self.lyrics_moved = None,
                    _ => {}
                }
            }
            Change::ResetAll => self.use_mix(self.from.mix()),
            Change::Preset(preset) => {
                self.from = preset;
                self.use_mix(preset.mix());
            }
            Change::Stage(start) => self.use_piece(start.piece()),
            Change::Compact => self.staged = false,
            Change::Dress(dress) => self.dress(dress),
            Change::Staged => self.staged = !self.staged,
            Change::Shape(shape) => {
                if let Some(piece) = &mut self.stage {
                    piece.shape = shape;
                }
                self.lyrics_moved = None;
            }
            Change::Delay(by) => self.delay = by.clamp(-MOST_DELAY, MOST_DELAY),
            _ => return false,
        }
        true
    }

    /// Whoever picks a theme wants to see it.
    pub fn use_mix(&mut self, mix: Mix) {
        (self.mix, self.on, self.staged) = (mix, true, false);
        (self.player_moved, self.lyrics_moved) = (None, None);
    }

    fn dress(&mut self, dress: Dress) {
        let art = self.dressed().is_some_and(|piece| piece.shows_art());
        let graphs = self.dressed().is_some_and(|piece| piece.shows_graphs());
        let piece = self.stage.get_or_insert_default();
        match dress {
            Dress::Next | Dress::Previous => {
                let all = Start::READY;
                let at = all.iter().position(|start| *start == piece.from).unwrap_or(0);
                let by = if dress == Dress::Next { 1 } else { all.len() - 1 };
                let shape = piece.shape;
                *piece = Piece { shape, ..all[(at + by) % all.len()].piece() };
            }
            Dress::Font => {
                let now =
                    piece.seen().find(|layer| layer.kind.leads()).map_or(Font::Song, |layer| layer.font);
                let new = after(Font::ALL, now);
                for layer in piece.layers.iter_mut().filter(|layer| layer.kind.leads()) {
                    (layer.font, layer.weight) = (new, 0);
                }
            }
            Dress::Back => piece.back = Some(after(Back::ALL, piece.backing())),
            Dress::Ground => piece.ground = after(&[100, 85, 70, 50], piece.ground),
            Dress::Motion => piece.motion = after(Motion::ALL, piece.motion),
            Dress::Art => self.art = Some(!art),
            Dress::Graphs => self.graphs = Some(!graphs),
        }
    }

    /// The composition as it is shown, with or without artwork and graphs.
    pub fn dressed(&self) -> Option<Cow<'_, Piece>> {
        self.piece().map(|piece| piece.dressed(self.art, self.graphs))
    }

    pub fn use_piece(&mut self, piece: Piece) {
        // One that is only changed stays where the person put it.
        if self.piece().is_none_or(|old| old.shape != piece.shape) {
            self.lyrics_moved = None;
        }
        (self.stage, self.staged, self.on) = (Some(piece), true, true);
    }

    /// The composition, if one is shown.
    pub fn piece(&self) -> Option<&Piece> {
        self.stage.as_ref().filter(|_| self.staged)
    }

    /// Whether this is what is shown.
    pub fn uses(&self, mix: &Mix, stage: Option<&Piece>) -> bool {
        self.on && self.piece() == stage && (stage.is_some() || self.mix == *mix)
    }

    /// Whether there are words to show, once the song has some.
    pub fn sings(&self) -> bool {
        self.piece().map_or(self.mix.lyrics, |piece| piece.seen().any(|layer| layer.kind.sings()))
    }

    /// Takes over a theme from a file.
    pub fn use_saved(&mut self, saved: &Saved) {
        match &saved.stage {
            Some(piece) => {
                self.mix = saved.mix;
                self.use_piece(piece.clone());
            }
            None => self.use_mix(saved.mix),
        }
    }

    /// A file edited by hand can hold anything.
    pub fn tame(&mut self) {
        self.mix.tame();
        self.stage.iter_mut().for_each(Piece::tame);
        if !self.grown {
            // Nobody chose the panel: it was the only way.
            if let Some(piece) = &mut self.stage {
                piece.shape = Shape::Whole;
            }
            self.grown = true;
        }
        if self.stage.is_none() {
            self.stage = Some(Start::default().piece());
        }
        self.delay = self.delay.clamp(-MOST_DELAY, MOST_DELAY);
        let extra = self.later.len().saturating_sub(MOST_LATER);
        self.later.drain(..extra);
        self.later.iter_mut().for_each(|l| l.by = l.by.clamp(-60_000, 60_000));
    }

    /// In milliseconds.
    pub fn later(&self, song: &str) -> i32 {
        self.later.iter().find(|l| l.song == song).map_or(0, |l| l.by)
    }

    pub fn set_later(&mut self, song: &str, by: i32) {
        self.later.retain(|l| l.song != song);
        if by != 0 && !song.is_empty() {
            self.later.push(Later { song: song.to_owned(), by });
        }
        self.tame();
    }

    /// Whether anything moves with the sound.
    pub fn dances(&self) -> bool {
        self.on && self.listen && self.dressed().map_or(self.mix.dances(), |piece| piece.measures())
    }
}

impl Mix {
    pub fn tame(&mut self) {
        self.solid = self.solid.clamp(30, 100);
        if self.player == Form::None {
            (self.player, self.show_player) = (Form::Card, false);
        }
        match self.pace.take() {
            Some(Pace::Slow) => self.motion = Motion::Subtle,
            Some(Pace::Quick) => self.motion = Motion::Expressive,
            _ => {}
        }
        if self.made_of == Effect::Auto {
            self.made_of = Effect::Acrylic;
        }
    }
}

/// Everything that is needed to draw a mix.
#[derive(Clone, Copy)]
pub struct Show<'a> {
    pub res: &'a Resources,
    pub design: &'a Design,
    pub mix: &'a Mix,
    /// A composition that is shown instead of the mix, and what is measured for it.
    pub piece: Option<&'a Piece>,
    pub heard: Option<&'a Heard>,
    /// The part of the screen that is not for the taskbar, if it is not all of it.
    pub safe: Option<Rect>,
    /// Why there are no lyrics, if there are none.
    pub why: Why,
    /// The person's wallpaper, softly blurred.
    pub wall: Option<&'a Picture>,
    pub playing: Option<&'a Playing>,
    pub lyrics: Option<&'a Arc<Lyrics>>,
    /// Where the lyrics are, in seconds. It comes from the song's clock and from nowhere
    /// else.
    pub now: f64,
    /// The first line of lyrics without times, and the keys that turn them.
    pub page: usize,
    pub keys: &'a str,
    /// Seconds for what moves by itself.
    pub time: f32,
    pub volume: Option<Volume>,
    /// The sound, or [`visuals::SILENCE`].
    pub bands: &'a Bands,
    /// Whether MOCHI hears the sound at the moment.
    pub listens: bool,
    /// Nothing may move, only change.
    pub still: bool,
    pub quality: Quality,
    /// Milliseconds since the last picture.
    pub elapsed: f32,
}

impl Show<'_> {
    fn trio(&self, keep: &players::Keep) -> Trio {
        self.mix.colors.trio(self.design, keep.player.colors())
    }

    fn stage<'b>(
        &'b self,
        canvas: &'b Canvas<'b>,
        behind: Option<&'b Behind<'b>>,
        area: Rect,
        trio: Trio,
    ) -> players::Stage<'b> {
        players::Stage {
            canvas,
            res: self.res,
            design: self.design,
            behind,
            area,
            mix: self.mix,
            trio,
            playing: self.playing,
            volume: self.volume,
            bands: self.bands,
            elapsed: self.elapsed,
            still: self.still,
            upwards: false,
        }
    }

    /// The player. `upwards` is for one near the lower edge of the screen.
    pub fn player(
        &self,
        canvas: &Canvas,
        behind: Option<&Behind>,
        area: Rect,
        upwards: bool,
        keep: &mut players::Keep,
        touch: &mut Touch,
    ) -> Next {
        keep.player.take_cover(canvas, self.playing);
        let stage = players::Stage { upwards, ..self.stage(canvas, behind, area, self.trio(keep)) };
        let mut next = Next::Never;
        let all = area.inset(-40.0);
        canvas.faded(all, f32::from(self.mix.solid) / 100.0, || next = keep.draw(&stage, touch));
        if self.mix.player.dances() { next.sooner(self.hears()) } else { next }
    }

    /// The next picture of something that follows the sound.
    fn hears(&self) -> Next {
        let runs = self.playing.is_some_and(Playing::runs);
        match (self.listens && runs, self.bands.iter().any(|band| *band > 0.0)) {
            (false, _) => Next::Never,
            // Quiet: only look again from time to time.
            (true, false) => Next::After(0.12),
            (true, true) if self.still => Next::After(0.25),
            (true, true) if self.quality.tick() > 0.0 => Next::After(self.quality.tick()),
            (true, true) => Next::Frame,
        }
    }

    /// What moves with the sound, and the lyrics in front of it.
    pub fn words(
        &self,
        canvas: &Canvas,
        behind: Option<&Behind>,
        area: Rect,
        keep: &mut players::Keep,
        words: &mut words::Words,
    ) -> Next {
        keep.player.take_cover(canvas, self.playing);
        let trio = self.trio(keep);
        let mut next = Next::Never;
        canvas.faded(area, f32::from(self.mix.solid) / 100.0, || {
            next = self.visuals(canvas, behind, area, trio);
            if let Some(lyrics) = self.lyrics.filter(|_| self.mix.lyrics) {
                let stage = words::Stage {
                    canvas,
                    res: self.res,
                    design: self.design,
                    behind,
                    area,
                    lyrics,
                    mix: self.mix,
                    trio,
                    playing: self.playing,
                    player: &keep.player,
                    now: self.now,
                    page: self.page,
                    keys: self.keys,
                    time: self.time,
                    moves: Moves::of(self.mix.motion, self.still),
                };
                next = next.sooner(words.draw(&stage));
            }
        });
        next
    }

    fn visuals(&self, canvas: &Canvas, behind: Option<&Behind>, area: Rect, trio: Trio) -> Next {
        let words = self.lyrics.is_some() && self.mix.lyrics;
        // A look with a surface of its own hides what lies behind it.
        if !self.mix.show_sound || self.mix.visual == Visual::None || (words && self.mix.look.covers()) {
            return Next::Never;
        }
        let light = Effect::Clear.design(self.design, behind, area).theme.color.text.luminance() < 0.5;
        let palette = Palette::on_picture(trio, light);
        // In front of it people want to read.
        let ink = palette.accent.fade(if words { 0.42 } else { 0.95 });
        let trio = trio.map(|color| color.fade(if words { 0.6 } else { 1.0 }));
        let detail = self.quality.detail();
        visuals::Scene { canvas, area, bands: self.bands, ink, trio, detail }.draw(self.mix.visual);
        self.hears()
    }

    /// A composition.
    pub fn piece(
        &self,
        piece: &Piece,
        canvas: &Canvas,
        behind: Option<&Behind>,
        area: Rect,
        keep: &mut players::Keep,
    ) -> Next {
        // Only for the colours. The compositions show the artwork themselves.
        keep.player.take_cover(canvas, self.playing);
        let light = Effect::Clear.design(self.design, behind, area).theme.color.text.luminance() < 0.5;
        let trio = keep.player.colors();
        keep.stage.draw(&stage::Play {
            canvas,
            res: self.res,
            design: self.design,
            piece,
            area,
            safe: self.safe.unwrap_or(Rect::new(0.0, 0.0, area.w, area.h)),
            why: self.why,
            wall: self.wall,
            playing: self.playing,
            lyrics: self.lyrics,
            now: self.now,
            page: self.page,
            keys: self.keys,
            trio,
            heard: self.heard,
            light,
            still: self.still,
            quality: self.quality,
            time: self.time,
        })
    }

    /// The immersive screen: the composition from edge to edge, and the controls while
    /// somebody asks for them.
    pub fn full(
        &self,
        piece: &Piece,
        canvas: &Canvas,
        behind: Option<&Behind>,
        area: Rect,
        keep: &mut players::Keep,
        touch: &mut Touch,
    ) -> Next {
        let mut next = self.piece(piece, canvas, behind, area, keep);
        touch.targets.clear();
        let safe = self.safe.unwrap_or(area);
        if let Some(left) = keep.curtain.open(touch.pointer, safe, self.time) {
            let trio = self.trio(keep);
            let stage = self.stage(canvas, None, safe, trio);
            controls::draw(&stage, &mut keep.player, piece, safe, touch);
            let playing = self.playing.map_or(Next::Never, progress_wake);
            next = next.sooner(playing).sooner(Next::After(left.max(0.02)));
        } else if let Some(left) = keep.curtain.hint(self.time) {
            controls::hint(canvas, safe, left);
            next = next.sooner(Next::After(if left > 1.0 { left - 1.0 } else { 0.03 }));
        }
        next
    }

    /// The whole mix on a small screen, for the gallery. It cannot be clicked.
    pub fn small(
        &self,
        canvas: &Canvas,
        behind: Option<&Behind>,
        free: Rect,
        taken: &[Rect],
        keep: &mut players::Keep,
        words: &mut words::Words,
    ) -> Next {
        let mut taken = taken.to_vec();
        let mut next = Next::Never;
        let scale = self.mix.size.scale();
        // Nothing of the immersive screen lies on the desktop.
        if self.piece.is_some_and(|piece| piece.shape == Shape::Whole) {
            return next;
        }
        if let Some(piece) = self.piece {
            let place = place_piece(piece, self.mix.lyrics_at, None, &taken, free, (scale, 1.0));
            let Some((rect, scale)) = place else { return next };
            let (area, behind) = lay(rect, scale, behind);
            canvas.placed(rect.x, rect.y, scale, || {
                next = self.piece(piece, canvas, behind.as_ref(), area, keep);
            });
            return next;
        }
        if self.mix.show_player
            && let Some((rect, scale)) =
                arrange(self.mix.player.size(), self.mix.player_at, None, &taken, free, scale)
        {
            taken.push(rect);
            let (area, behind) = lay(rect, scale, behind);
            canvas.placed(rect.x, rect.y, scale, || {
                let upwards = rect.y + rect.h / 2.0 > free.y + free.h / 2.0;
                next = self.player(canvas, behind.as_ref(), area, upwards, keep, &mut Touch::default());
            });
        }
        if (self.mix.lyrics || has_visuals(self.mix))
            && let Some((rect, scale)) =
                arrange(self.mix.look.size(), self.mix.lyrics_at, None, &taken, free, scale)
        {
            let (area, behind) = lay(rect, scale, behind);
            canvas.placed(rect.x, rect.y, scale, || {
                next = next.sooner(self.words(canvas, behind.as_ref(), area, keep, words));
            });
        }
        next
    }
}

/// The area on a canvas that starts at `rect`, and what lies behind it there.
fn lay<'a>(rect: Rect, scale: f32, behind: Option<&Behind<'a>>) -> (Rect, Option<Behind<'a>>) {
    let shift = |whole: Rect| {
        Rect::new((whole.x - rect.x) / scale, (whole.y - rect.y) / scale, whole.w / scale, whole.h / scale)
    };
    let behind = behind.map(|b| Behind { whole: shift(b.whole), ..*b });
    (Rect::new(0.0, 0.0, rect.w / scale, rect.h / scale), behind)
}

/// Whether something of it stays in the background when nothing is sung.
pub fn has_visuals(mix: &Mix) -> bool {
    mix.show_sound && mix.visual != Visual::None
}

/// What a song is called in the settings.
pub fn song_name(track: &Track) -> String {
    format!("{} - {}", track.artist, track.title)
}

/// A song that does not exist, `position` seconds in.
pub fn sample_song(position: f64) -> Playing {
    let track = Track {
        title: "Patch of Sky".into(),
        artist: "The Quiet Clouds".into(),
        album: "Sample".into(),
        duration: SAMPLE_LENGTH,
    };
    let mut playing = Playing::new(track, true, position);
    (playing.shuffle, playing.repeat) = (Some(false), Some(crate::media::Repeat::Off));
    playing
}

/// How a mix is kept in a file, to keep it or to give it to somebody.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Saved {
    pub name: String,
    #[serde(flatten)]
    pub mix: Mix,
    /// A composition. Older versions of MOCHI skip it and show the mix.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stage: Option<Piece>,
}

/// Files with a mix are tiny. Anything larger is something else.
const LARGEST: u64 = 64 * 1024;
const LONGEST_NAME: usize = 40;
/// So many own mixes are listed.
const MOST_MINE: usize = 24;

impl Saved {
    pub fn read(file: &Path) -> Result<Self, String> {
        let size = std::fs::metadata(file).map_err(|error| error.to_string())?.len();
        if size > LARGEST {
            return Err("It is too large for a MusicVerse theme.".into());
        }
        let text = std::fs::read_to_string(file).map_err(|error| error.to_string())?;
        let mut saved: Self = toml::from_str(&text).map_err(|error| error.message().to_owned())?;
        saved.mix.tame();
        saved.stage.iter_mut().for_each(Piece::tame);
        let name = saved.name.split_whitespace().collect::<Vec<_>>().join(" ");
        saved.name = name.chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
        if saved.name.is_empty() { Err("It has no name.".into()) } else { Ok(saved) }
    }

    /// Writes it into `folder`. One with the same name is replaced.
    pub fn write(&self, folder: &Path) -> std::io::Result<PathBuf> {
        std::fs::create_dir_all(folder)?;
        // A name can hold signs that a file name cannot.
        let name: String = self.name.chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
        let file = folder.join(format!("mix-{name}.toml"));
        std::fs::write(&file, toml::to_string(self).map_err(std::io::Error::other)?)?;
        Ok(file)
    }
}

/// The person's own mixes, by name. Files that are something else are left alone.
pub fn mine(folder: &Path) -> Vec<(PathBuf, Saved)> {
    let files = std::fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    let files = files.filter(|file| file.extension().is_some_and(|kind| kind == "toml"));
    let mut found: Vec<_> = files.filter_map(|file| Some((file.clone(), Saved::read(&file).ok()?))).collect();
    found.sort_by_key(|(_, saved)| saved.name.to_lowercase());
    found.truncate(MOST_MINE);
    found
}

/// Where something of this size goes, in pixels.
fn anchor(spot: Spot, area: Rect, (w, h): (f32, f32)) -> (f32, f32) {
    let index = Spot::ALL.iter().position(|other| *other == spot).unwrap_or(4);
    let (across, down) = ((index % 3) as f32 / 2.0, (index / 3) as f32 / 2.0);
    (area.x + (area.w - w) * across, area.y + (area.h - h) * down)
}

/// Finds a place near the wanted one that is free, smaller if it has to be.
/// Returns the place in pixels and the scale. `None` if there is no room at all.
pub fn arrange(
    size: (f32, f32),
    spot: Spot,
    moved: Option<(i32, i32)>,
    taken: &[Rect],
    free: Rect,
    scale: f32,
) -> Option<(Rect, f32)> {
    let edge = (EDGE * scale).round();
    [1.0, 0.86, 0.72, 0.6].into_iter().find_map(|part| {
        let scale = scale * part;
        let (w, h) = ((size.0 * scale).round(), (size.1 * scale).round());
        let (x, y) =
            moved.map_or_else(|| anchor(spot, free.inset(edge), (w, h)), |(x, y)| (x as f32, y as f32));
        let (x, y) = nearest_free(Rect::new(x, y, w, h), taken, free, edge / 2.0)?;
        Some((Rect::new(x.round(), y.round(), w, h), scale))
    })
}

/// Finds the place of a composition. `scale` is for its size, and `whole` for one that
/// takes all the room there is.
pub fn place_piece(
    piece: &Piece,
    spot: Spot,
    moved: Option<(i32, i32)>,
    taken: &[Rect],
    free: Rect,
    (scale, whole): (f32, f32),
) -> Option<(Rect, f32)> {
    match piece.shape.size() {
        Some(size) => arrange(size, spot, moved, taken, free, scale),
        None => Some((free, whole)),
    }
}

/// Between the edge of the screen and a player.
const EDGE: f32 = 20.0;

/// Written for MOCHI, to show themes when nothing is playing. Two of the lines have times
/// for their words, as some files do.
const SAMPLE: &str = "[00:00.00]Morning light on quiet screens\n[00:04.00]Little clouds in blue and cream\n\
    [00:08.00]<00:08.00>Stay <00:08.45>a <00:08.70>while, <00:09.60>the <00:09.90>day <00:10.40>is <00:10.70>new\n\
    [00:12.00]I saved a patch of sky for you\n\
    [00:16.00]<00:16.00>Soft <00:16.60>and <00:16.90>slow <00:17.60>we <00:17.90>drift <00:18.40>along\n\
    [00:20.00]Humming half a sleepy song";
/// The sample starts again after this many seconds.
pub const SAMPLE_LENGTH: f64 = 24.0;

pub fn sample() -> Lyrics {
    Lyrics::parse(SAMPLE, SAMPLE_LENGTH)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{inside, overlap};

    #[test]
    fn a_composition_is_shown_instead_of_the_mix_and_nothing_gets_lost() {
        // The settings of a version that knew no compositions.
        let old = "on = true\nlisten = true\n[mix]\nlook = \"kinetic\"\nvisual = \"ring\"";
        let mut options: Options = toml::from_str(old).expect("still reads");
        options.tame();
        assert!(options.piece().is_none() && options.uses(&options.mix, None) && options.dances());
        let mix = options.mix;
        // Somebody new gets the immersive lyrics, but they are off.
        let new = Options::default();
        assert!(!new.on && new.piece().is_some_and(|piece| piece.from == Start::Verse));
        assert!(options.apply(Change::Stage(Start::Pure)));
        assert!(options.sings() && !options.dances(), "only words, so nothing listens");
        assert!(options.apply(Change::Stage(Start::Data)) && options.dances());
        options.lyrics_moved = Some((4, 5));
        // A change of the same one leaves it where it is; another form does not.
        let mut piece = options.piece().cloned().expect("is shown");
        piece.layers.pop();
        options.use_piece(piece.clone());
        assert_eq!(options.lyrics_moved, Some((4, 5)));
        assert!(options.apply(Change::Shape(Shape::Band)) && options.lyrics_moved.is_none());
        piece.shape = Shape::Band;
        // It survives the settings file.
        let text = toml::to_string(&options).expect("writes");
        assert_eq!(toml::from_str::<Options>(&text).as_ref(), Ok(&options));
        // Whoever chooses a look sees the look, and the composition can come back.
        assert!(options.apply(Change::Look(Look::Poetry)) && options.piece().is_none());
        assert_eq!(options.mix.motion, mix.motion);
        assert!(options.apply(Change::Staged));
        assert_eq!(options.piece(), Some(&piece));
        assert!(options.apply(Change::Preset(Preset::MidnightGlass)) && options.piece().is_none());
        assert!(options.uses(&Preset::MidnightGlass.mix(), None) && options.stage.is_some());
    }

    #[test]
    fn themes_differ_and_survive_a_file() {
        let folder = std::env::temp_dir().join(format!("mochi-mixes-{}", std::process::id()));
        for (index, preset) in Preset::ALL.iter().enumerate() {
            let mix = preset.mix();
            for other in &Preset::ALL[..index] {
                let other = other.mix();
                assert_ne!((mix.look, mix.colors), (other.look, other.colors), "{preset:?}");
            }
            let name = format!("{} / \"{index}\"", preset.label());
            // Every other one has a composition too.
            let stage = (index % 2 == 0).then(|| Start::READY[index % Start::READY.len()].piece());
            let saved = Saved { name, mix, stage };
            let file = saved.write(&folder).expect("writes");
            assert_eq!(file.parent(), Some(folder.as_path()));
            assert_eq!(Saved::read(&file), Ok(saved));
        }
        assert_eq!(mine(&folder).len(), Preset::ALL.len());
        // A theme of version 0.5.0, with looks and choices that are gone.
        let old = folder.join("old.toml");
        let text = "name = \"Old\"\nplayer = \"none\"\nlook = \"hologram\"\nvisual = \"towers\"\n\
                    motes = \"many\"\npace = \"quick\"\nsolid = 85";
        std::fs::write(&old, text).expect("writes");
        let mix = Saved::read(&old).expect("still reads").mix;
        assert_eq!((mix.show_player, mix.look, mix.visual), (false, Look::Performance, Visual::Mirror));
        assert_eq!((mix.motion, mix.solid), (Motion::Expressive, 85));
        for name in ["glass", "capsule", "living", "console", "cinema", "side", "quiet"] {
            std::fs::write(&old, format!("name = \"x\"\nplayer = \"{name}\"")).expect("writes");
            assert!(Saved::read(&old).is_ok_and(|saved| saved.mix.show_player), "{name}");
        }
        for name in "cinema kinetic floating nerves orbit poetry waves dust hologram rain tunnel stars \
                     typewriter spotlight collage karaoke column liquid terminal dream"
            .split(' ')
        {
            std::fs::write(&old, format!("name = \"x\"\nlook = \"{name}\"")).expect("writes");
            assert!(Saved::read(&old).is_ok(), "{name}");
        }
        for name in "none bars mirror towers wave ring loop pulse field lights shapes".split(' ') {
            std::fs::write(&old, format!("name = \"x\"\nvisual = \"{name}\"")).expect("writes");
            assert!(Saved::read(&old).is_ok(), "{name}");
        }
        std::fs::remove_file(old).expect("cleans up");
        let odd = folder.join("odd.toml");
        for text in ["", "name = \"\"", "name = \"x\"\nlook = \"nothing like it\"", "\u{0}\u{1}", "[["] {
            std::fs::write(&odd, text).expect("writes");
            assert!(Saved::read(&odd).is_err(), "{text:?}");
        }
        std::fs::write(&odd, "name = \" a\\n b \"\nsolid = 3\nmade_of = \"auto\"\nnew = 1").expect("writes");
        let tame = Saved::read(&odd).expect("reads");
        assert_eq!((tame.name.as_str(), tame.mix.solid, tame.mix.made_of), ("a b", 30, Effect::Acrylic));
        std::fs::write(&odd, "x".repeat(20_000)).expect("writes");
        assert!(Saved::read(&odd).is_err());
        assert_eq!(mine(&folder).len(), Preset::ALL.len());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn it_never_lies_on_the_taskbar_or_on_anything_else() {
        let mut found = 0;
        for (w, h, scale) in [(1920.0, 1140.0, 1.25), (1366.0, 720.0, 1.0), (3840.0, 2060.0, 2.0)] {
            // A second screen to the left has negative places.
            for left in [0.0, -w] {
                let free = Rect::new(left, 0.0, w, h);
                let notch = Rect::new(left + w / 2.0 - 120.0, 0.0, 240.0, 40.0);
                let card = Rect::new(left + w - 440.0, 270.0, 410.0, 195.0);
                for form in Form::SHOWN {
                    for (index, spot) in Spot::ALL.iter().enumerate() {
                        let moved = [None, Some((-9000, 5000)), Some((left as i32 + 700, 60))][index % 3];
                        let mut taken = vec![notch, card];
                        let place = arrange(form.size(), *spot, moved, &taken, free, scale);
                        let (player, _) = place.expect("a player always has room here");
                        assert!(inside(player, free) && !taken.iter().any(|t| overlap(*t, player)));
                        taken.push(player);
                        for look in Look::ALL {
                            let spot = Spot::ALL[(index + 4) % 9];
                            if let Some((words, _)) = arrange(look.size(), spot, None, &taken, free, scale) {
                                assert!(inside(words, free) && !taken.iter().any(|t| overlap(*t, words)));
                                found += 1;
                            }
                        }
                    }
                }
            }
        }
        let all = 6 * Form::SHOWN.len() * Spot::ALL.len() * Look::ALL.len();
        assert!(found * 10 > all * 9, "{found} of {all} had room");
        let tiny = Rect::new(0.0, 0.0, 200.0, 60.0);
        assert_eq!(arrange((400.0, 200.0), Spot::Middle, None, &[], tiny, 1.0), None);
    }

    #[test]
    fn it_is_off_until_asked_for_and_never_listens_by_itself() {
        let mut options = Options::default();
        assert!(!options.on && !options.listen && !options.front && !options.dances());
        for preset in Preset::ALL {
            assert!(options.apply(Change::Preset(*preset)));
            assert!(options.on && !options.listen && !options.dances(), "{preset:?}");
            assert_eq!((options.from, options.mix), (*preset, preset.mix()));
        }
        options.apply(Change::Listen);
        options.apply(Change::Visual(Visual::Wave));
        assert!(options.dances());
        assert!(!options.apply(Change::Hide) && !options.apply(Change::Save));
    }

    #[test]
    fn a_row_can_go_back_to_the_theme_and_layers_keep_their_choices() {
        let mut options = Options::default();
        options.apply(Change::Preset(Preset::DarkAcademia));
        let theme = Preset::DarkAcademia.mix();
        options.apply(Change::Player(Form::Capsule));
        options.apply(Change::PlayerAt(Spot::Top));
        options.apply(Change::Colors(Gradient::Ocean));
        assert!(!options.mix.agrees(&theme, Part::Player) && !options.mix.agrees(&theme, Part::Colors));
        options.apply(Change::Reset(Part::Player));
        assert!(options.mix.agrees(&theme, Part::Player) && !options.mix.agrees(&theme, Part::Colors));
        options.apply(Change::ShowPlayer);
        assert!(!options.mix.show_player && options.mix.player == theme.player);
        options.apply(Change::ResetAll);
        assert_eq!(options.mix, theme);
    }

    #[test]
    fn corrections_belong_to_a_song_and_do_not_pile_up() {
        let mut options = Options::default();
        for index in 0..400 {
            options.set_later(&format!("song {index}"), 100);
        }
        assert_eq!((options.later.len(), options.later("song 0"), options.later("song 399")), (300, 0, 100));
        options.set_later("song 399", 0);
        options.set_later("song 398", 900_000);
        assert_eq!((options.later("song 399"), options.later("song 398")), (0, 60_000));
    }
}
