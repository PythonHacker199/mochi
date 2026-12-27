//! The players of MusicVerse: seven on the desktop, and one that fills the screen.

use mochi_design::Color;
use mochi_design::icons::Icon;
use mochi_design::prefs::{Design, IconStyle};
use mochi_design::shape::{Path, Shape};
use mochi_design::tokens::{Elevation, Text, approach};
use mochi_paint::{Align, Canvas, Lettering, Rect, Resources};

use super::visuals::{Scene, beat};
use super::{Form, Mix, Visual};
use crate::backdrop::Behind;
use crate::colors::{Trio, stops};
use crate::effects::Effect;
use crate::media::{Playing, Repeat};
use crate::menu::Choice;
use crate::mixer::Volume;
use crate::player::{Look, Next, Player, progress_wake};
use crate::sound::Bands;
use crate::touch::{Action, Touch};
use crate::verse::Change;

/// The closed capsule.
const PILL: f32 = 60.0;

impl Form {
    /// The room it needs, in DIPs.
    pub const fn size(self) -> (f32, f32) {
        match self {
            Self::Glass => (400.0, 184.0),
            Self::Capsule => (340.0, 150.0),
            Self::Living => (270.0, 320.0),
            Self::Console => (460.0, 216.0),
            Self::Cinema => (780.0, 108.0),
            Self::Side => (260.0, 470.0),
            Self::Quiet => (440.0, 62.0),
            Self::None => (0.0, 0.0),
        }
    }

    /// Whether it moves with the sound by itself.
    pub const fn dances(self) -> bool {
        matches!(self, Self::Living | Self::Console)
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
    pub time: f32,
    pub detail: f32,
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
    /// How far the capsule is open.
    open: f32,
}

impl Keep {
    /// The graphics device is gone.
    pub fn forget(&mut self) {
        self.player.forget();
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
        self.open = if (open - goal).abs() < 0.01 || s.design.animation == 0.0 { goal } else { open };
        let Some(playing) = s.playing else {
            s.idle(self.reach(s.mix.player, s.area, s.upwards));
            return Next::Never;
        };
        let p = &self.player;
        match s.mix.player {
            Form::Glass => s.glass(p, playing, touch),
            Form::Capsule => {
                let shape = self.reach(Form::Capsule, s.area, s.upwards);
                s.capsule(p, playing, touch, shape, self.open);
            }
            Form::Living => s.living(p, playing, touch, over),
            Form::Console => s.console(p, playing, touch),
            Form::Cinema => s.cinema(p, playing, touch),
            Form::Side => s.side(p, playing, touch),
            Form::Quiet => s.quiet(p, playing, touch, over),
            Form::None => {}
        }
        let moves = s.mix.player.dances() && playing.playing && !s.still;
        let opening = s.mix.player == Form::Capsule && self.open != goal;
        if moves || opening { Next::Frame } else { progress_wake(playing) }
    }
}

fn names(playing: &Playing) -> (&str, &str) {
    let track = &playing.track;
    (&track.title, if track.artist.is_empty() { &track.album } else { &track.artist })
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

    fn text(&self, rect: Rect, text: &str, style: Text, color: Color, align: Align) {
        self.canvas.text(rect, text, style, color, align);
    }

    /// Shuffle or repeat, if the player has it.
    fn toggle(&self, touch: &mut Touch, at: (f32, f32), icon: Icon, on: bool, action: Action, ink: Color) {
        let state = touch.target(Rect::new(at.0 - 15.0, at.1 - 15.0, 30.0, 30.0), action);
        self.canvas.circle(at.0, at.1, 15.0, ink.fade(0.12 * state.hover + 0.10 * state.press));
        let color = ink.fade(if on { 1.0 } else { 0.55 });
        self.canvas.icon(icon, at.0, at.1, 17.0, color, color.fade(0.0), IconStyle::Line);
        if on {
            self.canvas.circle(at.0, at.1 + 13.0, 2.0, ink);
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
        touch.target(Rect::new(rect.x, rect.y, 22.0, rect.h), Action::Mute);
        self.canvas.icon(icon, rect.x + 9.0, y, 16.0, ink, ink.fade(0.2), IconStyle::Line);
        let bar = Rect::new(rect.x + 26.0, rect.y, rect.w - 26.0, rect.h);
        let state = touch.target(bar, Action::Volume);
        let line = Rect::new(bar.x, y - 2.0, bar.w, 4.0);
        let level = if volume.muted { 0.0 } else { volume.level };
        self.canvas.fill(line, 2.0, ink.fade(0.26));
        self.canvas.fill(Rect { w: (line.w * level).max(4.0), ..line }, 2.0, ink.fade(0.9));
        self.canvas.circle(line.x + line.w * level, y, 4.0 + 2.0 * state.hover, ink);
    }

    /// Nothing plays, and the person wants to see it anyway.
    fn idle(&self, rect: Rect) {
        let radius = 24.0f32.min(rect.h / 2.0);
        self.panel(rect, radius);
        let color = self.design.theme.color.text;
        self.text(rect, "Play a song in any app", Text::Label, color, Align::Center);
    }

    fn colors(&self) -> std::borrow::Cow<'_, Design> {
        self.mix.made_of.design(self.design, self.behind, self.area)
    }

    fn glass(&self, p: &Player, playing: &Playing, touch: &mut Touch) {
        let (design, r) = (self.colors(), self.area);
        self.panel(r, 26.0);
        let look = Look::on_panel(&design);
        let mut left = r.x + 20.0;
        if self.mix.cover {
            p.draw_cover(self.canvas, &design, &look, Rect::new(left, r.y + 20.0, 88.0, 88.0));
            left += 104.0;
        }
        let (title, by) = names(playing);
        let w = r.right() - 20.0 - left;
        self.text(Rect::new(left, r.y + 18.0, w, 24.0), title, Text::Heading, look.ink, Align::Left);
        self.text(Rect::new(left, r.y + 41.0, w, 20.0), by, Text::Body, look.ink.fade(0.8), Align::Left);
        let middle = (left + w / 2.0, r.y + 86.0);
        p.controls(self.canvas, touch, &look, playing, middle.0, middle.1, 18.0);
        let far = (w / 2.0 - 16.0).min(96.0);
        let y = middle.1;
        self.toggles(playing, touch, (middle.0 - far, y), (middle.0 + far, y), look.ink);
        let line = Rect::new(r.x + 20.0, r.y + 118.0, r.w - 40.0, 18.0);
        p.progress(self.canvas, touch, &look, playing, line, true);
        self.volume(touch, Rect::new(r.x + r.w / 2.0 - 75.0, r.bottom() - 34.0, 150.0, 20.0), look.ink);
    }

    fn capsule(&self, p: &Player, playing: &Playing, touch: &mut Touch, r: Rect, open: f32) {
        let design = self.colors();
        let radius = PILL / 2.0;
        self.panel(r, radius);
        let look = Look::on_panel(&design);
        // The row with the names stays where the pointer found it.
        let row = Rect { y: if self.upwards { r.bottom() - PILL } else { r.y }, h: PILL, ..r };
        let mut left = row.x + 9.0;
        if self.mix.cover {
            p.draw_cover(self.canvas, &design, &look, Rect::new(left, row.y + 9.0, 42.0, 42.0));
            left += 54.0;
        } else {
            left += 12.0;
        }
        let (title, by) = names(playing);
        let w = row.right() - 58.0 - left;
        self.text(Rect::new(left, row.y + 11.0, w, 20.0), title, Text::Label, look.ink, Align::Left);
        self.text(Rect::new(left, row.y + 31.0, w, 17.0), by, Text::Caption, look.ink.fade(0.8), Align::Left);
        let done = (playing.position() / playing.track.duration.max(1.0)) as f32;
        let (x, y) = (row.right() - 30.0, row.y + 30.0);
        self.canvas.ring(x, y, 17.0, 3.0, 1.0, look.ink.fade(0.2));
        self.canvas.ring(x, y, 17.0, 3.0, done, look.main);
        let state = touch.target(Rect::new(x - 18.0, y - 18.0, 36.0, 36.0), Action::PlayPause);
        self.canvas.circle(x, y, 14.0, look.ink.fade(0.12 * state.hover));
        let icon = if playing.playing { Icon::Pause } else { Icon::Play };
        self.canvas.icon(icon, x, y, 15.0, look.ink, look.ink, IconStyle::Duotone);
        if open < 0.5 {
            return;
        }
        let soft = look.fade((open - 0.5) * 2.0);
        let top = if self.upwards { r.y } else { row.bottom() };
        p.controls(self.canvas, touch, &soft, playing, r.x + r.w / 2.0, top + 32.0, 17.0);
        self.toggles(playing, touch, (r.x + 40.0, top + 32.0), (r.right() - 40.0, top + 32.0), soft.ink);
        let line = Rect::new(r.x + 26.0, top + 62.0, r.w - 52.0, 18.0);
        p.progress(self.canvas, touch, &soft, playing, line, false);
    }

    /// The cover breathes with the song and shines on the wallpaper.
    fn living(&self, p: &Player, playing: &Playing, touch: &mut Touch, over: bool) {
        let (canvas, r) = (self.canvas, self.area);
        let strong = beat(self.bands);
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.w / 2.0);
        for (index, color) in self.trio.iter().enumerate() {
            let turn = self.time * 0.4 + index as f32 * 2.1;
            let at = (cx + turn.cos() * 34.0, cy + turn.sin() * 34.0);
            canvas.clipped(Rect { h: r.w, ..r }.inset(-10.0), || {
                canvas.light(at.0, at.1, r.w * (0.42 + 0.14 * strong), color.fade(0.60));
            });
        }
        let ring = Scene {
            canvas,
            area: Rect { h: r.w, ..r },
            bands: self.bands,
            trio: self.trio,
            time: self.time,
            detail: self.detail,
            alpha: 0.9,
        };
        let sway = (self.time * 1.3).sin() * 0.012;
        let side = r.w * 0.62;
        let art = Rect::new(cx - side / 2.0, cy - side / 2.0, side, side);
        ring.motes(super::Motes::Few);
        canvas.turned(cx, cy, sway, || {
            canvas.posed(cx, cy, 1.0 + 0.05 * strong, (0.0, 0.0), || {
                canvas.halo(Color::BLACK.fade(0.5), 10.0, || {
                    if !(self.mix.cover && p.draw_whole(canvas, art, 24.0)) {
                        let ends = ((art.x, art.y), (art.right(), art.bottom()));
                        canvas.gradient(art, 24.0, &stops(self.trio, 0.0, 1.0), ends.0, ends.1);
                        canvas.icon(Icon::Music, cx, cy, 64.0, Color::WHITE, Color::WHITE, IconStyle::Line);
                    }
                });
                canvas.outline(art, 24.0, 1.5, Color::WHITE.fade(0.35));
                if over {
                    canvas.fill(art, 24.0, Color::BLACK.fade(0.52));
                }
            });
        });
        let look = Look::ON_DARK;
        if over {
            p.controls(canvas, touch, &look, playing, cx, cy, 22.0);
            let line = Rect::new(art.x + 18.0, art.bottom() - 34.0, art.w - 36.0, 18.0);
            p.progress(canvas, touch, &look, playing, line, false);
        }
        let (title, by) = names(playing);
        let names = Rect { y: r.y + r.w - 14.0, h: 44.0, ..r };
        let ink = Effect::Clear.design(self.design, self.behind, names).theme.color.text;
        let shade = if ink.luminance() > 0.5 { Color::BLACK.fade(0.8) } else { Color::WHITE.fade(0.85) };
        canvas.halo(shade, 4.0, || {
            let row = Rect::new(r.x, r.y + r.w - 14.0, r.w, 24.0);
            self.text(row, title, Text::Heading, ink, Align::Center);
            let row = Rect { y: row.y + 23.0, h: 20.0, ..row };
            self.text(row, by, Text::Body, ink.fade(0.88), Align::Center);
        });
    }

    /// Instruments in neon.
    fn console(&self, p: &Player, playing: &Playing, touch: &mut Touch) {
        let (canvas, r) = (self.canvas, self.area);
        let [main, other, third] = self.trio;
        let plate = r.inset(1.0);
        let cut = |by: f32| {
            let e = plate.inset(by);
            let path = Path::start(e.x + 22.0, e.y).to(e.right(), e.y).to(e.right(), e.bottom() - 22.0);
            Shape::Path(path.to(e.right() - 22.0, e.bottom()).to(e.x, e.bottom()).to(e.x, e.y + 22.0).close())
        };
        canvas.fill_shape(&cut(0.0), Color::rgb(7, 9, 18).fade(0.88));
        let edge = [(0.0, main), (0.5, main.fade(0.25)), (1.0, other)];
        let ends = ((r.x, r.y), (r.right(), r.bottom()));
        canvas.gradient_stroke(&cut(0.0), 1.6, &edge, ends.0, ends.1);
        canvas.stroke_shape(&cut(6.0), 0.8, main.fade(0.22));
        // A round scope with the cover inside.
        let (cx, cy) = (r.x + 84.0, r.y + 86.0);
        for i in 0..48usize {
            let strong = self.bands[(if i < 24 { i } else { 47 - i }) * 39 / 23];
            let (sin, cos) = (i as f32 / 48.0 * std::f32::consts::TAU).sin_cos();
            let (from, to) = (47.0, 50.0 + 15.0 * strong);
            let color = main.mix(other, i as f32 / 48.0);
            canvas.line((cx + cos * from, cy + sin * from), (cx + cos * to, cy + sin * to), 2.0, color);
        }
        let art = Rect::new(cx - 38.0, cy - 38.0, 76.0, 76.0);
        if !(self.mix.cover && p.draw_whole(canvas, art, 38.0)) {
            canvas.circle(cx, cy, 38.0, main.fade(0.18));
            canvas.icon(Icon::Music, cx, cy, 34.0, main, main.fade(0.2), IconStyle::Line);
        }
        let sweep = self.time * 0.8;
        canvas.turned(cx, cy, sweep, || canvas.ring(cx, cy, 42.0, 1.6, 0.18, third));
        let left = r.x + 170.0;
        let w = r.right() - 20.0 - left;
        let (title, by) = names(playing);
        let how = Lettering { font: "Bahnschrift", size: 19.0, weight: 600, narrow: false, spacing: 0.6 };
        if let Some(block) = canvas.try_make(|| self.res.letters(title, &how)) {
            canvas.clipped(Rect::new(left, r.y + 14.0, w, 28.0), || {
                canvas.block(&block, left, r.y + 14.0, main.mix(Color::WHITE, 0.55));
            });
        }
        self.text(
            Rect::new(left, r.y + 40.0, w, 18.0),
            by,
            Text::Caption,
            Color::WHITE.fade(0.82),
            Align::Left,
        );
        let scope = Rect::new(left, r.y + 64.0, w, 62.0);
        canvas.fill(scope, 4.0, main.fade(0.07));
        for i in 1..4u8 {
            let y = scope.y + scope.h * f32::from(i) / 4.0;
            canvas.line((scope.x, y), (scope.right(), y), 0.6, main.fade(0.16));
        }
        let scene = Scene {
            canvas,
            area: scope.inset(4.0),
            bands: self.bands,
            trio: self.trio,
            time: self.time,
            detail: self.detail,
            alpha: 1.0,
        };
        scene.draw(Visual::Towers);
        let look = Look { ink: main.mix(Color::WHITE, 0.5), main, on_main: Color::rgb(7, 9, 18) };
        let line = Rect::new(r.x + 24.0, r.y + 142.0, r.w - 48.0, 18.0);
        p.progress(canvas, touch, &look, playing, line, false);
        let y = r.bottom() - 32.0;
        // The volume needs the right side.
        let middle = r.x + r.w / 2.0 - 56.0;
        p.controls(canvas, touch, &look, playing, middle, y, 16.0);
        self.toggles(playing, touch, (middle - 92.0, y), (middle + 92.0, y), look.ink);
        self.volume(touch, Rect::new(r.right() - 142.0, y - 10.0, 96.0, 20.0), look.ink);
    }

    /// Wide and low, with the colours of the cover behind it.
    fn cinema(&self, p: &Player, playing: &Playing, touch: &mut Touch) {
        let (canvas, r) = (self.canvas, self.area);
        let radius = 20.0;
        let opaque = self.mix.made_of == Effect::Opaque;
        self.canvas.shadow(r, radius, Elevation::Raised, self.design.theme.color.shadow);
        if opaque || !p.backdrop(canvas, r, radius, 1.0) {
            let colors = self.trio.map(|c| c.mix(Color::BLACK, 0.74));
            let across = [(0.0, colors[0]), (0.5, colors[1]), (1.0, colors[2])];
            canvas.gradient(r, radius, &across, (r.x, 0.0), (r.right(), 0.0));
        }
        let dark = [(0.0, Color::BLACK.fade(0.34)), (1.0, Color::BLACK.fade(0.62))];
        canvas.gradient(r, radius, &dark, (0.0, r.y), (0.0, r.bottom()));
        canvas.outline(r, radius, 1.0, Color::WHITE.fade(0.16));
        let look = Look::ON_DARK;
        let mut left = r.x + 14.0;
        if self.mix.cover {
            p.draw_cover(canvas, self.design, &look, Rect::new(left, r.y + 14.0, 80.0, 80.0));
            left += 98.0;
        }
        let (title, by) = names(playing);
        let w = 210.0;
        self.text(Rect::new(left, r.y + 28.0, w, 26.0), title, Text::Heading, look.ink, Align::Left);
        self.text(Rect::new(left, r.y + 54.0, w, 20.0), by, Text::Body, look.ink.fade(0.85), Align::Left);
        let middle = r.x + r.w / 2.0 + 46.0;
        p.controls(canvas, touch, &look, playing, middle, r.y + 40.0, 19.0);
        self.toggles(playing, touch, (middle - 96.0, r.y + 40.0), (middle + 96.0, r.y + 40.0), look.ink);
        let line = Rect::new(middle - 116.0, r.y + 70.0, 232.0, 18.0);
        p.progress(canvas, touch, &look, playing, line, true);
        self.volume(touch, Rect::new(r.right() - 156.0, r.y + 44.0, 126.0, 20.0), look.ink);
    }

    fn side(&self, p: &Player, playing: &Playing, touch: &mut Touch) {
        let (design, r) = (self.colors(), self.area);
        self.panel(r, 28.0);
        let look = Look::on_panel(&design);
        let art = Rect::new(r.x + 22.0, r.y + 22.0, r.w - 44.0, r.w - 44.0);
        if self.mix.cover {
            p.draw_cover(self.canvas, &design, &look, art);
        } else {
            let ends = ((art.x, art.y), (art.right(), art.bottom()));
            self.canvas.gradient(art, 18.0, &stops(self.trio, 0.0, 1.0), ends.0, ends.1);
        }
        let (title, by) = names(playing);
        let mut y = art.bottom() + 16.0;
        self.text(Rect::new(art.x, y, art.w, 24.0), title, Text::Heading, look.ink, Align::Center);
        y += 24.0;
        self.text(Rect::new(art.x, y, art.w, 20.0), by, Text::Body, look.ink.fade(0.85), Align::Center);
        y += 28.0;
        p.progress(self.canvas, touch, &look, playing, Rect::new(art.x, y, art.w, 18.0), true);
        y += 66.0;
        p.controls(self.canvas, touch, &look, playing, r.x + r.w / 2.0, y, 23.0);
        y += 48.0;
        self.toggles(playing, touch, (art.x + 14.0, y), (art.right() - 14.0, y), look.ink);
        self.volume(touch, Rect::new(art.x + 38.0, y - 10.0, art.w - 76.0, 20.0), look.ink);
    }

    /// Two lines of text. The buttons only come under the pointer.
    fn quiet(&self, p: &Player, playing: &Playing, touch: &mut Touch, over: bool) {
        let (canvas, r) = (self.canvas, self.area);
        let design = Effect::Clear.design(self.design, self.behind, r);
        let ink = design.theme.color.text;
        let shade = if ink.luminance() > 0.5 { Color::BLACK.fade(0.8) } else { Color::WHITE.fade(0.85) };
        let look =
            Look { ink, main: ink, on_main: if ink.luminance() > 0.5 { Color::BLACK } else { Color::WHITE } };
        if over {
            // Something to aim at, and proof that it can be taken hold of.
            canvas.fill(r, 20.0, shade.fade(0.42));
        }
        let mut left = r.x + 12.0;
        if self.mix.cover {
            p.draw_cover(canvas, &design, &look, Rect::new(left, r.y + 11.0, 40.0, 40.0));
            left += 52.0;
        }
        let (title, by) = names(playing);
        let w = r.right() - 12.0 - left - if over { 120.0 } else { 0.0 };
        canvas.halo(shade, 4.0, || {
            self.text(Rect::new(left, r.y + 8.0, w, 24.0), title, Text::Heading, ink, Align::Left);
            self.text(Rect::new(left, r.y + 31.0, w, 18.0), by, Text::Caption, ink.fade(0.92), Align::Left);
        });
        let done = (playing.position() / playing.track.duration.max(1.0)).clamp(0.0, 1.0) as f32;
        canvas.fill(
            Rect::new(left, r.bottom() - 8.0, (r.right() - 12.0 - left) * done, 2.0),
            1.0,
            ink.fade(0.8),
        );
        if over {
            p.controls(canvas, touch, &look, playing, r.right() - 62.0, r.y + 29.0, 15.0);
        }
    }

    /// Everything around the lyrics when they fill the screen. Returns the room for them.
    pub fn full(&self, p: &mut Player, touch: &mut Touch) -> Rect {
        touch.targets.clear();
        p.take_cover(self.canvas, self.playing);
        let (canvas, r) = (self.canvas, self.area);
        let colors = self.trio.map(|c| c.mix(Color::BLACK, 0.80));
        let across = [(0.0, colors[0]), (0.5, colors[1]), (1.0, colors[2])];
        canvas.gradient(r, 0.0, &across, (r.x, r.y), (r.right(), r.bottom()));
        if self.mix.cover {
            p.backdrop(canvas, r, 0.0, 0.55);
        }
        let drift = (self.time * 0.11).sin();
        canvas.clipped(r, || {
            let far = r.h * 0.72;
            canvas.light(r.x + r.w * (0.22 + 0.06 * drift), r.y + r.h * 0.2, far, self.trio[0].fade(0.26));
            canvas.light(r.x + r.w * (0.80 - 0.06 * drift), r.y + r.h * 0.8, far, self.trio[1].fade(0.22));
        });
        canvas.fill(r, 0.0, Color::BLACK.fade(0.30));
        let look = Look::ON_DARK;
        let close = Rect::new(r.right() - 64.0, r.y + 20.0, 44.0, 44.0);
        let state = touch.target(close, Action::Choose(Choice::Music(Change::Full)));
        canvas.circle(close.x + 22.0, close.y + 22.0, 22.0, Color::WHITE.fade(0.12 + 0.14 * state.hover));
        canvas.icon(Icon::Close, close.x + 22.0, close.y + 22.0, 20.0, look.ink, look.ink, IconStyle::Line);
        let Some(playing) = self.playing else {
            self.text(r, "Play a song in any app", Text::Title, look.ink, Align::Center);
            return Rect::default();
        };
        let foot = r.bottom() - 122.0;
        let mut left = r.x + 40.0;
        if self.mix.cover {
            p.draw_cover(canvas, self.design, &look, Rect::new(left, foot + 4.0, 84.0, 84.0));
            left += 104.0;
        }
        let (title, by) = names(playing);
        let w = (r.w / 2.0 - 220.0 - (left - r.x)).max(60.0);
        self.text(Rect::new(left, foot + 16.0, w, 30.0), title, Text::Title, look.ink, Align::Left);
        self.text(Rect::new(left, foot + 48.0, w, 22.0), by, Text::Body, look.ink.fade(0.85), Align::Left);
        let middle = r.x + r.w / 2.0;
        p.controls(canvas, touch, &look, playing, middle, foot + 26.0, 25.0);
        self.toggles(playing, touch, (middle - 118.0, foot + 26.0), (middle + 118.0, foot + 26.0), look.ink);
        p.progress(canvas, touch, &look, playing, Rect::new(middle - 180.0, foot + 62.0, 360.0, 18.0), true);
        self.volume(touch, Rect::new(r.right() - 210.0, foot + 34.0, 170.0, 20.0), look.ink);
        Rect::new(r.x, r.y + 70.0, r.w, foot - r.y - 90.0)
    }
}
