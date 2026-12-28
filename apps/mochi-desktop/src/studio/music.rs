//! The MusicVerse page of the gallery: a small screen that shows what the person
//! will get, and everything that can be changed about it. Every choice is seen at once.

use std::sync::Arc;

use mochi_design::tokens::Text;
use mochi_music::Lyrics;
use mochi_paint::{Align, Lettering, Rect};

use super::*;
use crate::backdrop::{Behind, Ground};
use crate::colors::Gradient;
use crate::effects::Effect;
use crate::media::Words;
use crate::settings::WidgetSize;
use crate::verse::players::Keep as Player;
use crate::verse::stage::Why;
use crate::verse::style::Palette;
use crate::verse::visuals::SILENCE;
use crate::verse::words::Words as Lines;
use crate::verse::{
    self, Change, Face, Form, Keys, Look, Mix, Motion, Part as Row, Preset, Quality, Room, SOLID, Show, Spot,
    Visual,
};
use crate::widgets;

/// The parts of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    /// Large compositions to choose from, and the canvas where they are made.
    #[default]
    Stages,
    Canvas,
    Themes,
    Player,
    Lyrics,
    Style,
    Sound,
    Timing,
    Behaviour,
}

impl Part {
    pub const ALL: [(Self, &'static str); 9] = [
        (Self::Stages, "Immersive"),
        (Self::Canvas, "Canvas"),
        (Self::Themes, "Compact themes"),
        (Self::Player, "Player"),
        (Self::Lyrics, "Lyrics"),
        (Self::Style, "Colour and motion"),
        (Self::Sound, "Sound"),
        (Self::Timing, "Timing"),
        (Self::Behaviour, "Behaviour"),
    ];
}

/// The screen in the preview, in DIPs.
const SCREEN: (f32, f32) = (1440.0, 810.0);
const PREVIEW: (f32, f32) = (548.0, 308.25);
const ROW: f32 = 35.0;
/// Room for the words before a row of buttons.
const NAME: f32 = 104.0;

pub struct Sample {
    pub part: Part,
    pub(super) keep: Player,
    lines: Lines,
    pub(super) lyrics: Arc<Lyrics>,
}

impl Default for Sample {
    fn default() -> Self {
        Self {
            part: Part::default(),
            keep: Player::default(),
            lines: Lines::default(),
            lyrics: Arc::new(verse::sample()),
        }
    }
}

impl Sample {
    pub fn forget(&mut self) {
        self.keep.forget();
        self.lines.forget();
    }
}

type Chips<'a> = Vec<(&'a str, bool, Change)>;

fn all<T: Copy + PartialEq>(
    values: &[T],
    now: T,
    label: impl Fn(T) -> &'static str,
    change: impl Fn(T) -> Change,
) -> Chips<'static> {
    values.iter().map(|one| (label(*one), *one == now, change(*one))).collect()
}

impl Studio {
    /// Returns when the preview changes next.
    pub(super) fn music(&mut self, stage: &Stage, area: Rect, touch: &mut Touch) -> Next {
        let part = self.verse.part;
        // The editor needs the whole page.
        let next = if part == Part::Timing {
            Next::Never
        } else {
            let picture = Rect::new(area.x, area.y, PREVIEW.0, PREVIEW.1);
            let next = self.music_preview(stage, picture);
            stage.frame(picture, false, false);
            stage.beside(part, Rect::new(picture.right() + 22.0, area.y, 0.0, PREVIEW.1), touch);
            next
        };
        let y = area.y + if part == Part::Timing { 0.0 } else { PREVIEW.1 + 24.0 };
        let area = Rect::new(area.x, y, area.w, SIZE.1 - y - 20.0);
        match part {
            Part::Themes => self.themes(stage, area, touch),
            Part::Player => stage.player_part(area, touch),
            Part::Lyrics => stage.lyrics_part(area, touch),
            Part::Style => stage.style_part(area, touch),
            Part::Sound => stage.sound_part(area, touch),
            Part::Timing => return stage.timing(area, touch),
            Part::Behaviour => stage.behaviour_part(area, touch),
            // These have pages of their own.
            Part::Stages | Part::Canvas => {}
        }
        next
    }

    /// The whole mix on a small screen, with the song that plays or a sample.
    fn music_preview(&mut self, stage: &Stage, picture: Rect) -> Next {
        let scene = self.field_scene(stage);
        let theme = stage.settings.theme;
        self.mini.wallpaper(stage, picture, scene, theme, None);
        let time = self.started.elapsed().as_secs_f32();
        let round = f64::from(time) % verse::SAMPLE_LENGTH;
        let sample = verse::sample_song(round);
        // The real song and its words belong together. Without words the sample shows more.
        let (lyrics, playing) = match (stage.view.playing, stage.view.words) {
            (Some(playing), Words::Found(lyrics)) => (lyrics.clone(), playing),
            _ => (self.verse.lyrics.clone(), &sample),
        };
        let show = Show {
            res: stage.res,
            design: stage.design,
            mix: &stage.settings.verse.mix,
            // This page is about the compact player.
            piece: None,
            heard: None,
            safe: None,
            why: Why::Missing,
            wall: None,
            playing: Some(playing),
            lyrics: Some(&lyrics),
            now: playing.sung(),
            page: playing.page,
            keys: "",
            time,
            volume: Some(crate::mixer::Volume { level: 0.6, muted: false }),
            bands: &SILENCE,
            listens: false,
            still: stage.design.animation == 0.0,
            quality: Quality::Balanced,
            elapsed: 33.0,
        };
        let scale = picture.w / SCREEN.0;
        let whole = Rect::new(0.0, 0.0, SCREEN.0, SCREEN.1);
        let (dark, light) = scene.tones(stage.design.theme.is_dark());
        let still = self.mini.still(scene, theme, picture);
        let behind = still.map(|still| Behind {
            light: still,
            deep: still,
            ground: Ground::Between(dark, light),
            whole,
        });
        let free = Rect { h: SCREEN.1 - 48.0, ..whole };
        let notch = widgets::notch_area(SCREEN, 1.0);
        let taken: &[Rect] = if stage.settings.notch { &[notch] } else { &[] };
        let canvas = stage.canvas;
        let sample = &mut self.verse;
        let mut next = Next::Never;
        canvas.clipped(picture, || {
            canvas.placed(picture.x, picture.y, scale, || {
                if stage.settings.notch {
                    canvas.fill(Rect::new(SCREEN.0 / 2.0 - 90.0, -14.0, 180.0, 46.0), 14.0, Color::BLACK);
                }
                next = show.small(canvas, behind.as_ref(), free, taken, &mut sample.keep, &mut sample.lines);
                let bar = Rect { y: free.bottom(), h: 48.0, ..whole };
                canvas.fill(bar, 0.0, Color::rgb(28, 30, 40).fade(0.86));
            });
        });
        next
    }

    /// A theme is shown by its type: its name, set as its lyrics will be.
    fn themes(&mut self, stage: &Stage, area: Rect, touch: &mut Touch) {
        let (options, canvas) = (&stage.settings.verse, stage.canvas);
        let cover = self.verse.keep.player.colors();
        let (w, h) = ((area.w - 24.0) / 4.0, 50.0);
        let mut y = area.y;
        for (index, preset) in Preset::ALL.iter().enumerate() {
            let mix = preset.mix();
            let x = area.x + (w + 8.0) * (index % 4) as f32;
            let tile = Rect::new(x, y + (h + 8.0) * (index / 4) as f32, w, h);
            touch.target(tile, Action::Choose(Choice::Music(Change::Preset(*preset))));
            let lit = self.is_lit(touch, tile);
            let palette = Palette::on_dark(mix.colors.trio(stage.design, cover));
            canvas.fill(tile, 0.0, Color::rgb(22, 23, 28));
            canvas.fill(Rect { w: 4.0, ..tile }, 0.0, palette.accent);
            stage.specimen(tile, preset.label(), &mix, palette.ink);
            stage.frame(tile, lit, options.uses(&mix, None));
        }
        y += (h + 8.0) * Preset::ALL.len().div_ceil(4) as f32 + 8.0;
        let used = stage.music.mine.iter().position(|own| options.uses(&own.mix, own.stage.as_ref()));
        let mut own: Chips = Vec::new();
        for (index, saved) in stage.music.mine.iter().enumerate() {
            own.push((&saved.name, used == Some(index), Change::Mine(index)));
        }
        if !own.is_empty() {
            own.truncate(8);
            stage.row(touch, area, &mut y, "Your own", own, None);
        }
        let mut more: Chips = vec![
            ("Save as new…", false, Change::Save),
            ("Import…", false, Change::Bring),
            ("Export…", false, Change::Export),
            ("Folder…", false, Change::Folder),
        ];
        // Only for the one that is in use, so nobody changes another by mistake.
        if let Some(index) = used {
            more.push(("Rename…", false, Change::Rename(index)));
            more.push(("Duplicate", false, Change::Copy(index)));
            more.push(("Delete…", false, Change::Forget(index)));
        } else if options.piece().is_none() && options.mix != options.from.mix() {
            more.push(("Undo my changes", false, Change::ResetAll));
        }
        stage.row(touch, area, &mut y, "This one", more, None);
    }
}

impl Stage<'_> {
    /// Words in the type of a look, as large as they fit.
    pub(super) fn specimen(&self, tile: Rect, text: &str, mix: &Mix, ink: Color) {
        let how = mix.look.voice().lettering(mix.face, &self.design.font);
        let wide = tile.w - 26.0;
        let block = self.canvas.try_make(|| {
            let mut size = 19.0;
            loop {
                let spacing = how.spacing * size / how.size;
                let block = self.res.letters(text, &Lettering { size, spacing, ..how })?;
                if block.width <= wide || size < 9.0 {
                    return Ok(block);
                }
                size *= 0.93;
            }
        });
        if let Some(block) = block {
            self.canvas.block(&block, tile.x + 14.0, tile.y + (tile.h - block.height) / 2.0 - 4.0, ink);
        }
    }

    /// The layers, beside the preview.
    fn beside(&self, part: Part, at: Rect, touch: &mut Touch) {
        let (canvas, color) = (self.canvas, &self.design.theme.color);
        let options = &self.settings.verse;
        let (x, w) = (at.x, SIZE.0 - EDGE - at.x);
        let mut y = at.y;
        self.switch(touch, (x, y), "Show MusicVerse", options.on, Choice::Music(Change::On));
        y += 33.0;
        if let Some(piece) = options.piece() {
            // The rest of the page is about the player and the lyrics, which are not shown.
            let says = format!("Immersive lyrics are chosen, with \"{}\".", piece.from.label());
            y += canvas.paragraph(x, y + 4.0, w, &says, Text::Body, color.text) + 14.0;
            self.small_chip(touch, (x, y), "Use the compact player", false, Change::Compact);
            y += 44.0;
            let about = "This page is about the compact player. Your choices here are kept while the lyrics fill the screen.";
            canvas.paragraph(x, y, w, about, Text::Body, color.text_secondary);
            return;
        }
        let mix = &options.mix;
        let layers = [
            ("Player", mix.show_player, Change::ShowPlayer),
            ("Lyrics", mix.lyrics, Change::Lyrics),
            ("Artwork", mix.cover, Change::Cover),
            ("Sound", mix.show_sound, Change::ShowSound),
        ];
        for (index, (label, on, change)) in layers.into_iter().enumerate() {
            let (column, row) = ((index % 2) as f32, (index / 2) as f32);
            self.switch(touch, (x + column * 122.0, y + row * 31.0), label, on, Choice::Music(change));
        }
        y += 68.0;
        let width = self.small_chip(touch, (x, y), "Immersive lyrics", false, Change::Full);
        if options.on {
            let label = if self.music.away { "Bring back" } else { "Hide" };
            self.small_chip(touch, (x + width + 8.0, y), label, self.music.away, Change::Hide);
        }
        y += 40.0;
        let place = match part {
            Part::Player => {
                Some(("Where the player is", mix.player_at, Change::PlayerAt as fn(Spot) -> Change))
            }
            Part::Lyrics => {
                Some(("Where the lyrics are", mix.lyrics_at, Change::LyricsAt as fn(Spot) -> Change))
            }
            _ => None,
        };
        let Some((title, now, change)) = place else {
            let says = match (options.on, self.music.away, self.view.playing) {
                (false, ..) => "It is off. Choosing a theme or a composition switches it on.".to_owned(),
                (_, true, _) => "It is hidden for now.".to_owned(),
                (_, _, None) => "It comes when a song starts in any app. This is a sample.".to_owned(),
                (_, _, Some(playing)) => format!("Now: {}", playing.track.title),
            };
            canvas.paragraph(x, y, w, &says, Text::Body, color.text_secondary);
            return;
        };
        canvas.text(Rect::new(x, y, w, 20.0), title, Text::Label, color.text, Align::Left);
        y += 24.0;
        for (index, spot) in Spot::ALL.iter().enumerate() {
            let (column, row) = ((index % 3) as f32, (index / 3) as f32);
            let cell = Rect::new(x + column * 42.0, y + row * 25.0, 38.0, 21.0);
            let state = touch.target(cell, Action::Choose(Choice::Music(change(*spot))));
            if *spot == now {
                canvas.fill(cell, 0.0, color.text);
            } else {
                canvas.fill(cell, 0.0, color.text.fade(0.08 * state.hover));
                canvas.outline(cell, 0.0, 1.0, color.text.fade(0.3));
            }
        }
        let words = Rect::new(x + 134.0, y + 24.0, w - 134.0, 22.0);
        canvas.text(words, now.label(), Text::Body, color.text_secondary, Align::Left);
    }

    pub(super) fn small_chip(
        &self,
        touch: &mut Touch,
        at: (f32, f32),
        label: &str,
        on: bool,
        change: Change,
    ) -> f32 {
        self.option(touch, at, label, on, Action::Choose(Choice::Music(change)))
    }

    /// A round button with a sign.
    pub(super) fn round(&self, touch: &mut Touch, at: (f32, f32), icon: Icon, free: bool, change: Change) {
        let color = &self.design.theme.color;
        let rect = Rect::new(at.0 - 13.0, at.1 - 13.0, 26.0, 26.0);
        let hover = if free { touch.target(rect, Action::Choose(Choice::Music(change))).hover } else { 0.0 };
        self.canvas.circle(at.0, at.1, 13.0, color.text.fade(0.10 * hover));
        let ink = color.text.fade(if free { 0.9 } else { 0.28 });
        self.canvas.icon(icon, at.0, at.1, 15.0, ink, ink.fade(0.2), IconStyle::Line);
    }

    /// A name and its buttons, in as many lines as they need. A row that differs from the
    /// theme can go back.
    fn row(&self, touch: &mut Touch, area: Rect, y: &mut f32, name: &str, chips: Chips, back: Option<Row>) {
        let color = self.design.theme.color.text_secondary;
        let words = Rect::new(area.x, *y, NAME, 29.0);
        self.canvas.text(words, name, Text::Body, color, Align::Left);
        let options = &self.settings.verse;
        let changed = back.filter(|part| !options.mix.agrees(&options.from.mix(), *part));
        if let Some(part) = changed {
            self.round(touch, (area.right() - 12.0, *y + 14.5), Icon::Undo, true, Change::Reset(part));
        }
        let end = area.right() - if back.is_some() { 30.0 } else { 0.0 };
        let mut x = area.x + NAME;
        for (label, on, change) in chips {
            let w = self.wide(label);
            if x + w > end && x > area.x + NAME {
                (x, *y) = (area.x + NAME, *y + ROW);
            }
            x += self.small_chip(touch, (x, *y), label, on, change) + 7.0;
        }
        *y += ROW + 5.0;
    }

    fn note(&self, area: Rect, y: f32, text: &str) {
        let color = self.design.theme.color.text_secondary;
        self.canvas.paragraph(area.x, y, area.w, text, Text::Caption, color);
    }

    fn player_part(&self, area: Rect, touch: &mut Touch) {
        let (mix, mut y) = (&self.settings.verse.mix, area.y);
        let forms = all(Form::SHOWN, mix.player, Form::label, Change::Player);
        self.row(touch, area, &mut y, "Player", forms, Some(Row::Player));
        // These three stand on the wallpaper or bring a surface of their own.
        if !matches!(mix.player, Form::Album | Form::Line | Form::Receiver) {
            let effects = all(&Effect::ALL[1..], mix.made_of, Effect::label, Change::MadeOf);
            self.row(touch, area, &mut y, "Made of", effects, Some(Row::MadeOf));
        }
        let sizes = all(&WidgetSize::ALL, mix.size, WidgetSize::label, Change::Size);
        self.row(touch, area, &mut y, "Size", sizes, Some(Row::Size));
        let names = ["Solid", "85 %", "70 %", "50 %"];
        let solid = SOLID.iter().zip(names).map(|(s, name)| (name, *s == mix.solid, Change::Solid(*s)));
        self.row(touch, area, &mut y, "See-through", solid.collect(), Some(Row::Solid));
        self.note(area, y + 2.0, "Size and see-through also count for the lyrics. Drag the player on the desktop to put it anywhere.");
    }

    fn lyrics_part(&self, area: Rect, touch: &mut Touch) {
        let (mix, mut y) = (&self.settings.verse.mix, area.y);
        self.row(
            touch,
            area,
            &mut y,
            "Look",
            all(Look::ALL, mix.look, Look::label, Change::Look),
            Some(Row::Look),
        );
        self.row(
            touch,
            area,
            &mut y,
            "Font",
            all(Face::ALL, mix.face, Face::label, Change::Face),
            Some(Row::Face),
        );
        // Looks with a surface of their own have nothing behind it.
        if !mix.look.covers() {
            let grounds = all(verse::Ground::ALL, mix.ground, verse::Ground::label, Change::Ground);
            self.row(touch, area, &mut y, "Behind them", grounds, Some(Row::Ground));
        }
        let rooms = all(Room::ALL, mix.room, Room::label, Change::Room);
        self.row(touch, area, &mut y, "Line spacing", rooms, Some(Row::Room));
        if self.settings.verse.on {
            self.small_chip(
                touch,
                (area.x + NAME + 260.0, y - ROW - 5.0),
                "Move on the desktop…",
                false,
                Change::MoveLyrics,
            );
        }
    }

    fn style_part(&self, area: Rect, touch: &mut Touch) {
        let (mix, mut y) = (&self.settings.verse.mix, area.y);
        let colors = all(&Gradient::ALL, mix.colors, Gradient::label, Change::Colors);
        self.row(touch, area, &mut y, "Colour", colors, Some(Row::Colors));
        let motion = all(Motion::ALL, mix.motion, Motion::label, Change::Motion);
        self.row(touch, area, &mut y, "Movement", motion, Some(Row::Motion));
        let about = match mix.motion {
            Motion::Subtle => "Lines only fade. Nothing travels.",
            Motion::Balanced => "Lines fade and travel a little.",
            Motion::Expressive => "Lines travel further and take more time to settle.",
        };
        let about = format!("{about} Movement never changes when a line comes: that is the song alone.");
        self.note(area, y + 2.0, &about);
    }

    fn sound_part(&self, area: Rect, touch: &mut Touch) {
        let (options, mut y) = (&self.settings.verse, area.y);
        let mix = &options.mix;
        let visuals = all(Visual::ALL, mix.visual, Visual::label, Change::Visual);
        self.row(touch, area, &mut y, "Shape", visuals, Some(Row::Visual));
        if mix.lyrics && mix.look.covers() && mix.visual != Visual::None {
            let text = format!(
                "\"{}\" has a surface of its own, so the shape is only seen without lyrics.",
                mix.look.label()
            );
            self.note(area, y - 4.0, &text);
            y += 20.0;
        }
        self.switch(
            touch,
            (area.x, y),
            "Move with the real sound",
            options.listen,
            Choice::Music(Change::Listen),
        );
        let about = "MOCHI then listens to what your speakers play, but only while something moves with it. The sound \
                     becomes a few numbers at once. It is never recorded, saved or sent. While this is off, or \
                     nothing can be heard, the shapes stand still: they never pretend.";
        self.note(area, y + 36.0, about);
    }

    fn behaviour_part(&self, area: Rect, touch: &mut Touch) {
        let (options, mut y) = (&self.settings.verse, area.y);
        let switches = [
            ("Only while music plays", options.only_playing, Change::OnlyPlaying),
            ("In front of other windows", options.front, Change::Front),
            ("Less movement on battery", options.calm, Change::Calm),
        ];
        for (index, (label, on, change)) in switches.into_iter().enumerate() {
            let x = area.x + area.w / 3.0 * index as f32;
            self.switch(touch, (x, y), label, on, Choice::Music(change));
        }
        y += 42.0;
        self.row(
            touch,
            area,
            &mut y,
            "Shortcut",
            all(Keys::ALL, options.keys, Keys::label, Change::Keys),
            None,
        );
        let quality = all(Quality::ALL, options.quality, Quality::label, Change::Quality);
        self.row(touch, area, &mut y, "Quality", quality, None);
        let screens = &self.outside.screens;
        if screens.len() > 1 {
            let used = self.outside.screen(&options.screen).map(|screen| screen.name.as_str());
            let names: Vec<String> = (1..=screens.len()).map(|number| format!("Screen {number}")).collect();
            let chips = screens.iter().zip(&names).enumerate().map(|(index, (screen, name))| {
                (name.as_str(), used == Some(screen.name.as_str()), Change::Screen(index))
            });
            self.row(touch, area, &mut y, "Screen", chips.collect(), None);
        }
        self.note(
            area,
            y + 2.0,
            "Quality counts for shapes that move all the time. Lines always come in smoothly and in time.",
        );
    }
}
