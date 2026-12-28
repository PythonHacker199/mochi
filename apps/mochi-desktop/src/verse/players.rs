//! The players of MusicVerse: seven on the desktop, and one that fills the screen.
//!
//! In each of them the artwork comes first, then the names, then the time, then the
//! buttons. Nothing moves by itself except the time.

use mochi_design::Color;
use mochi_design::icons::Icon;
use mochi_design::prefs::{Design, IconStyle};
use mochi_design::shape::Shape;
use mochi_design::tokens::{Elevation, Text, approach};
use mochi_paint::{Align, Canvas, Lettering, Rect, Resources};

use super::style::{GRID, Palette, Voice};
use super::{Form, Mix};
use crate::backdrop::Behind;
use crate::colors::Trio;
use crate::effects::Effect;
use crate::media::{Playing, Repeat};
use crate::menu::Choice;
use crate::mixer::Volume;
use crate::player::{Look, Next, Player, clock, progress_wake};
use crate::sound::Bands;
use crate::touch::{Action, Touch};
use crate::verse::Change;

/// The closed capsule.
const PILL: f32 = 56.0;
/// Dark, for signs on light buttons.
const NIGHT: Color = Color::rgb(24, 24, 28);

impl Form {
    /// The room it needs, in DIPs.
    pub const fn size(self) -> (f32, f32) {
        match self {
            Self::Card => (440.0, 136.0),
            Self::Capsule => (344.0, 152.0),
            Self::Album => (272.0, 344.0),
            Self::Cinema => (768.0, 216.0),
            Self::Side => (256.0, 456.0),
            Self::Receiver => (480.0, 152.0),
            Self::Line | Self::None => (464.0, 56.0),
        }
    }

    /// Whether it shows the sound by itself.
    pub const fn dances(self) -> bool {
        matches!(self, Self::Receiver)
    }
}

pub struct Stage<'a> {
    pub canvas: &'a Canvas<'a>,
    pub res: &'a Resources,
    pub design: &'a Design,
    pub behind: Option<&'a Behind<'a>>,
    pub area: Rect,
    pub mix: &'a Mix,
    pub trio: Trio,
    pub playing: Option<&'a Playing>,
    pub volume: Option<Volume>,
    pub bands: &'a Bands,
    /// Milliseconds since the last picture.
    pub elapsed: f32,
    pub still: bool,
    /// The capsule grows upwards.
    pub upwards: bool,
}

/// What a player remembers between two pictures.
#[derive(Default)]
pub struct Keep {
    pub player: Player,
    /// The composition, if there is one instead of a player.
    pub stage: super::stage::Props,
    /// How far the capsule is open.
    open: f32,
    /// Where the pointer was moved to last, and when.
    hand: Option<((f32, f32), f32)>,
}

impl Keep {
    /// The graphics device is gone.
    pub fn forget(&mut self) {
        self.player.forget();
        self.stage.forget();
    }

    /// For how many more seconds controls should be seen. They go when the pointer rests.
    pub fn hand(&mut self, pointer: Option<(f32, f32)>, time: f32) -> Option<f32> {
        let at = pointer?;
        let moved = self.hand.is_none_or(|(old, _)| (old.0 - at.0).hypot(old.1 - at.1) > 2.0);
        if moved {
            self.hand = Some((at, time));
        }
        let left = self.hand.map_or(0.0, |(_, since)| since + 2.8 - time);
        (left > 0.0).then_some(left)
    }

    /// The capsule is on its way.
    pub fn opens(&self, form: Form, over: bool) -> bool {
        form == Form::Capsule && self.open != f32::from(u8::from(over))
    }

    /// The part of `area` that takes clicks.
    pub fn reach(&self, form: Form, area: Rect, upwards: bool) -> Rect {
        if form != Form::Capsule {
            return area;
        }
        let h = PILL + (area.h - PILL) * self.open;
        Rect { y: if upwards { area.bottom() - h } else { area.y }, h, ..area }
    }

    pub fn draw(&mut self, s: &Stage, touch: &mut Touch) -> Next {
        touch.targets.clear();
        let over = touch.pointer.is_some();
        let goal = f32::from(u8::from(over));
        let duration = s.design.duration(mochi_design::tokens::Motion::Settle);
        let open = approach(self.open, goal, s.elapsed, duration);
        self.open = if (open - goal).abs() < 0.01 || s.still { goal } else { open };
        let Some(playing) = s.playing else {
            s.idle(self.reach(s.mix.player, s.area, s.upwards));
            return Next::Never;
        };
        let p = &self.player;
        match s.mix.player {
            Form::Card => s.card(p, playing, touch),
            Form::Capsule => {
                let shape = self.reach(Form::Capsule, s.area, s.upwards);
                s.capsule(p, playing, touch, shape, self.open);
            }
            Form::Album => s.album(p, playing, touch, over),
            Form::Receiver => s.receiver(p, playing, touch),
            Form::Cinema => s.cinema(p, playing, touch),
            Form::Side => s.side(p, playing, touch),
            Form::Line | Form::None => s.line(p, playing, touch, over),
        }
        let opening = s.mix.player == Form::Capsule && self.open != goal;
        if opening { Next::Frame } else { progress_wake(playing) }
    }
}

pub fn names(playing: &Playing) -> (&str, &str) {
    let track = &playing.track;
    (&track.title, if track.artist.is_empty() { &track.album } else { &track.artist })
}

/// Seconds to the end, as `-1:24`.
fn left(playing: &Playing) -> String {
    let left = playing.track.duration - playing.position();
    if playing.track.duration > 0.0 { format!("-{}", clock(left)) } else { clock(playing.position()) }
}

fn part(playing: &Playing) -> f32 {
    if playing.track.duration > 0.0 { (playing.position() / playing.track.duration) as f32 } else { 0.0 }
}

impl Stage<'_> {
    fn panel(&self, rect: Rect, radius: f32) {
        let color = &self.design.theme.color;
        let effect = self.mix.made_of;
        if effect != Effect::Clear {
            self.canvas.shadow(rect, radius, Elevation::Raised, color.shadow);
        }
        effect.panel(self.canvas, self.behind, rect, radius, color.surface_raised, color.text, 0.97);
        if effect == Effect::Opaque {
            self.canvas.outline(rect, radius, 1.0, color.border);
        }
    }

    /// One ink for everything, and the play button in that ink.
    fn look(&self) -> Look {
        let design = self.mix.made_of.design(self.design, self.behind, self.area);
        let ink = design.theme.color.text;
        Look { ink, main: ink, on_main: if ink.luminance() > 0.5 { NIGHT } else { Color::WHITE } }
    }

    fn text(&self, rect: Rect, text: &str, style: Text, color: Color, align: Align) {
        self.canvas.text(rect, text, style, color, align);
    }

    /// The artwork with hard, slightly rounded edges, or a plain plate without one.
    fn artwork(&self, p: &Player, rect: Rect, radius: f32, look: &Look) {
        if !(self.mix.cover && p.draw_whole(self.canvas, rect, radius)) {
            self.canvas.fill(rect, radius, look.ink.fade(0.12));
            let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
            let ink = look.ink.fade(0.75);
            self.canvas.icon(Icon::Music, x, y, rect.w * 0.34, ink, ink.fade(0.0), IconStyle::Line);
        }
    }

    /// Shuffle or repeat, if the player has it.
    fn toggle(&self, touch: &mut Touch, at: (f32, f32), icon: Icon, on: bool, action: Action, ink: Color) {
        let state = touch.target(Rect::new(at.0 - 14.0, at.1 - 14.0, 28.0, 28.0), action);
        self.canvas.circle(at.0, at.1, 14.0, ink.fade(0.10 * state.hover + 0.10 * state.press));
        let color = ink.fade(if on { 1.0 } else { 0.5 });
        self.canvas.icon(icon, at.0, at.1, 16.0, color, color.fade(0.0), IconStyle::Line);
        if on {
            self.canvas.circle(at.0, at.1 + 12.0, 1.8, ink);
        }
    }

    fn toggles(&self, playing: &Playing, touch: &mut Touch, left: (f32, f32), right: (f32, f32), ink: Color) {
        if let Some(on) = playing.shuffle {
            self.toggle(touch, left, Icon::Shuffle, on, Action::Shuffle, ink);
        }
        if let Some(how) = playing.repeat {
            self.toggle(touch, right, Icon::Repeat, how != Repeat::Off, Action::Repeat, ink);
            if how == Repeat::One {
                let one = Rect::new(right.0 + 5.0, right.1 - 16.0, 12.0, 14.0);
                self.text(one, "1", Text::Caption, ink, Align::Center);
            }
        }
    }

    fn volume(&self, touch: &mut Touch, rect: Rect, ink: Color) {
        let Some(volume) = self.volume else { return };
        let icon = if volume.muted { Icon::Quiet } else { Icon::Speaker };
        let y = rect.y + rect.h / 2.0;
        let state = touch.target(Rect::new(rect.x - 3.0, rect.y, 24.0, rect.h), Action::Mute);
        let sign = ink.fade(0.75 + 0.25 * state.hover);
        self.canvas.icon(icon, rect.x + 9.0, y, 16.0, sign, ink.fade(0.0), IconStyle::Line);
        let bar = Rect::new(rect.x + 26.0, rect.y, rect.w - 26.0, rect.h);
        let state = touch.target(bar, Action::Volume);
        let line = Rect::new(bar.x, y - 1.5, bar.w, 3.0);
        let level = if volume.muted { 0.0 } else { volume.level };
        self.canvas.fill(line, 1.5, ink.fade(0.22));
        self.canvas.fill(Rect { w: line.w * level, ..line }, 1.5, ink.fade(0.85));
        self.canvas.circle(line.x + line.w * level, y, 3.5 + 1.5 * state.hover, ink);
    }

    /// Nothing plays, and the person wants to see it anyway.
    fn idle(&self, rect: Rect) {
        self.panel(rect, 12.0f32.min(rect.h / 2.0));
        self.text(rect, "Play a song in any app", Text::Label, self.look().ink, Align::Center);
    }

    /// The artwork fills the left end; everything else stands on one line of text.
    fn card(&self, p: &Player, playing: &Playing, touch: &mut Touch) {
        let r = self.area;
        self.panel(r, 14.0);
        let look = self.look();
        let mut x = r.x + GRID * 2.0;
        if self.mix.cover {
            let side = r.h - GRID * 4.0;
            self.artwork(p, Rect::new(x, r.y + GRID * 2.0, side, side), 6.0, &look);
            x += side + GRID * 2.0;
        }
        let w = r.right() - GRID * 2.5 - x;
        let (title, by) = names(playing);
        self.text(Rect::new(x, r.y + 14.0, w, 22.0), title, Text::Heading, look.ink, Align::Left);
        self.text(Rect::new(x, r.y + 36.0, w, 20.0), by, Text::Body, look.ink.fade(0.66), Align::Left);
        p.progress(self.canvas, touch, &look, playing, Rect::new(x, r.y + 60.0, w, 16.0), true);
        let y = r.bottom() - 25.0;
        let middle = x + 76.0;
        p.controls(self.canvas, touch, &look, playing, middle, y, 14.0);
        self.toggles(playing, touch, (x + 12.0, y), (x + 140.0, y), look.ink);
        self.volume(touch, Rect::new(r.right() - GRID * 2.5 - 104.0, y - 10.0, 104.0, 20.0), look.ink);
    }

    /// At rest only what plays. Under the pointer it opens.
    fn capsule(&self, p: &Player, playing: &Playing, touch: &mut Touch, r: Rect, open: f32) {
        self.panel(r, PILL / 2.0);
        let look = self.look();
        // The row with the names stays where the pointer found it.
        let row = Rect { y: if self.upwards { r.bottom() - PILL } else { r.y }, h: PILL, ..r };
        let mut x = row.x + GRID * 2.5;
        if self.mix.cover {
            self.artwork(p, Rect::new(row.x + GRID, row.y + GRID, 40.0, 40.0), 20.0, &look);
            x = row.x + GRID * 7.5;
        }
        let (title, by) = names(playing);
        let w = row.right() - 58.0 - x;
        self.text(Rect::new(x, row.y + 9.0, w, 20.0), title, Text::Label, look.ink, Align::Left);
        self.text(Rect::new(x, row.y + 28.0, w, 17.0), by, Text::Caption, look.ink.fade(0.66), Align::Left);
        let (cx, cy) = (row.right() - 30.0, row.y + PILL / 2.0);
        self.canvas.ring(cx, cy, 17.0, 2.0, 1.0, look.ink.fade(0.18));
        self.canvas.ring(cx, cy, 17.0, 2.0, part(playing), look.ink);
        let state = touch.target(Rect::new(cx - 18.0, cy - 18.0, 36.0, 36.0), Action::PlayPause);
        self.canvas.circle(cx, cy, 14.0, look.ink.fade(0.12 * state.hover));
        let icon = if playing.playing { Icon::Pause } else { Icon::Play };
        self.canvas.icon(icon, cx, cy, 14.0, look.ink, look.ink, IconStyle::Duotone);
        if open < 0.5 {
            return;
        }
        let soft = look.fade((open - 0.5) * 2.0);
        let top = if self.upwards { r.y + 6.0 } else { row.bottom() };
        p.controls(self.canvas, touch, &soft, playing, r.x + r.w / 2.0, top + 26.0, 16.0);
        self.toggles(playing, touch, (r.x + 40.0, top + 26.0), (r.right() - 40.0, top + 26.0), soft.ink);
        let line = Rect::new(r.x + 28.0, top + 54.0, r.w - 56.0, 16.0);
        p.progress(self.canvas, touch, &soft, playing, line, false);
    }

    /// The artwork is the player. The buttons only come under the pointer.
    fn album(&self, p: &Player, playing: &Playing, touch: &mut Touch, over: bool) {
        let (canvas, r) = (self.canvas, self.area);
        let art = Rect { h: r.w, ..r };
        canvas.shadow(art, 8.0, Elevation::Floating, self.design.theme.color.shadow);
        let names_at = Rect { y: art.bottom(), h: r.bottom() - art.bottom(), ..r };
        let ink = Effect::Clear.design(self.design, self.behind, names_at).theme.color.text;
        if !(self.mix.cover && p.draw_whole(canvas, art, 8.0)) {
            canvas.fill(art, 8.0, Color::rgb(44, 44, 50));
            let white = Color::WHITE.fade(0.8);
            let (x, y) = (art.x + art.w / 2.0, art.y + art.h / 2.0);
            canvas.icon(Icon::Music, x, y, 72.0, white, white.fade(0.0), IconStyle::Line);
        }
        if over {
            let dark = [(0.0, Color::BLACK.fade(0.30)), (1.0, Color::BLACK.fade(0.72))];
            canvas.gradient(art, 8.0, &dark, (0.0, art.y), (0.0, art.bottom()));
            let look = Look::ON_DARK;
            let (x, y) = (art.x + art.w / 2.0, art.y + art.h / 2.0);
            p.controls(canvas, touch, &look, playing, x, y, 25.0);
            let foot = art.bottom() - 46.0;
            self.toggles(
                playing,
                touch,
                (art.x + 28.0, art.y + 28.0),
                (art.right() - 28.0, art.y + 28.0),
                look.ink,
            );
            let line = Rect::new(art.x + GRID * 2.0, foot, art.w - GRID * 4.0, 16.0);
            p.progress(canvas, touch, &look, playing, line, true);
        }
        let shade = if ink.luminance() > 0.5 { Color::BLACK.fade(0.66) } else { Color::WHITE.fade(0.75) };
        let (title, by) = names(playing);
        let line = Rect::new(r.x, art.bottom() + 12.0, r.w, 2.0);
        canvas.halo(shade, 5.0, || {
            // Under the pointer the time is on the artwork.
            if !over {
                canvas.fill(line, 1.0, ink.fade(0.28));
                canvas.fill(Rect { w: line.w * part(playing), ..line }, 1.0, ink);
            }
            self.text(Rect::new(r.x, line.y + 10.0, r.w, 22.0), title, Text::Heading, ink, Align::Left);
            self.text(Rect::new(r.x, line.y + 31.0, r.w, 20.0), by, Text::Body, ink.fade(0.8), Align::Left);
        });
    }

    /// The front of a stereo: a matt plate, a small window, keys and a knob.
    fn receiver(&self, p: &Player, playing: &Playing, touch: &mut Touch) {
        let (canvas, r) = (self.canvas, self.area);
        canvas.shadow(r, 6.0, Elevation::Raised, self.design.theme.color.shadow);
        let plate =
            [(0.0, Color::rgb(58, 58, 61)), (0.04, Color::rgb(44, 44, 47)), (1.0, Color::rgb(34, 34, 37))];
        canvas.gradient(r, 6.0, &plate, (0.0, r.y), (0.0, r.bottom()));
        let palette = Palette::on_dark(self.trio);
        let glow = palette.accent;
        let window = Rect::new(r.x + GRID * 2.0, r.y + GRID * 2.0, 316.0, 74.0);
        canvas.fill(window, 3.0, Color::rgb(13, 14, 15));
        canvas.outline(window, 3.0, 1.0, Color::BLACK.fade(0.6));
        let (title, by) = names(playing);
        let how = Voice::Console.lettering(super::Face::Own, &self.design.font);
        let row = |text: &str, y: f32, size: f32, color: Color, wide: f32| {
            let how = Lettering { size, ..how };
            if let Some(block) = canvas.try_make(|| self.res.letters(text, &how)) {
                canvas.clipped(Rect::new(window.x + 12.0, y, wide, 26.0), || {
                    canvas.block(&block, window.x + 12.0, y, color);
                });
            }
        };
        row(title, window.y + 9.0, 16.0, glow, window.w - 92.0);
        row(by, window.y + 31.0, 12.0, glow.fade(0.7), window.w - 92.0);
        let time = Rect::new(window.right() - 82.0, window.y + 11.0, 70.0, 18.0);
        self.text(time, &left(playing), Text::Caption, glow, Align::Right);
        // Level bars of the real sound. They lie flat if MOCHI does not listen.
        for i in 0..32usize {
            let level = self.bands[i * 39 / 31];
            let tall = 1.5 + 13.0 * level;
            let bar = Rect::new(window.x + 12.0 + i as f32 * 9.2, window.bottom() - 8.0 - tall, 6.0, tall);
            canvas.fill(bar, 0.0, glow.fade(0.35 + 0.6 * level));
        }
        let white = Color::rgb(232, 231, 228);
        let look = Look { ink: white, main: white, on_main: NIGHT };
        p.progress(
            canvas,
            touch,
            &look,
            playing,
            Rect::new(window.x, window.bottom() + 6.0, window.w, 14.0),
            false,
        );
        // Keys, all of the same size.
        let mut keys = vec![
            (Icon::Previous, Action::Previous, false),
            (if playing.playing { Icon::Pause } else { Icon::Play }, Action::PlayPause, false),
            (Icon::Next, Action::Next, false),
        ];
        keys.extend(playing.shuffle.map(|on| (Icon::Shuffle, Action::Shuffle, on)));
        keys.extend(playing.repeat.map(|how| (Icon::Repeat, Action::Repeat, how != Repeat::Off)));
        let step = (window.w + 6.0) / keys.len() as f32;
        for (i, (icon, action, on)) in keys.into_iter().enumerate() {
            let key = Rect::new(window.x + step * i as f32, r.bottom() - 40.0, step - 6.0, 26.0);
            let state = touch.target(key, action);
            let top =
                Color::rgb(66, 66, 70).mix(Color::WHITE, 0.08 * state.hover - 0.06 * state.press.min(1.0));
            canvas.fill(Rect { y: key.y + 1.5, ..key }, 3.0, Color::BLACK.fade(0.5));
            canvas.fill(Rect { y: key.y + state.press, ..key }, 3.0, top);
            let ink = if on { glow } else { white };
            canvas.icon(icon, key.x + key.w / 2.0, key.y + 13.0, 14.0, ink, ink, IconStyle::Duotone);
        }
        self.knob(touch, (r.right() - 70.0, r.y + r.h / 2.0), 40.0, white);
    }

    /// The volume. Left of the knob is quiet, right of it is loud.
    fn knob(&self, touch: &mut Touch, (x, y): (f32, f32), radius: f32, ink: Color) {
        let Some(volume) = self.volume else { return };
        let canvas = self.canvas;
        let level = if volume.muted { 0.0 } else { volume.level };
        let around =
            Rect::new(x - radius - 12.0, y - radius - 12.0, (radius + 12.0) * 2.0, (radius + 12.0) * 2.0);
        let state = touch.target(around, Action::Volume);
        // From 7 o'clock to 5 o'clock.
        let point = |part: f32, far: f32| {
            let (sin, cos) = (std::f32::consts::PI * (0.75 + 1.5 * part)).sin_cos();
            (x + cos * far, y + sin * far)
        };
        for tick in 0..=10u8 {
            let part = f32::from(tick) / 10.0;
            let color = ink.fade(if part <= level + 0.01 && level > 0.0 { 0.85 } else { 0.25 });
            canvas.line(point(part, radius + 6.0), point(part, radius + 10.0), 1.5, color);
        }
        canvas.circle(x, y + 2.5, radius, Color::BLACK.fade(0.45));
        let face = [(0.0, Color::rgb(92, 92, 96)), (1.0, Color::rgb(46, 46, 50))];
        canvas.gradient_shape(&Shape::circle(x, y, radius), &face, (x, y - radius), (x, y + radius));
        canvas.circle(x, y, radius - 5.0, Color::rgb(60, 60, 64).mix(Color::WHITE, 0.05 * state.hover));
        canvas.line(point(level, radius * 0.42), point(level, radius * 0.78), 3.0, ink);
    }

    /// A wide shelf in the colours of the cover, with the title in large type.
    fn cinema(&self, p: &Player, playing: &Playing, touch: &mut Touch) {
        let (canvas, r) = (self.canvas, self.area);
        let radius = 12.0;
        canvas.shadow(r, radius, Elevation::Raised, self.design.theme.color.shadow);
        canvas.fill(r, radius, Color::rgb(28, 28, 32));
        if self.mix.made_of != Effect::Opaque && self.mix.cover {
            p.backdrop(canvas, r, radius, 1.0);
        }
        let look = Look::ON_DARK;
        let pad = GRID * 3.0;
        let mut x = r.x + pad;
        if self.mix.cover {
            let side = r.h - pad * 2.0;
            self.artwork(p, Rect::new(x, r.y + pad, side, side), 4.0, &look);
            x += side + GRID * 4.0;
        }
        let w = r.right() - pad - GRID - x;
        let (title, by) = names(playing);
        let album = &playing.track.album;
        let same = album == title || album == by;
        self.text(
            Rect::new(x, r.y + 24.0, w, 18.0),
            if same { "" } else { album },
            Text::Caption,
            look.ink.fade(0.6),
            Align::Left,
        );
        self.text(Rect::new(x, r.y + 40.0, w, 42.0), title, Text::Display, look.ink, Align::Left);
        self.text(Rect::new(x, r.y + 82.0, w, 24.0), by, Text::Heading, look.ink.fade(0.72), Align::Left);
        p.progress(canvas, touch, &look, playing, Rect::new(x, r.y + 116.0, w, 18.0), true);
        let y = r.bottom() - pad - 18.0;
        p.controls(canvas, touch, &look, playing, x + 100.0, y, 19.0);
        self.toggles(playing, touch, (x + 14.0, y), (x + 186.0, y), look.ink);
        self.volume(touch, Rect::new(x + w - 140.0, y - 10.0, 140.0, 20.0), look.ink);
    }

    /// A tall sleeve: artwork on top, and the rest in one column below it.
    fn side(&self, p: &Player, playing: &Playing, touch: &mut Touch) {
        let r = self.area;
        self.panel(r, 14.0);
        let look = self.look();
        let pad = GRID * 2.0;
        let art = Rect::new(r.x + pad, r.y + pad, r.w - pad * 2.0, r.w - pad * 2.0);
        self.artwork(p, art, 6.0, &look);
        let (title, by) = names(playing);
        let mut y = art.bottom() + GRID * 2.0;
        self.text(Rect::new(art.x, y, art.w, 24.0), title, Text::Heading, look.ink, Align::Left);
        y += 23.0;
        self.text(Rect::new(art.x, y, art.w, 20.0), by, Text::Body, look.ink.fade(0.66), Align::Left);
        y += 30.0;
        p.progress(self.canvas, touch, &look, playing, Rect::new(art.x, y, art.w, 18.0), true);
        y += 62.0;
        p.controls(self.canvas, touch, &look, playing, r.x + r.w / 2.0, y, 21.0);
        self.toggles(playing, touch, (art.x + 13.0, y), (art.right() - 13.0, y), look.ink);
        self.volume(touch, Rect::new(art.x, r.bottom() - 40.0, art.w, 20.0), look.ink);
    }

    /// One row of text on the wallpaper, and a rule below it that is the time.
    fn line(&self, p: &Player, playing: &Playing, touch: &mut Touch, over: bool) {
        let (canvas, r) = (self.canvas, self.area);
        let ink = Effect::Clear.design(self.design, self.behind, r).theme.color.text;
        let light = ink.luminance() > 0.5;
        let shade = if light { Color::BLACK.fade(0.66) } else { Color::WHITE.fade(0.75) };
        let look = Look { ink, main: ink, on_main: if light { NIGHT } else { Color::WHITE } };
        if over {
            // Something to aim at, and proof that it can be taken hold of.
            canvas.fill(r, 8.0, shade.fade(0.55));
        }
        let mut x = r.x + GRID;
        let y = r.y + GRID;
        if self.mix.cover {
            self.artwork(p, Rect::new(x, y, 34.0, 34.0), 4.0, &look);
            x += 34.0 + GRID * 1.5;
        }
        let (title, by) = names(playing);
        let end = r.right() - GRID - if over { 116.0 } else { 52.0 };
        let rule = Rect::new(r.x + GRID, r.bottom() - 5.0, r.w - GRID * 2.0, 2.0);
        canvas.halo(shade, 5.0, || {
            let wide = canvas.measure(title, Text::Label).ceil().min((end - x) * 0.68);
            let row = Rect::new(x, y + 7.0, wide + 2.0, 20.0);
            self.text(row, title, Text::Label, ink, Align::Left);
            let after = Rect::new(row.right() + 10.0, row.y, (end - row.right() - 10.0).max(1.0), 20.0);
            self.text(after, by, Text::Body, ink.fade(0.78), Align::Left);
            canvas.fill(rule, 1.0, ink.fade(0.28));
            canvas.fill(Rect { w: rule.w * part(playing), ..rule }, 1.0, ink);
            if !over {
                let state = if playing.playing { left(playing) } else { "Paused".to_owned() };
                let time = Rect::new(r.right() - GRID - 52.0, y + 8.0, 52.0, 18.0);
                self.text(time, &state, Text::Caption, ink.fade(0.9), Align::Right);
            }
        });
        if over {
            p.controls(canvas, touch, &look, playing, r.right() - 60.0, y + 17.0, 14.0);
        }
    }

    /// Everything around the lyrics when they fill the screen. Returns the room for them.
    pub fn full(&self, p: &mut Player, touch: &mut Touch) -> Rect {
        touch.targets.clear();
        p.take_cover(self.canvas, self.playing);
        let (canvas, r) = (self.canvas, self.area);
        canvas.fill(r, 0.0, Color::rgb(18, 18, 21));
        if self.mix.cover {
            p.backdrop(canvas, r, 0.0, 0.9);
        }
        // Darker at the foot, where the small text is.
        let dark =
            [(0.0, Color::BLACK.fade(0.18)), (0.6, Color::BLACK.fade(0.24)), (1.0, Color::BLACK.fade(0.52))];
        canvas.gradient(r, 0.0, &dark, (0.0, r.y), (0.0, r.bottom()));
        self.closing(touch);
        let look = Look::ON_DARK;
        let Some(playing) = self.playing else {
            self.text(r, "Play a song in any app", Text::Title, look.ink, Align::Center);
            return Rect::default();
        };
        let pad = GRID * 5.0;
        let foot = r.bottom() - 116.0;
        let mut x = r.x + pad;
        // Looks with artwork of their own do not need it twice.
        let twice = self.mix.lyrics && matches!(self.mix.look, super::Look::Cover | super::Look::Magazine);
        if self.mix.cover && !twice {
            self.artwork(p, Rect::new(x, foot, 76.0, 76.0), 4.0, &look);
            x += 76.0 + GRID * 2.5;
        }
        self.buttons(p, touch, playing, (x, foot));
        Rect::new(r.x, r.y + 72.0, r.w, (foot - r.y - 104.0).max(1.0))
    }

    /// The controls over a composition that fills the screen: a dark strip at the foot.
    pub fn console(&self, p: &mut Player, touch: &mut Touch) {
        let r = self.area;
        self.closing(touch);
        if let Some(playing) = self.playing {
            let foot = r.bottom() - 104.0;
            self.canvas.fill(Rect::new(r.x, foot, r.w, 104.0), 0.0, Color::rgb(14, 14, 16).fade(0.94));
            self.buttons(p, touch, playing, (r.x + GRID * 5.0, foot + 6.0));
        }
    }

    /// The button that ends the full screen.
    fn closing(&self, touch: &mut Touch) {
        let (canvas, r) = (self.canvas, self.area);
        let look = Look::ON_DARK;
        let close = Rect::new(r.right() - 64.0, r.y + 24.0, 40.0, 40.0);
        let state = touch.target(close, Action::Choose(Choice::Music(Change::Full)));
        canvas.circle(close.x + 20.0, close.y + 20.0, 20.0, Color::rgb(24, 24, 28).fade(0.7));
        canvas.circle(close.x + 20.0, close.y + 20.0, 20.0, Color::WHITE.fade(0.14 * state.hover));
        let ink = look.ink.fade(0.8);
        canvas.icon(Icon::Close, close.x + 20.0, close.y + 20.0, 18.0, ink, ink, IconStyle::Line);
    }

    /// Names, buttons, time and volume in one row that begins at `x`.
    fn buttons(&self, p: &mut Player, touch: &mut Touch, playing: &Playing, (x, foot): (f32, f32)) {
        let (canvas, r, look, pad) = (self.canvas, self.area, Look::ON_DARK, GRID * 5.0);
        let (title, by) = names(playing);
        let w = (r.w / 2.0 - 220.0 - (x - r.x)).max(60.0);
        self.text(Rect::new(x, foot + 14.0, w, 30.0), title, Text::Title, look.ink, Align::Left);
        self.text(Rect::new(x, foot + 44.0, w, 22.0), by, Text::Body, look.ink.fade(0.72), Align::Left);
        let middle = r.x + r.w / 2.0;
        p.controls(canvas, touch, &look, playing, middle, foot + 22.0, 23.0);
        self.toggles(playing, touch, (middle - 112.0, foot + 22.0), (middle + 112.0, foot + 22.0), look.ink);
        p.progress(canvas, touch, &look, playing, Rect::new(middle - 180.0, foot + 56.0, 360.0, 18.0), true);
        self.volume(touch, Rect::new(r.right() - pad - 160.0, foot + 28.0, 160.0, 20.0), look.ink);
    }
}
