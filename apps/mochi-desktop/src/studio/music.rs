//! The MusicVerse page of the gallery: a small screen that shows what the person
//! will get, and everything that can be changed about it.

use std::sync::Arc;

use mochi_design::tokens::Text;
use mochi_music::Lyrics;
use mochi_paint::{Align, Rect};

use super::*;
use crate::media::Words;
use crate::verse::players::Keep as Player;
use crate::verse::visuals::calm;
use crate::verse::words::Words as Lines;
use crate::verse::{
    self, Change, Face, Form, Keys, Look, Motes, Pace, Preset, Quality, Room, SOLID, Show, Spot, Visual,
};

/// The parts of the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Part {
    #[default]
    Themes,
    Player,
    Lyrics,
    Colors,
    Behaviour,
}

impl Part {
    pub const ALL: [(Self, &'static str); 5] = [
        (Self::Themes, "Themes"),
        (Self::Player, "Player"),
        (Self::Lyrics, "Lyrics"),
        (Self::Colors, "Colours and sound"),
        (Self::Behaviour, "Behaviour"),
    ];
}

/// The screen in the preview, in DIPs.
const SCREEN: (f32, f32) = (1440.0, 810.0);
const PREVIEW: (f32, f32) = (430.0, 242.0);
const ROW: f32 = 35.0;
/// Room for the words before a row of buttons.
const NAME: f32 = 104.0;

pub struct Sample {
    pub part: Part,
    keep: Player,
    lines: Lines,
    lyrics: Arc<Lyrics>,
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
    /// Returns true while the preview moves.
    pub(super) fn music(&mut self, stage: &Stage, area: Rect, touch: &mut Touch) -> bool {
        let picture = Rect::new(area.x, area.y, PREVIEW.0, PREVIEW.1);
        self.music_preview(stage, picture);
        stage.frame(picture, false, false);
        self.beside(stage, Rect::new(picture.right() + 26.0, area.y, 0.0, 0.0), touch);

        let mut x = area.x;
        let y = picture.bottom() + 14.0;
        for (part, label) in Part::ALL {
            x += stage.button(touch, (x, y), label, part == self.verse.part, Action::Part(part)) + 8.0;
        }
        let area = Rect::new(area.x, y + 48.0, area.w, 0.0);
        match self.verse.part {
            Part::Themes => self.themes(stage, area, touch),
            Part::Player => stage.player_part(area, touch),
            Part::Lyrics => stage.lyrics_part(area, touch),
            Part::Colors => stage.colors_part(area, touch),
            Part::Behaviour => stage.behaviour_part(area, touch),
        }
        true
    }

    /// The whole mix on a small screen, with the song that plays or a sample.
    fn music_preview(&mut self, stage: &Stage, picture: Rect) {
        let source = Source::read(&stage.settings.wallpaper);
        let scene = if let Some(Source::Scene(scene)) = source { scene } else { Scene::Waves };
        scenery(&self.painter, stage, scene, stage.design, picture, None, &mut self.stills[0]);
        let time = self.started.elapsed().as_secs_f32();
        let round = f64::from(time) % verse::SAMPLE_LENGTH;
        let sample = verse::sample_song(round);
        let real = stage.view.playing;
        let (lyrics, now) = match (real, stage.view.words) {
            (Some(playing), Words::Found(lyrics)) => (lyrics.clone(), playing.position()),
            _ => (self.verse.lyrics.clone(), round),
        };
        let still = stage.design.animation == 0.0;
        let bands = calm(time);
        let show = Show {
            res: stage.res,
            design: stage.design,
            mix: &stage.settings.verse.mix,
            playing: Some(real.filter(|p| p.playing).unwrap_or(&sample)),
            lyrics: Some(&lyrics),
            now,
            time,
            volume: Some(crate::mixer::Volume { level: 0.6, muted: false }),
            bands: &bands,
            still,
            detail: 1.0,
            elapsed: 33.0,
        };
        let scale = picture.w / SCREEN.0;
        let whole = Rect::new(0.0, 0.0, SCREEN.0, SCREEN.1);
        let behind = self.stills[0].as_ref().map(|still| Behind {
            light: still,
            deep: still,
            ground: Ground::Between(FIELD.0, FIELD.1),
            whole,
        });
        let free = Rect { h: SCREEN.1 - 48.0, ..whole };
        let notch = widgets::notch_area(SCREEN, 1.0);
        let taken: &[Rect] = if stage.settings.notch { &[notch] } else { &[] };
        let canvas = stage.canvas;
        let sample = &mut self.verse;
        canvas.masked(picture, 12.0, || {
            canvas.placed(picture.x, picture.y, scale, || {
                if stage.settings.notch {
                    canvas.fill(Rect::new(SCREEN.0 / 2.0 - 90.0, -14.0, 180.0, 46.0), 14.0, Color::BLACK);
                }
                show.small(canvas, behind.as_ref(), free, taken, &mut sample.keep, &mut sample.lines);
                let bar = Rect { y: free.bottom(), h: 48.0, ..whole };
                canvas.fill(bar, 0.0, Color::rgb(32, 34, 44).fade(0.86));
                for index in 0..6 {
                    let tile =
                        Rect::new(SCREEN.0 / 2.0 - 132.0 + 44.0 * index as f32, bar.y + 12.0, 24.0, 24.0);
                    canvas.fill(tile, 6.0, Color::WHITE.fade(0.85));
                }
            });
        });
    }

    /// On and off, beside the preview.
    fn beside(&self, stage: &Stage, at: Rect, touch: &mut Touch) {
        let (canvas, color) = (stage.canvas, &stage.design.theme.color);
        let options = &stage.settings.verse;
        let (x, w) = (at.x, SIZE.0 - EDGE - at.x);
        let mut y = at.y + 2.0;
        stage.switch(touch, (x, y), "Show MusicVerse", options.on, Choice::Music(Change::On));
        y += 40.0;
        let says = match (options.on, stage.music.away, stage.view.playing) {
            (false, ..) => "It is off. Choosing a theme switches it on.".to_owned(),
            (_, true, _) => "It is hidden for now.".to_owned(),
            (_, _, None) if options.only_playing => {
                "It comes out as soon as a song plays in Spotify, a browser or any other app.".to_owned()
            }
            (_, _, Some(playing)) => format!("Now: {}", playing.track.title),
            _ => "No song plays right now.".to_owned(),
        };
        canvas.paragraph(x, y, w, &says, Text::Body, color.text_secondary);
        y += canvas.text_height(&says, Text::Body, w) + 12.0;
        let width = stage.small_chip(touch, (x, y), "Fill the screen", false, Change::Full);
        if options.on {
            let label = if stage.music.away { "Bring it back" } else { "Hide for now" };
            stage.small_chip(touch, (x + width + 8.0, y), label, stage.music.away, Change::Hide);
        }
        y += 42.0;
        let mix = &options.mix;
        if self.verse.part == Part::Colors {
            let listen = Choice::Music(Change::Listen);
            stage.switch(touch, (x, y), "Move with the real sound", options.listen, listen);
            let about = "MOCHI then listens to what your speakers play, but only while something moves with \
                         it. The sound becomes a few numbers at once. It is never recorded, saved or \
                         sent. Without this, everything moves calmly by itself.";
            canvas.paragraph(x, y + 34.0, w, about, Text::Caption, color.text_secondary);
        }
        let place = match self.verse.part {
            Part::Player if mix.player != Form::None => {
                Some(("Where the player is", mix.player_at, Change::PlayerAt as fn(Spot) -> Change))
            }
            Part::Lyrics if mix.lyrics => {
                Some(("Where the lyrics are", mix.lyrics_at, Change::LyricsAt as fn(Spot) -> Change))
            }
            _ => None,
        };
        if let Some((title, now, change)) = place {
            canvas.text(Rect::new(x, y, w, 20.0), title, Text::Label, color.text, Align::Left);
            y += 24.0;
            for (index, spot) in Spot::ALL.iter().enumerate() {
                let (column, row) = ((index % 3) as f32, (index / 3) as f32);
                let cell = Rect::new(x + column * 42.0, y + row * 25.0, 38.0, 21.0);
                let state = touch.target(cell, Action::Choose(Choice::Music(change(*spot))));
                let (fill, edge) = if *spot == now {
                    (stage.design.accent_ink, stage.design.accent_ink)
                } else {
                    (color.surface_raised.mix(color.text, 0.10 * state.hover), color.border_strong)
                };
                canvas.fill(cell, 6.0, fill);
                canvas.outline(cell, 6.0, 1.0, edge);
            }
            let words = Rect::new(x + 138.0, y + 24.0, w - 138.0, 22.0);
            canvas.text(words, now.label(), Text::Body, color.text_secondary, Align::Left);
        }
    }

    fn themes(&mut self, stage: &Stage, area: Rect, touch: &mut Touch) {
        let (options, canvas) = (&stage.settings.verse, stage.canvas);
        let cover = self.verse.keep.player.colors();
        let (w, h) = ((area.w - 48.0) / 5.0, 56.0);
        let mut y = area.y;
        for (index, preset) in Preset::ALL.iter().enumerate() {
            let mix = preset.mix();
            let x = area.x + (w + 12.0) * (index % 5) as f32;
            let tile = Rect::new(x, y + (h + 6.0) * (index / 5) as f32, w, h);
            touch.target(tile, Action::Choose(Choice::Music(Change::Preset(*preset))));
            let lit = self.is_lit(touch, tile);
            let pill = Rect { h: 32.0, ..tile };
            let colors = stops(mix.colors.trio(stage.design, cover), 0.0, 1.0);
            canvas.gradient(pill, 12.0, &colors, (pill.x, 0.0), (pill.right(), 0.0));
            stage.frame(pill, lit, options.on && options.mix == mix);
            stage.caption(tile, pill, preset.label(), "");
        }
        y += (h + 6.0) * 3.0 + 8.0;
        let mut own: Chips = Vec::new();
        for (index, (name, mix)) in stage.music.mine.iter().enumerate() {
            own.push((name, options.on && options.mix == *mix, Change::Mine(index)));
        }
        if !own.is_empty() {
            own.truncate(6);
            stage.row(touch, area, &mut y, "Your own", own);
        }
        let mut more: Chips = vec![
            ("Save this one…", false, Change::Save),
            ("Bring one from a file…", false, Change::Bring),
            ("Folder…", false, Change::Folder),
        ];
        // Only the one that is in use, so nobody deletes another by mistake.
        let used = stage.music.mine.iter().position(|(_, mix)| options.on && options.mix == *mix);
        let label = used.map(|index| format!("Delete \"{}\"…", stage.music.mine[index].0));
        if let Some((index, label)) = used.zip(label.as_deref()) {
            more.push((label, false, Change::Forget(index)));
        }
        stage.row(touch, area, &mut y, "Keep and share", more);
    }
}

impl Stage<'_> {
    fn small_chip(&self, touch: &mut Touch, at: (f32, f32), label: &str, on: bool, change: Change) -> f32 {
        let (canvas, color) = (self.canvas, &self.design.theme.color);
        let rect = Rect::new(at.0, at.1, canvas.measure(label, Text::Label) + 22.0, 29.0);
        let state = touch.target(rect, Action::Choose(Choice::Music(change)));
        let (fill, ink) = if on {
            (color.accent, self.design.on_accent)
        } else {
            (color.surface_raised.mix(color.text, 0.07 * state.hover), color.text)
        };
        canvas.fill(rect, 14.5, fill);
        if !on {
            canvas.outline(rect, 14.5, 1.0, color.border_strong);
        }
        canvas.text(rect, label, Text::Label, ink, Align::Center);
        rect.w
    }

    /// A name and its buttons, in as many lines as they need.
    fn row(&self, touch: &mut Touch, area: Rect, y: &mut f32, name: &str, chips: Chips) {
        let color = self.design.theme.color.text_secondary;
        let words = Rect::new(area.x, *y, NAME, 29.0);
        self.canvas.text(words, name, Text::Body, color, Align::Left);
        let mut x = area.x + NAME;
        for (label, on, change) in chips {
            let w = self.canvas.measure(label, Text::Label) + 22.0;
            if x + w > area.right() && x > area.x + NAME {
                (x, *y) = (area.x + NAME, *y + ROW);
            }
            x += self.small_chip(touch, (x, *y), label, on, change) + 7.0;
        }
        *y += ROW + 5.0;
    }

    fn player_part(&self, area: Rect, touch: &mut Touch) {
        let (mix, mut y) = (&self.settings.verse.mix, area.y);
        self.row(touch, area, &mut y, "Player", all(Form::ALL, mix.player, Form::label, Change::Player));
        let effects = &Effect::ALL[1..];
        self.row(touch, area, &mut y, "Made of", all(effects, mix.made_of, Effect::label, Change::MadeOf));
        let sizes = all(&WidgetSize::ALL, mix.size, WidgetSize::label, Change::Size);
        self.row(touch, area, &mut y, "Size", sizes);
        self.solid(touch, area, &mut y);
        self.switch(touch, (area.x, y + 4.0), "Show the cover", mix.cover, Choice::Music(Change::Cover));
    }

    fn solid(&self, touch: &mut Touch, area: Rect, y: &mut f32) {
        let mix = &self.settings.verse.mix;
        let names = ["Solid", "85 %", "70 %", "50 %"];
        let chips = SOLID.iter().zip(names).map(|(s, name)| (name, *s == mix.solid, Change::Solid(*s)));
        self.row(touch, area, y, "See-through", chips.collect());
    }

    fn lyrics_part(&self, area: Rect, touch: &mut Touch) {
        let (mix, mut y) = (&self.settings.verse.mix, area.y);
        let look = |look: Look| look.label();
        let looks: Chips = Look::ALL
            .iter()
            .map(|one| (look(*one), mix.lyrics && *one == mix.look, Change::Look(*one)))
            .collect();
        self.row(touch, area, &mut y, "Look", looks);
        self.row(touch, area, &mut y, "Font", all(Face::ALL, mix.face, Face::label, Change::Face));
        let grounds = all(verse::Ground::ALL, mix.ground, verse::Ground::label, Change::Ground);
        self.row(touch, area, &mut y, "Behind them", grounds);
        self.row(touch, area, &mut y, "Line spacing", all(Room::ALL, mix.room, Room::label, Change::Room));
        let at = (area.x + 440.0, y - ROW - 5.0);
        self.switch(touch, at, "Show the lyrics", mix.lyrics, Choice::Music(Change::Lyrics));
    }

    fn colors_part(&self, area: Rect, touch: &mut Touch) {
        let (mix, mut y) = (&self.settings.verse.mix, area.y);
        let colors = all(&Gradient::ALL, mix.colors, Gradient::label, Change::Colors);
        self.row(touch, area, &mut y, "Colours", colors);
        let visuals = all(Visual::ALL, mix.visual, Visual::label, Change::Visual);
        self.row(touch, area, &mut y, "Dances", visuals);
        self.row(
            touch,
            area,
            &mut y,
            "Small lights",
            all(Motes::ALL, mix.motes, Motes::label, Change::Motes),
        );
        self.row(touch, area, &mut y, "Movement", all(Pace::ALL, mix.pace, Pace::label, Change::Pace));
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
        self.row(touch, area, &mut y, "Shortcut", all(Keys::ALL, options.keys, Keys::label, Change::Keys));
        let quality = all(Quality::ALL, options.quality, Quality::label, Change::Quality);
        self.row(touch, area, &mut y, "Quality", quality);
        let screens = &self.outside.screens;
        if screens.len() > 1 {
            let used = self.outside.screen(&options.screen).map(|screen| screen.name.as_str());
            let names: Vec<String> = (1..=screens.len()).map(|number| format!("Screen {number}")).collect();
            let chips = screens.iter().zip(&names).enumerate().map(|(index, (screen, name))| {
                (name.as_str(), used == Some(screen.name.as_str()), Change::Screen(index))
            });
            self.row(touch, area, &mut y, "Screen", chips.collect());
        }
        let color = &self.design.theme.color;
        let Some((found, by)) = self.music.song else {
            let row = Rect::new(area.x, y + 4.0, area.w, 20.0);
            let text = "Play a song to bring its lyrics from a file, edit them or set their times.";
            return self.canvas.text(row, text, Text::Body, color.text_secondary, Align::Left);
        };
        let moved = format!("Back to normal ({:+.1} s)", f64::from(by) / 1000.0);
        if found {
            let mut times: Chips = vec![
                ("0.5 s sooner", false, Change::Later(-500)),
                ("0.1 s sooner", false, Change::Later(-100)),
                ("0.1 s later", false, Change::Later(100)),
                ("0.5 s later", false, Change::Later(500)),
            ];
            if by != 0 {
                times.push((&moved, false, Change::InTime));
            }
            self.row(touch, area, &mut y, "This song", times);
        }
        let mut lyrics: Chips = vec![
            ("Lyrics from a file…", false, Change::LyricsFile),
            ("Edit them…", false, Change::LyricsEdit),
            ("Read them again", false, Change::LyricsRead),
        ];
        if found {
            lyrics.push(("Tap along to set the times…", false, Change::TapStart));
        }
        self.row(touch, area, &mut y, if found { "" } else { "This song" }, lyrics);
    }
}
