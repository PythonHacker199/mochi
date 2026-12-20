//! The notch: a small black shape at the top of the screen. It shows the time
//! or the song, and opens into a player with lyrics.

use mochi_design::Color;
use mochi_design::icons::Icon;
use mochi_design::mascot::Expression;
use mochi_design::prefs::{Design, IconStyle};
use mochi_design::shape::{Path, Shape};
use mochi_design::tokens::{Motion, Text, approach};
use mochi_paint::{Align, Canvas, Rect, Resources};

use crate::facts::{Battery, Focus, Now};
use crate::media::{Playing, Words};
use crate::player::{self, Look, Next, Player, progress_wake};
use crate::touch::{Action, Touch};

/// The window, in DIPs. It is larger than the notch and lets clicks through.
pub const SIZE: (f32, f32) = (520.0, 440.0);
const FILL: Color = Color::rgb(8, 8, 11);
const LIP: (f32, f32) = (110.0, 5.0);
const CLOSED: f32 = 32.0;
const BARS: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Almost nothing, while a window needs the space.
    Lip,
    #[default]
    Closed,
    Open,
}

pub struct View<'a> {
    pub now: &'a Now,
    pub battery: Option<Battery>,
    pub focus: &'a Focus,
    /// The song, or the line that is being sung.
    pub song: Option<&'a str>,
    pub playing: Option<&'a Playing>,
    pub words: &'a Words,
    pub style: mochi_music::Style,
    pub tall: bool,
    pub loudness: f32,
    pub elapsed: f32,
}

#[derive(Default)]
pub struct Notch {
    pub mode: Mode,
    size: (f32, f32),
    /// 0 is closed, 1 is open.
    open: f32,
    bars: [f32; BARS],
    pub player: Player,
}

impl Notch {
    fn goal(&self, canvas: &Canvas, view: &View) -> (f32, f32) {
        match self.mode {
            Mode::Lip => LIP,
            Mode::Closed => {
                let text = view.song.map(|song| canvas.measure(song, Text::Label) + 92.0);
                (text.map_or(196.0, |w| w.ceil().clamp(220.0, 420.0)), CLOSED)
            }
            Mode::Open => match view.playing {
                Some(_) => (456.0, if view.tall { 420.0 } else { 252.0 }),
                None => (380.0, 124.0),
            },
        }
    }

    /// Where the notch is now, in DIPs inside its window.
    pub fn rect(&self) -> Rect {
        Rect::new((SIZE.0 - self.size.0) / 2.0, 0.0, self.size.0, self.size.1)
    }

    /// Already at the end of every movement, for pictures.
    pub fn settled(mode: Mode) -> Self {
        Self { mode, open: f32::from(u8::from(mode == Mode::Open)), ..Self::default() }
    }

    pub fn draw(
        &mut self,
        canvas: &Canvas,
        res: &Resources,
        design: &Design,
        view: &View,
        touch: &mut Touch,
    ) -> Next {
        touch.targets.clear();
        let goal = self.goal(canvas, view);
        if self.size == (0.0, 0.0) {
            self.size = goal;
        }
        let duration = design.duration(Motion::Settle);
        let step = |from: f32, to: f32| {
            let next = approach(from, to, view.elapsed, duration);
            if (next - to).abs() < 0.4 { to } else { next }
        };
        self.size = (step(self.size.0, goal.0), step(self.size.1, goal.1));
        let open = f32::from(u8::from(self.mode == Mode::Open));
        self.open = approach(self.open, open, view.elapsed, duration);
        if (self.open - open).abs() < 0.01 {
            self.open = open;
        }
        let moving = self.size != goal || self.open != open;

        let rect = self.rect();
        canvas.fill_shape(&outline(rect), FILL);
        self.player.take_cover(canvas, view.playing);
        if self.mode != Mode::Open {
            touch.target(rect, Action::OpenNotch);
        }
        let mut next = if moving { Next::Frame } else { Next::Never };
        // The small content is gone before the large content appears.
        let small = (1.0 - self.open * 2.5) * ((rect.h - LIP.1) / (CLOSED - LIP.1)).clamp(0.0, 1.0);
        if small > 0.02 {
            canvas.clipped(rect, || self.closed(canvas, design, view, rect, small));
            if view.playing.is_some_and(|p| p.playing) && design.animation > 0.0 && self.mode == Mode::Closed
            {
                next = next.sooner(Next::After(0.08));
            }
        }
        if self.mode == Mode::Closed && view.song.is_none() && view.focus.running() {
            next = next.sooner(Next::After(view.focus.left().fract().max(0.02)));
        }
        let large = (self.open * 2.0 - 1.0).clamp(0.0, 1.0);
        if large > 0.02 {
            let mut inner = Touch { pointer: touch.pointer, pressed: touch.pressed, ..Default::default() };
            canvas.clipped(rect, || {
                let more = match view.playing {
                    Some(playing) => self.music(canvas, res, design, view, playing, &mut inner, rect, large),
                    None => quiet(canvas, design, view, rect, large),
                };
                next = next.sooner(more);
            });
            if self.mode == Mode::Open {
                touch.targets.append(&mut inner.targets);
            }
        }
        next
    }

    fn closed(&mut self, canvas: &Canvas, design: &Design, view: &View, rect: Rect, alpha: f32) {
        let look = Look::ON_DARK.fade(alpha);
        // Anchored to the bottom, so the content slides in with the notch.
        let middle = rect.bottom() - CLOSED / 2.0 - 1.0;
        if let Some(song) = view.song {
            self.player.draw_cover(
                canvas,
                design,
                &look,
                Rect::new(rect.x + 10.0, middle - 11.0, 22.0, 22.0),
            );
            let text = Rect::new(rect.x + 42.0, middle - 10.0, rect.w - 88.0, 20.0);
            canvas.text(text, song, Text::Label, look.ink, Align::Center);
            self.equaliser(canvas, design, view, rect.right() - 34.0, middle, alpha);
            return;
        }
        if alpha > 0.5 {
            let face = if view.focus.running() { Expression::Delighted } else { Expression::Calm };
            canvas.mascot(rect.x + 12.0, middle - 11.0, 25.0, face, 0.0, &design.theme.mascot);
        }
        let text = Rect::new(rect.x + 44.0, middle - 10.0, rect.w - 58.0, 20.0);
        let (time, align) = if view.focus.running() {
            canvas.text(text, "Focus", Text::Caption, look.ink.fade(0.75), Align::Left);
            (view.focus.text(), Align::Right)
        } else {
            (view.now.time.clone(), Align::Right)
        };
        canvas.text(text, &time, Text::Label, look.ink, align);
    }

    /// Bars that follow how loud the music really is.
    fn equaliser(&mut self, canvas: &Canvas, design: &Design, view: &View, x: f32, middle: f32, alpha: f32) {
        let playing = view.playing.is_some_and(|p| p.playing);
        let time = view.playing.map_or(0.0, |p| p.position() as f32);
        for (index, bar) in self.bars.iter_mut().enumerate() {
            let place = index as f32;
            let sway = 0.62 + 0.38 * (time * (5.1 + place * 1.7) + place * 2.1).sin();
            let goal = if playing { (view.loudness.sqrt() * sway).clamp(0.0, 1.0) } else { 0.0 };
            *bar = if design.animation == 0.0 { 0.4 } else { *bar + (goal - *bar) * 0.55 };
            let height = 4.0 + 13.0 * *bar;
            let color = design.theme.color.accent.mix(design.theme.color.companion, place / 3.0);
            // Soft colours stay visible on black.
            let color = color.readable_on(&[FILL], 4.5).fade(alpha);
            canvas.fill(Rect::new(x + place * 5.5, middle - height / 2.0, 3.0, height), 1.5, color);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn music(
        &mut self,
        canvas: &Canvas,
        res: &Resources,
        design: &Design,
        view: &View,
        playing: &Playing,
        touch: &mut Touch,
        rect: Rect,
        alpha: f32,
    ) -> Next {
        let look = Look::ON_DARK.fade(alpha);
        self.player.backdrop(canvas, rect.inset(6.0), 20.0, alpha * 0.85);
        let (left, right) = (rect.x + 22.0, rect.right() - 22.0);
        let player_view = player::View {
            playing,
            words: view.words,
            style: view.style,
            list: view.tall,
            elapsed: view.elapsed,
        };
        self.player.draw_cover(canvas, design, &look, Rect::new(left, 18.0, 52.0, 52.0));

        // A round button for the list, and left of it the lyrics style.
        let middle = 44.0;
        let mut end = right;
        if matches!(view.words, Words::Found(_)) {
            let state = touch.target(Rect::new(right - 30.0, middle - 15.0, 30.0, 30.0), Action::Taller);
            let ink = look.ink;
            canvas.circle(
                right - 15.0,
                middle,
                14.0,
                ink.fade(0.10 + 0.08 * state.hover + 0.06 * state.press),
            );
            let icon = if view.tall { Icon::Minus } else { Icon::Plus };
            canvas.icon(icon, right - 15.0, middle, 14.0, ink, ink.fade(0.0), IconStyle::Duotone);
            self.player.style_button(canvas, design, &player_view, touch, &look, right - 38.0, middle);
            end = right - 48.0 - canvas.measure(view.style.name(), Text::Label).ceil() - 42.0;
        }
        let title = Rect::new(left + 64.0, middle - 22.0, end - left - 64.0, 22.0);
        canvas.text(title, &playing.track.title, Text::Heading, look.ink, Align::Left);
        let artist = Rect { y: middle + 1.0, h: 20.0, ..title };
        canvas.text(artist, &playing.track.artist, Text::Body, look.ink.fade(0.85), Align::Left);

        let words = Rect::new(left + 4.0, 80.0, right - left - 8.0, rect.bottom() - 80.0 - 86.0);
        let sizes: &[f32] = if view.tall { &[34.0, 30.0, 26.0, 22.0] } else { &[25.0, 22.0, 19.0, 17.0] };
        let next = self.player.lyrics(canvas, res, design, &player_view, touch, &look, words, sizes);

        let line = Rect::new(left, rect.bottom() - 82.0, right - left, 18.0);
        self.player.progress(canvas, touch, &look, playing, line, true);
        self.player.controls(
            canvas,
            touch,
            &look,
            playing,
            rect.x + rect.w / 2.0,
            rect.bottom() - 34.0,
            19.0,
        );
        next.sooner(progress_wake(playing))
    }
}

/// Open, but no music.
fn quiet(canvas: &Canvas, design: &Design, view: &View, rect: Rect, alpha: f32) -> Next {
    let ink = Color::WHITE.fade(alpha);
    let (left, right) = (rect.x + 24.0, rect.right() - 24.0);
    canvas.text(Rect::new(left, 18.0, 220.0, 42.0), &view.now.time, Text::Display, ink, Align::Left);
    canvas.text(Rect::new(left, 60.0, 240.0, 20.0), &view.now.date, Text::Body, ink.fade(0.85), Align::Left);
    let note = if view.focus.done() {
        "Focus finished. Nice work!".to_owned()
    } else if view.focus.started() {
        format!("Focus · {} left", view.focus.text())
    } else {
        "Play something and it shows up here".to_owned()
    };
    canvas.text(Rect::new(left, 86.0, 300.0, 20.0), &note, Text::Caption, ink.fade(0.7), Align::Left);
    if alpha > 0.5 {
        canvas.mascot(right - 74.0, 16.0, 74.0, Expression::Delighted, 0.0, &design.theme.mascot);
    }
    if let Some(battery) = view.battery {
        let text = format!("{}%{}", battery.percent, if battery.charging { " charging" } else { "" });
        canvas.text(
            Rect::new(right - 120.0, 86.0, 120.0, 20.0),
            &text,
            Text::Caption,
            ink.fade(0.85),
            Align::Right,
        );
    }
    if view.focus.running() { Next::After(1.0) } else { Next::Never }
}

/// Hangs from the top edge: the upper corners curve outwards.
fn outline(rect: Rect) -> Shape {
    const K: f32 = 0.552_3;
    let low = (rect.h * 0.5).min(24.0);
    let high = (rect.h * 0.35).min(12.0);
    let (l, r, b) = (rect.x, rect.right(), rect.bottom());
    let path = Path::start(l - high, 0.0)
        .curve((l - high * (1.0 - K), 0.0), (l, high * (1.0 - K)), (l, high))
        .to(l, b - low)
        .curve((l, b - low * (1.0 - K)), (l + low * (1.0 - K), b), (l + low, b))
        .to(r - low, b)
        .curve((r - low * (1.0 - K), b), (r, b - low * (1.0 - K)), (r, b - low))
        .to(r, high)
        .curve((r, high * (1.0 - K)), (r + high * (1.0 - K), 0.0), (r + high, 0.0))
        .close();
    Shape::Path(path)
}
