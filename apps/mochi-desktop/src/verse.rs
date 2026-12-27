//! MusicVerse: a player and large lyrics on the desktop.
//!
//! A [`Mix`] says how it looks. Themes are ready-made mixes, and people keep
//! their own as small files. The song, its lyrics and the sound come from the
//! same places as for the notch and the widgets.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use mochi_design::prefs::Design;
use mochi_music::{Lyrics, Track};
use mochi_paint::{Canvas, Rect, Resources};
use serde::{Deserialize, Serialize};

use crate::backdrop::Behind;
use crate::colors::{Gradient, Trio};
use crate::effects::Effect;
use crate::layout::nearest_free;
use crate::media::Playing;
use crate::mixer::Volume;
use crate::player::Next;
use crate::settings::WidgetSize;
use crate::sound::Bands;
use crate::touch::Touch;

pub mod players;
pub mod visuals;
pub mod words;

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

list! {
    /// The player.
    Form {
        /// A card with everything on it.
        #[default]
        Glass "Glass card",
        /// Small, and larger under the pointer.
        Capsule "Capsule",
        /// The cover is the player.
        Living "Living cover",
        Console "Console",
        /// Wide and low, for the lower part of the screen.
        Cinema "Cinema shelf",
        Side "Side panel",
        /// Only names on the wallpaper.
        Quiet "Quiet line",
        None "No player",
    }
}

list! {
    /// How the lyrics look and move.
    Look {
        #[default]
        Cinema "Cinema",
        Kinetic "Kinetic",
        Floating "Floating",
        Nerves "Neural links",
        Orbit "Word orbit",
        Poetry "Poetry",
        Waves "Waveform",
        Dust "Particle dust",
        Hologram "Hologram",
        Rain "Rain on glass",
        Tunnel "Tunnel",
        Stars "Constellation",
        Typewriter "Typewriter",
        Spotlight "Spotlight",
        Collage "Paper collage",
        Karaoke "Karaoke",
        Column "Column",
        Liquid "Liquid",
        Terminal "Terminal",
        Dream "Dream",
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
            Self::Serif => Some("Georgia"),
            Self::Typed => Some("Consolas"),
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
    /// How fast things move that are not tied to the song.
    Pace { Slow "Slow", #[default] Normal "Normal", Quick "Quick" }
}

impl Pace {
    pub const fn factor(self) -> f32 {
        match self {
            Self::Slow => 0.6,
            Self::Normal => 1.0,
            Self::Quick => 1.6,
        }
    }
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
    /// Small lights that drift around.
    Motes { #[default] None "None", Few "A few", Many "Many" }
}

list! {
    /// What moves with the sound.
    Visual {
        #[default]
        None "None",
        Bars "Bars",
        Mirror "Mirrored bars",
        Towers "Equaliser",
        Wave "Wave",
        Ring "Ring of bars",
        Loop "Round wave",
        Pulse "Rings",
        Field "Particles",
        Lights "Coloured light",
        Shapes "Shapes",
    }
}

list! {
    /// Pictures per second, and how much detail.
    Quality { Low "Low", #[default] Balanced "Balanced", High "High", Most "Maximum" }
}

impl Quality {
    /// Seconds between two pictures. `None` for every picture the screen shows.
    pub const fn wait(self) -> Option<f32> {
        match self {
            Self::Low => Some(0.05),
            Self::Balanced => Some(0.031),
            Self::High | Self::Most => None,
        }
    }

    pub const fn detail(self) -> f32 {
        match self {
            Self::Low => 0.5,
            Self::Balanced => 1.0,
            Self::High => 1.4,
            Self::Most => 2.2,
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
    pub player: Form,
    pub player_at: Spot,
    /// What the player is made of.
    pub made_of: Effect,
    pub cover: bool,
    pub lyrics: bool,
    pub look: Look,
    pub lyrics_at: Spot,
    pub size: WidgetSize,
    pub face: Face,
    pub room: Room,
    pub ground: Ground,
    pub colors: Gradient,
    pub solid: u8,
    pub pace: Pace,
    pub motes: Motes,
    pub visual: Visual,
}

impl Default for Mix {
    fn default() -> Self {
        Self {
            player: Form::Glass,
            player_at: Spot::BottomLeft,
            made_of: Effect::Acrylic,
            cover: true,
            lyrics: true,
            look: Look::Cinema,
            lyrics_at: Spot::Middle,
            size: WidgetSize::Medium,
            face: Face::Own,
            room: Room::Normal,
            ground: Ground::Own,
            colors: Gradient::Cover,
            solid: 100,
            pace: Pace::Normal,
            motes: Motes::None,
            visual: Visual::None,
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
                player: Form::Quiet,
                player_at: Spot::Bottom,
                look: Look::Dream,
                colors: Gradient::Aurora,
                pace: Pace::Slow,
                motes: Motes::Few,
                visual: Visual::Lights,
                ..base
            },
            Self::CyberpunkPulse => Mix {
                player: Form::Console,
                player_at: Spot::BottomRight,
                look: Look::Hologram,
                colors: Gradient::Candy,
                pace: Pace::Quick,
                visual: Visual::Towers,
                ..base
            },
            Self::MinimalPoetry => Mix {
                player: Form::Quiet,
                look: Look::Poetry,
                lyrics_at: Spot::Left,
                cover: false,
                room: Room::Airy,
                colors: Gradient::Moonlight,
                ..base
            },
            Self::VelvetCinema => Mix {
                player: Form::Cinema,
                player_at: Spot::Bottom,
                look: Look::Spotlight,
                colors: Gradient::Ember,
                pace: Pace::Slow,
                ..base
            },
            Self::NeonHorizon => Mix {
                player: Form::Capsule,
                player_at: Spot::Bottom,
                look: Look::Nerves,
                colors: Gradient::Ocean,
                visual: Visual::Mirror,
                ..base
            },
            Self::SoftPastel => Mix {
                player: Form::Glass,
                made_of: Effect::Opaque,
                look: Look::Floating,
                ground: Ground::Panel,
                colors: Gradient::Candy,
                motes: Motes::Few,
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
                player: Form::Living,
                player_at: Spot::Right,
                look: Look::Stars,
                colors: Gradient::Aurora,
                motes: Motes::Many,
                visual: Visual::Field,
                ..base
            },
            Self::RetroWave => Mix {
                player: Form::Console,
                look: Look::Terminal,
                colors: Gradient::Sunset,
                visual: Visual::Bars,
                ..base
            },
            Self::LiquidDreams => Mix {
                player: Form::Living,
                player_at: Spot::Left,
                look: Look::Liquid,
                visual: Visual::Wave,
                ..base
            },
            Self::Monochrome => Mix {
                player: Form::Cinema,
                player_at: Spot::Bottom,
                made_of: Effect::Opaque,
                look: Look::Karaoke,
                face: Face::Sign,
                ground: Ground::Shade,
                colors: Gradient::Moonlight,
                ..base
            },
            Self::JapaneseZen => Mix {
                player: Form::Quiet,
                player_at: Spot::BottomRight,
                look: Look::Rain,
                face: Face::Serif,
                colors: Gradient::Theme,
                pace: Pace::Slow,
                room: Room::Airy,
                ..base
            },
            Self::ElectricBlue => Mix {
                player: Form::Capsule,
                player_at: Spot::Top,
                look: Look::Kinetic,
                colors: Gradient::Ocean,
                pace: Pace::Quick,
                visual: Visual::Ring,
                ..base
            },
            Self::SunsetBoulevard => Mix {
                player: Form::Glass,
                look: Look::Waves,
                colors: Gradient::Sunset,
                visual: Visual::Pulse,
                ..base
            },
        }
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
    pub mix: Mix,
    /// How much later the lyrics of a song should be, in milliseconds.
    pub later: Vec<Later>,
}

#[derive(Clone, Debug, PartialEq, Eq, Deserialize, Serialize)]
pub struct Later {
    pub song: String,
    pub by: i32,
}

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
            mix: Mix::default(),
            later: Vec::new(),
        }
    }
}

/// What the person can change about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    On,
    /// Out of sight until it is asked for again.
    Hide,
    /// Fill the screen, or stop doing so.
    Full,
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
    Pace(Pace),
    Motes(Motes),
    Visual(Visual),
    Preset(Preset),
    /// One of the person's own mixes.
    Mine(usize),
    Forget(usize),
    Save,
    /// A mix from a file.
    Bring,
    /// The folder with the own mixes.
    Folder,
    /// Lyrics of this song later (or sooner), in milliseconds.
    Later(i32),
    /// As the library has them.
    InTime,
    /// Lyrics from a file, for this song.
    LyricsFile,
    /// Open them in a text editor, and take over what was changed there.
    LyricsEdit,
    LyricsRead,
    /// Tap along to give each line its time.
    TapStart,
    Tap,
    TapBack,
    TapStop,
}

impl Options {
    /// Changes everything that is only a setting. Returns false for the rest.
    pub fn apply(&mut self, change: Change) -> bool {
        let mix = &mut self.mix;
        match change {
            Change::On => self.on = !self.on,
            Change::Front => self.front = !self.front,
            Change::OnlyPlaying => self.only_playing = !self.only_playing,
            Change::Calm => self.calm = !self.calm,
            Change::Listen => self.listen = !self.listen,
            Change::Quality(quality) => self.quality = quality,
            Change::Keys(keys) => self.keys = keys,
            Change::Player(form) => (mix.player, self.player_moved) = (form, None),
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
            Change::Pace(pace) => mix.pace = pace,
            Change::Motes(motes) => mix.motes = motes,
            Change::Visual(visual) => mix.visual = visual,
            Change::Preset(preset) => self.use_mix(preset.mix()),
            Change::Hide
            | Change::Full
            | Change::Screen(_)
            | Change::MoveLyrics
            | Change::Mine(_)
            | Change::Forget(_)
            | Change::Save
            | Change::Bring
            | Change::Folder
            | Change::Later(_)
            | Change::InTime
            | Change::LyricsFile
            | Change::LyricsEdit
            | Change::LyricsRead
            | Change::TapStart
            | Change::Tap
            | Change::TapBack
            | Change::TapStop => return false,
        }
        true
    }

    /// Whoever picks a theme wants to see it.
    pub fn use_mix(&mut self, mix: Mix) {
        (self.mix, self.on) = (mix, true);
        (self.player_moved, self.lyrics_moved) = (None, None);
    }

    /// A file edited by hand can hold anything.
    pub fn tame(&mut self) {
        self.mix.tame();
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
        self.on && self.listen && (self.mix.visual != Visual::None || self.mix.player.dances())
    }
}

impl Mix {
    fn tame(&mut self) {
        self.solid = self.solid.clamp(30, 100);
        if self.made_of == Effect::Auto {
            self.made_of = Effect::Acrylic;
        }
    }
}

/// Everything that is needed to draw a mix.
pub struct Show<'a> {
    pub res: &'a Resources,
    pub design: &'a Design,
    pub mix: &'a Mix,
    pub playing: Option<&'a Playing>,
    pub lyrics: Option<&'a Arc<Lyrics>>,
    /// Where the song is, in seconds.
    pub now: f64,
    /// Seconds for what moves by itself.
    pub time: f32,
    pub volume: Option<Volume>,
    pub bands: &'a Bands,
    /// Nothing may move, only change.
    pub still: bool,
    pub detail: f32,
    /// Milliseconds since the last picture.
    pub elapsed: f32,
}

impl Show<'_> {
    fn trio(&self, keep: &players::Keep) -> Trio {
        self.mix.colors.trio(self.design, keep.player.colors())
    }

    fn moves(&self) -> bool {
        !self.still && self.playing.is_some_and(|p| p.playing)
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
            time: self.time * self.mix.pace.factor(),
            detail: self.detail,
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
        next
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
            next = self.visuals(canvas, area, trio);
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
                    now: self.now,
                    time: self.time * self.mix.pace.factor(),
                    playing: self.playing.is_some_and(|p| p.playing),
                    still: self.still,
                    detail: self.detail,
                };
                next = next.sooner(words.draw(&stage));
            }
        });
        next
    }

    fn visuals(&self, canvas: &Canvas, area: Rect, trio: Trio) -> Next {
        let (visual, motes) = (self.mix.visual, self.mix.motes);
        if visual == Visual::None && motes == Motes::None {
            return Next::Never;
        }
        // In front of it people want to read.
        let alpha = if self.lyrics.is_some() && self.mix.lyrics { 0.5 } else { 0.95 };
        let time = self.time * self.mix.pace.factor();
        let scene =
            visuals::Scene { canvas, area, bands: self.bands, trio, time, detail: self.detail, alpha };
        scene.draw(visual);
        scene.motes(motes);
        if self.moves() { Next::Frame } else { Next::Never }
    }

    /// Player, sound and lyrics on the whole screen.
    pub fn full(
        &self,
        canvas: &Canvas,
        area: Rect,
        keep: &mut players::Keep,
        words: &mut words::Words,
        touch: &mut Touch,
    ) -> Next {
        keep.player.take_cover(canvas, self.playing);
        let trio = self.trio(keep);
        let room = self.stage(canvas, None, area, trio).full(&mut keep.player, touch);
        if self.playing.is_none() {
            return Next::Never;
        }
        // It is dark here, whatever the wallpaper is like.
        let ground = match self.mix.ground {
            Ground::Bare => Ground::Shade,
            Ground::Own if self.mix.look.ground() == Ground::Bare => Ground::Shade,
            other => other,
        };
        let mix = Mix { ground, solid: 100, ..*self.mix };
        let show = Show { mix: &mix, ..*self };
        let next = show.visuals(canvas, room, trio);
        if show.lyrics.is_none() || !mix.lyrics {
            if mix.visual == Visual::None {
                let text = "No lyrics in time with this song";
                let white = mochi_design::Color::WHITE.fade(0.75);
                canvas.text(
                    room,
                    text,
                    mochi_design::tokens::Text::Heading,
                    white,
                    mochi_paint::Align::Center,
                );
            }
            return if show.moves() { Next::Frame } else { next };
        }
        let quiet = Mix { visual: Visual::None, motes: Motes::None, ..mix };
        let show = Show { mix: &quiet, ..show };
        let (w, h) = mix.look.size();
        let scale = (room.w * 0.92 / w).min(room.h / h).min(2.2);
        let at = (room.x + (room.w - w * scale) / 2.0, room.y + (room.h - h * scale) / 2.0);
        let mut words_next = Next::Never;
        canvas.placed(at.0, at.1, scale, || {
            words_next = show.words(canvas, None, Rect::new(0.0, 0.0, w, h), keep, words);
        });
        let next = next.sooner(words_next);
        if show.moves() { Next::Frame } else { next }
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
    ) {
        let mut taken = taken.to_vec();
        let scale = self.mix.size.scale();
        if self.mix.player != Form::None
            && let Some((rect, scale)) =
                arrange(self.mix.player.size(), self.mix.player_at, None, &taken, free, scale)
        {
            taken.push(rect);
            let (area, behind) = lay(rect, scale, behind);
            canvas.placed(rect.x, rect.y, scale, || {
                let upwards = rect.y + rect.h / 2.0 > free.y + free.h / 2.0;
                self.player(canvas, behind.as_ref(), area, upwards, keep, &mut Touch::default());
            });
        }
        if let Some((rect, scale)) =
            arrange(self.mix.look.size(), self.mix.lyrics_at, None, &taken, free, scale)
        {
            let (area, behind) = lay(rect, scale, behind);
            canvas.placed(rect.x, rect.y, scale, || {
                self.words(canvas, behind.as_ref(), area, keep, words);
            });
        }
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
    mix.visual != Visual::None || mix.motes != Motes::None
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
}

/// Files with a mix are tiny. Anything larger is something else.
const LARGEST: u64 = 16 * 1024;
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

/// Between the edge of the screen and a player.
const EDGE: f32 = 20.0;

/// Written for MOCHI, to show themes when nothing is playing.
const SAMPLE: &str = "[00:00.00]Morning light on quiet screens\n[00:04.00]Little clouds in blue and cream\n\
    [00:08.00]Stay a while, the day is new\n[00:12.00]I saved a patch of sky for you\n\
    [00:16.00]Soft and slow we drift along\n[00:20.00]Humming half a sleepy song";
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
    fn themes_differ_and_survive_a_file() {
        let folder = std::env::temp_dir().join(format!("mochi-mixes-{}", std::process::id()));
        for (index, preset) in Preset::ALL.iter().enumerate() {
            let mix = preset.mix();
            for other in &Preset::ALL[..index] {
                let other = other.mix();
                assert_ne!((mix.look, mix.colors), (other.look, other.colors), "{preset:?}");
            }
            let saved = Saved { name: format!("{} / \"{index}\"", preset.label()), mix };
            let file = saved.write(&folder).expect("writes");
            assert_eq!(file.parent(), Some(folder.as_path()));
            assert_eq!(Saved::read(&file), Ok(saved));
        }
        assert_eq!(mine(&folder).len(), Preset::ALL.len());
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
                for form in Form::ALL.iter().filter(|form| **form != Form::None) {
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
        assert!(found > 5000, "{found} of 7560 had room");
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
        }
        options.apply(Change::Listen);
        assert!(options.dances());
        assert!(!options.apply(Change::Hide) && !options.apply(Change::Save));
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
