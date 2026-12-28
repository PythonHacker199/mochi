//! The notch: a small shape at the top of the screen. It shows the time or the
//! song, tells when something changes, and opens into a few useful pages.

use mochi_design::Color;
use mochi_design::icons::Icon;
use mochi_design::mascot::Expression;
use mochi_design::prefs::{Design, IconStyle};
use mochi_design::shape::{Path, Shape};
use mochi_design::tokens::{Motion, Text, approach};
use mochi_paint::{Align, Canvas, Rect, Resources};
use serde::{Deserialize, Serialize};

use crate::colors::{Trio, stops};
use crate::facts::{Battery, Focus, Load, Now};
use crate::media::{Playing, Words};
use crate::mixer::{App, Volume};
use crate::pc::Pc;
use crate::player::{self, Look, Next, Player, progress_wake};
use crate::pocket::Pocket;
use crate::settings::Settings;
use crate::touch::{Action, Touch};
use crate::weather::Report;

mod tabs;
pub use tabs::Tab;
use tabs::{Board, STRIP};

/// The window, in DIPs. It is larger than the notch and lets clicks through.
pub const SIZE: (f32, f32) = (540.0, 488.0);
const FILL: Color = Color::rgb(8, 8, 11);
const LIP: (f32, f32) = (110.0, 5.0);
const CLOSED: f32 = 32.0;
/// The highest closed notch.
const TALLEST: f32 = 53.0;
const WIDTH: f32 = 456.0;
/// How far the island floats below the edge of the screen.
const DROP: f32 = 8.0;
const BARS: usize = 4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Almost nothing, while a window needs the space.
    Lip,
    #[default]
    Closed,
    Open,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Form {
    /// Hangs from the edge of the screen.
    #[default]
    Notch,
    /// Floats a little below it.
    Island,
}

impl Form {
    pub const ALL: [Self; 2] = [Self::Notch, Self::Island];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Notch => "Notch",
            Self::Island => "Floating island",
        }
    }
}

options!(
    /// What the closed notch says.
    Layout {
        /// Mochi and the time, or the song by its name.
        #[default]
        Mochi = "Mochi and the time",
        Time = "Large time",
        Sound = "Cover and sound",
        Status = "Status line",
        Dot = "Almost nothing",
    }
);

impl Layout {
    /// Of the closed notch, in DIPs.
    const fn height(self) -> f32 {
        match self {
            Self::Time => 50.0,
            Self::Dot => 14.0,
            _ => CLOSED,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Paint {
    #[default]
    Black,
    /// A gradient that is almost black.
    Deep,
    /// The same, as bright as white text allows.
    Vivid,
}

impl Paint {
    pub const ALL: [Self; 3] = [Self::Black, Self::Deep, Self::Vivid];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Black => "Black",
            Self::Deep => "Dark gradient",
            Self::Vivid => "Bright gradient",
        }
    }

    /// The trio, dark enough for white text. Quiet lines are see-through, so this
    /// asks for more contrast than the 4.5 that text needs.
    fn shades(self, trio: Trio) -> Trio {
        let contrast = if self == Self::Vivid { 7.0 } else { 13.0 };
        trio.map(|color| {
            (0..=50)
                .map(|step| color.mix(FILL, step as f32 / 50.0))
                .find(|shade| Color::WHITE.contrast(*shade) >= contrast)
                .unwrap_or(FILL)
        })
    }
}

/// Something that has just changed, shown for a moment.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Notice {
    Volume(Volume),
    Plugged(u8),
    Unplugged(u8),
    Low(u8),
    Copied,
}

impl Notice {
    const fn icon(self) -> Icon {
        match self {
            Self::Volume(volume) if volume.muted => Icon::Quiet,
            Self::Volume(_) => Icon::Speaker,
            Self::Plugged(_) => Icon::Bolt,
            Self::Unplugged(_) | Self::Low(_) => Icon::Battery,
            Self::Copied => Icon::Check,
        }
    }

    fn text(self) -> String {
        match self {
            Self::Volume(volume) if volume.muted => "Off".to_owned(),
            Self::Volume(volume) => format!("{:.0}%", volume.level * 100.0),
            Self::Plugged(percent) => format!("Charging · {percent}%"),
            Self::Unplugged(percent) => format!("On battery · {percent}%"),
            Self::Low(percent) => format!("Battery low · {percent}%"),
            Self::Copied => "Copied".to_owned(),
        }
    }
}

pub struct View<'a> {
    pub settings: &'a Settings,
    pub now: &'a Now,
    pub battery: Option<Battery>,
    pub focus: &'a Focus,
    /// The song, or the line that is being sung.
    pub song: Option<&'a str>,
    pub playing: Option<&'a Playing>,
    pub words: &'a Words,
    pub loudness: f32,
    pub elapsed: f32,
    pub notice: Option<Notice>,
    pub volume: Option<Volume>,
    pub apps: &'a [App],
    pub pocket: &'a Pocket,
    pub load: Load,
    pub pc: &'a Pc,
    pub weather: &'a Report,
}

/// A value that swings to its goal like something on a soft spring.
#[derive(Clone, Copy, Default)]
struct Spring {
    at: f32,
    speed: f32,
}

impl Spring {
    /// Returns true while it moves. A `duration` of 0 jumps to the goal.
    fn step(&mut self, goal: f32, elapsed_ms: f32, duration_ms: f32) -> bool {
        if duration_ms <= 0.0 {
            *self = Self { at: goal, speed: 0.0 };
            return false;
        }
        let pull = 5600.0 / duration_ms;
        // It may swing over when it grows, but must not become too small for its text.
        let calm = if goal >= self.at || self.speed > 0.0 { 0.74 } else { 1.0 };
        let mut left = (elapsed_ms / 1000.0).min(0.05);
        // Small steps stay stable at any frame rate.
        while left > 0.0 {
            let step = left.min(0.004);
            self.speed += (pull * pull * (goal - self.at) - 2.0 * calm * pull * self.speed) * step;
            self.at += self.speed * step;
            left -= step;
        }
        let moving = (self.at - goal).abs() > 0.3 || self.speed.abs() > 8.0;
        if !moving {
            *self = Self { at: goal, speed: 0.0 };
        }
        moving
    }
}

#[derive(Default)]
pub struct Notch {
    pub mode: Mode,
    pub tab: Tab,
    w: Spring,
    h: Spring,
    top: Spring,
    /// 0 is closed, 1 is open.
    open: f32,
    bars: [f32; BARS],
    pub player: Player,
}

impl Notch {
    /// Width, height, and the distance from the edge of the screen.
    fn goal(&self, canvas: &Canvas, view: &View, touch: &Touch) -> (f32, f32, f32) {
        let drop = if view.settings.notch_form == Form::Island { DROP } else { 0.0 };
        if self.mode != Mode::Open
            && let Some(notice) = view.notice
        {
            let w = match notice {
                Notice::Volume(_) => 264.0,
                _ => canvas.measure(&notice.text(), Text::Label).ceil() + 64.0,
            };
            return (w, CLOSED, drop);
        }
        match self.mode {
            Mode::Lip => (LIP.0, LIP.1, drop.min(2.0)),
            Mode::Closed => {
                let layout = view.settings.notch_layout;
                let w = match layout {
                    Layout::Mochi => {
                        let text = view.song.map(|song| canvas.measure(song, Text::Label) + 92.0);
                        text.map_or(196.0, |w| w.ceil().clamp(220.0, 420.0))
                    }
                    Layout::Time => canvas.measure(&view.now.time, Text::Display).ceil() + 44.0,
                    Layout::Sound if view.playing.is_some() => 148.0,
                    Layout::Sound => 108.0,
                    Layout::Status => {
                        let words = status(view);
                        let wide = words.iter().map(|text| canvas.measure(text, Text::Label).ceil() + 25.0);
                        wide.sum::<f32>() + 11.0
                    }
                    Layout::Dot => 76.0,
                };
                // It leans towards the pointer, so it is clear that it can be used.
                let near = f32::from(u8::from(touch.pointer.is_some()));
                (w + 12.0 * near, layout.height() + 3.0 * near, drop)
            }
            Mode::Open => (WIDTH, STRIP + self.tab.height(view), drop),
        }
    }

    /// Where the notch is now, in DIPs inside its window.
    pub fn rect(&self) -> Rect {
        Rect::new((SIZE.0 - self.w.at) / 2.0, self.top.at, self.w.at, self.h.at)
    }

    /// How high its window has to be now, in DIPs. Small when closed, because every
    /// pixel of a window costs memory, also the empty ones.
    pub fn room(&self) -> f32 {
        let closed = DROP + TALLEST + 15.0;
        if self.mode == Mode::Open || self.rect().bottom() + 10.0 > closed { SIZE.1 } else { closed }
    }

    /// Already at the end of every movement, for pictures.
    pub fn settled(mode: Mode, tab: Tab) -> Self {
        Self { mode, tab, open: f32::from(u8::from(mode == Mode::Open)), ..Self::default() }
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
        self.player.take_cover(canvas, view.playing);
        let goal = self.goal(canvas, view, touch);
        let settle = design.duration(Motion::Settle);
        let duration = if self.w.at == 0.0 { 0.0 } else { settle };
        let mut moving = self.w.step(goal.0, view.elapsed, duration);
        moving |= self.h.step(goal.1, view.elapsed, duration);
        moving |= self.top.step(goal.2, view.elapsed, duration);
        let open = f32::from(u8::from(self.mode == Mode::Open));
        self.open = approach(self.open, open, view.elapsed, settle);
        if (self.open - open).abs() < 0.01 {
            self.open = open;
        }
        moving |= self.open != open;

        let rect = self.rect();
        let trio = view.settings.notch_colors.trio(design, self.player.colors());
        self.body(canvas, view, rect, trio);
        // On a gradient, its own colours would not be seen.
        let marks = if view.settings.notch_paint == Paint::Black { trio } else { [Color::WHITE; 3] };
        if self.mode != Mode::Open {
            touch.target(Rect { y: 0.0, h: rect.bottom(), ..rect }, Action::OpenNotch);
        }
        let mut next = if moving { Next::Frame } else { Next::Never };
        // The small content is gone before the large content appears.
        // A notice always has the same height, whatever the layout is.
        let told = view.notice.is_some() && self.mode != Mode::Open;
        let high = if told { CLOSED } else { view.settings.notch_layout.height() };
        let small = (1.0 - self.open * 2.5) * ((rect.h - LIP.1) / (high - LIP.1)).clamp(0.0, 1.0);
        if small > 0.02 {
            canvas.clipped(rect, || match view.notice.filter(|_| self.mode != Mode::Open) {
                Some(notice) => tell(canvas, rect, notice, small, marks),
                None => self.closed(canvas, design, view, rect, small, marks),
            });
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
            let board = Board { canvas, res, design, view, rect, ink: Color::WHITE.fade(large), marks };
            canvas.clipped(rect, || {
                let more = match (self.tab, view.playing) {
                    (Tab::Home, Some(playing)) => self.music(&board, playing, &mut inner, large),
                    (tab, _) => board.page(tab, &mut inner),
                };
                board.strip(self.tab, &mut inner);
                next = next.sooner(more);
            });
            if self.mode == Mode::Open {
                touch.targets.append(&mut inner.targets);
            }
        }
        next
    }

    /// The shape itself, with its colours and the light around it.
    fn body(&self, canvas: &Canvas, view: &View, rect: Rect, trio: Trio) {
        let settings = view.settings;
        let shape = match settings.notch_form {
            Form::Notch => outline(rect),
            Form::Island => {
                let r = (rect.h / 2.0).min(26.0);
                Shape::RoundRect { x: rect.x, y: rect.y, w: rect.w, h: rect.h, r }
            }
        };
        let from = (rect.x, rect.y);
        if settings.notch_glow && rect.h > LIP.1 + 1.0 {
            // The colours run along the edge with the song, and rest without one.
            let turn = view.playing.map_or(0.0, |p| (p.position() * 0.07).fract() as f32);
            let strength = if view.playing.is_some_and(|p| p.playing) { 1.0 } else { 0.55 };
            // Only the outer half of each line is seen, like light that fades.
            for (width, alpha) in [(9.0, 0.12), (5.0, 0.20), (2.6, 0.95)] {
                let colors = stops(trio, turn, alpha * strength);
                canvas.gradient_stroke(&shape, width, &colors, from, (rect.right(), rect.y));
            }
        }
        if settings.notch_paint == Paint::Black {
            canvas.fill_shape(&shape, FILL);
        } else {
            let [a, b, c] = settings.notch_paint.shades(trio);
            let colors = [(0.0, a), (0.5, b), (1.0, c)];
            canvas.gradient_shape(&shape, &colors, from, (rect.right(), rect.bottom()));
        }
    }

    fn closed(&mut self, canvas: &Canvas, design: &Design, view: &View, rect: Rect, alpha: f32, marks: Trio) {
        let look = Look::ON_DARK.fade(alpha);
        // Anchored to the bottom, so the content slides in with the notch.
        let layout = view.settings.notch_layout;
        let middle = rect.bottom() - layout.height() / 2.0 - 1.0;
        let part = view.playing.filter(|p| p.track.duration > 0.0);
        let part = part.map(|p| (p.position() / p.track.duration).clamp(0.0, 1.0) as f32);
        match layout {
            Layout::Mochi => {}
            Layout::Time => {
                let text = Rect::new(rect.x, middle - 21.0, rect.w, 42.0);
                canvas.text(text, &view.now.time, Text::Display, look.ink, Align::Center);
                if let Some(part) = part {
                    let line = Rect::new(rect.x + 22.0, rect.bottom() - 4.0, (rect.w - 44.0) * part, 1.5);
                    canvas.fill(line, 0.0, marks[0].fade(alpha));
                }
                return;
            }
            Layout::Sound => {
                if view.playing.is_some() {
                    let cover = Rect::new(rect.x + 10.0, middle - 11.0, 22.0, 22.0);
                    self.player.draw_cover(canvas, design, &look, cover);
                    self.equaliser(canvas, design, view, (rect.right() - 34.0, middle), alpha, marks);
                } else {
                    let text = Rect::new(rect.x, middle - 10.0, rect.w, 20.0);
                    let words = if view.focus.running() { view.focus.text() } else { view.now.time.clone() };
                    canvas.text(text, &words, Text::Label, look.ink, Align::Center);
                }
                return;
            }
            Layout::Status => {
                let mut x = rect.x + 18.0;
                for (index, text) in status(view).iter().enumerate() {
                    if index > 0 {
                        canvas.fill(Rect::new(x - 13.0, middle - 6.0, 1.0, 12.0), 0.0, look.ink.fade(0.35));
                    }
                    let w = canvas.measure(text, Text::Label).ceil();
                    let place = Rect::new(x, middle - 10.0, w + 2.0, 20.0);
                    canvas.text(place, text, Text::Label, look.ink, Align::Left);
                    x += w + 25.0;
                }
                return;
            }
            Layout::Dot => {
                // One line: how far the song or the focus time is, or only that MOCHI is there.
                let running = view.focus.running().then(|| 1.0 - view.focus.left() / view.focus.length());
                let line = Rect::new(rect.x + 18.0, middle - 1.5, rect.w - 36.0, 3.0);
                canvas.fill(line, 1.5, look.ink.fade(0.35));
                if let Some(part) = running.or(part) {
                    canvas.fill(Rect { w: line.w * part, ..line }, 1.5, marks[0].fade(alpha));
                }
                return;
            }
        }
        if let Some(song) = view.song {
            let cover = Rect::new(rect.x + 10.0, middle - 11.0, 22.0, 22.0);
            self.player.draw_cover(canvas, design, &look, cover);
            let text = Rect::new(rect.x + 42.0, middle - 10.0, rect.w - 88.0, 20.0);
            canvas.text(text, song, Text::Label, look.ink, Align::Center);
            self.equaliser(canvas, design, view, (rect.right() - 34.0, middle), alpha, marks);
            // How far the song is, as a thin line at the lower edge.
            if let Some(part) = part {
                let line = Rect::new(rect.x + 22.0, rect.bottom() - 2.5, (rect.w - 44.0) * part, 1.5);
                canvas.fill(line, 0.0, marks[0].fade(alpha));
            }
            return;
        }
        if alpha > 0.5 {
            let face = if view.focus.running() { Expression::Delighted } else { Expression::Calm };
            canvas.mascot(rect.x + 12.0, middle - 11.0, 25.0, face, 0.0, &design.theme.mascot);
        }
        let text = Rect::new(rect.x + 44.0, middle - 10.0, rect.w - 58.0, 20.0);
        if view.focus.running() {
            canvas.text(text, "Focus", Text::Caption, look.ink.fade(0.75), Align::Left);
            canvas.text(text, &view.focus.text(), Text::Label, look.ink, Align::Right);
            return;
        }
        canvas.text(text, &view.now.time, Text::Label, look.ink, Align::Right);
        // A number for what is kept here, so it is not forgotten.
        let kept = view.pocket.files.len();
        if kept > 0 {
            let x = rect.x + 54.0;
            canvas.circle(x, middle, 8.0, marks[0].fade(alpha));
            let place = Rect::new(x - 10.0, middle - 10.0, 20.0, 20.0);
            canvas.text(place, &kept.to_string(), Text::Caption, FILL.fade(alpha), Align::Center);
        }
    }

    /// Bars that follow how loud the music really is.
    fn equaliser(
        &mut self,
        canvas: &Canvas,
        design: &Design,
        view: &View,
        (x, middle): (f32, f32),
        alpha: f32,
        marks: Trio,
    ) {
        let playing = view.playing.is_some_and(|p| p.playing);
        let time = view.playing.map_or(0.0, |p| p.position() as f32);
        for (index, bar) in self.bars.iter_mut().enumerate() {
            let place = index as f32;
            let sway = 0.62 + 0.38 * (time * (5.1 + place * 1.7) + place * 2.1).sin();
            let goal = if playing { (view.loudness.sqrt() * sway).clamp(0.0, 1.0) } else { 0.0 };
            *bar = if design.animation == 0.0 { 0.4 } else { *bar + (goal - *bar) * 0.55 };
            let height = 4.0 + 13.0 * *bar;
            let color = marks[0].mix(marks[1], place / 3.0).fade(alpha);
            canvas.fill(Rect::new(x + place * 5.5, middle - height / 2.0, 3.0, height), 1.5, color);
        }
    }

    fn music(&mut self, board: &Board, playing: &Playing, touch: &mut Touch, alpha: f32) -> Next {
        let Board { canvas, res, design, view, rect, .. } = *board;
        let look = Look::ON_DARK.fade(alpha);
        let tall = view.settings.notch_tall;
        let top = rect.y + STRIP;
        // The person chose either the cover or colours of their own as a background.
        if view.settings.notch_paint == Paint::Black {
            let field = rect.inset(6.0);
            // A notch has no upper edge, so its background has none either.
            let hidden = if view.settings.notch_form == Form::Notch { 30.0 } else { 0.0 };
            let field = Rect { y: field.y - hidden, h: field.h + hidden, ..field };
            self.player.backdrop(canvas, field, 20.0, alpha * 0.85);
        }
        let (left, right) = (rect.x + 22.0, rect.right() - 22.0);
        let player_view = player::View {
            playing,
            words: view.words,
            style: view.settings.style(),
            list: tall,
            elapsed: view.elapsed,
        };
        self.player.draw_cover(canvas, design, &look, Rect::new(left, top + 8.0, 52.0, 52.0));

        // A round button for the list, and left of it the lyrics style.
        let middle = top + 34.0;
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
            let icon = if tall { Icon::Minus } else { Icon::Plus };
            canvas.icon(icon, right - 15.0, middle, 14.0, ink, ink.fade(0.0), IconStyle::Duotone);
            self.player.style_button(canvas, design, &player_view, touch, &look, right - 38.0, middle);
            end = right - 48.0 - canvas.measure(player_view.style.name(), Text::Label).ceil() - 42.0;
        }
        let title = Rect::new(left + 64.0, middle - 22.0, end - left - 64.0, 22.0);
        canvas.text(title, &playing.track.title, Text::Heading, look.ink, Align::Left);
        let artist = Rect { y: middle + 1.0, h: 20.0, ..title };
        canvas.text(artist, &playing.track.artist, Text::Body, look.ink.fade(0.85), Align::Left);

        let first = top + 68.0;
        let words = Rect::new(left + 4.0, first, right - left - 8.0, rect.bottom() - first - 86.0);
        let sizes: &[f32] = if tall { &[34.0, 30.0, 26.0, 22.0] } else { &[25.0, 22.0, 19.0, 17.0] };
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

/// The parts of the status line. Only what this PC really knows.
fn status(view: &View) -> Vec<String> {
    let mut all = vec![view.now.time.clone()];
    if view.focus.running() {
        all.push(format!("Focus {}", view.focus.text()));
    }
    if let Some(battery) = view.battery {
        all.push(format!("{}%{}", battery.percent, if battery.charging { " charging" } else { "" }));
    }
    if let Report::Found(sky) = view.weather {
        all.push(format!("{:.0}°", sky.now));
    }
    if let Some(volume) = view.volume {
        all.push(if volume.muted { "Muted".to_owned() } else { format!("Vol {:.0}", volume.level * 100.0) });
    }
    all
}

/// Shows a notice in the closed notch.
fn tell(canvas: &Canvas, rect: Rect, notice: Notice, alpha: f32, marks: Trio) {
    let ink = Color::WHITE.fade(alpha);
    let middle = rect.bottom() - CLOSED / 2.0 - 1.0;
    canvas.icon(notice.icon(), rect.x + 22.0, middle, 18.0, ink, marks[0].fade(alpha), IconStyle::Duotone);
    let text = Rect::new(rect.x + 40.0, middle - 10.0, rect.w - 56.0, 20.0);
    let Notice::Volume(volume) = notice else {
        return canvas.text(text, &notice.text(), Text::Label, ink, Align::Left);
    };
    canvas.text(text, &notice.text(), Text::Label, ink, Align::Right);
    let bar = Rect::new(rect.x + 42.0, middle - 3.0, rect.w - 106.0, 6.0);
    canvas.fill(bar, 0.0, ink.fade(0.22));
    if !volume.muted && volume.level > 0.0 {
        let full = Rect { w: (bar.w * volume.level).max(2.0), ..bar };
        canvas.fill(full, 0.0, marks[0].fade(alpha));
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colors::Gradient;
    use mochi_design::Preferences;

    #[test]
    fn the_spring_arrives_at_any_frame_rate_and_stays_in_its_window() {
        for frame in [4.0, 8.0, 16.7, 33.0] {
            for (from, goal) in [(32.0, 446.0), (446.0, 32.0)] {
                let mut spring = Spring { at: from, speed: 0.0 };
                let (mut clock, mut most, mut least) = (0.0, from, from);
                while spring.step(goal, frame, 320.0) {
                    clock += frame;
                    most = f32::max(most, spring.at);
                    least = f32::min(least, spring.at);
                    assert!(clock < 900.0, "{frame}: still moving at {}", spring.at);
                }
                assert_eq!(spring.at, goal);
                assert!(most + DROP + 5.0 <= SIZE.1 && least >= 30.0, "{frame}: {least} to {most}");
            }
        }
        let mut still = Spring { at: 1.0, speed: 3.0 };
        assert!(!still.step(9.0, 16.0, 0.0) && still.at == 9.0);
    }

    #[test]
    fn white_text_is_readable_on_every_gradient() {
        let design = Preferences::default().resolve(true);
        for gradient in Gradient::ALL {
            for paint in [Paint::Deep, Paint::Vivid] {
                let [a, b, c] = paint.shades(gradient.trio(&design, None));
                for color in [a, b, c, a.mix(b, 0.5), b.mix(c, 0.5)] {
                    assert!(Color::WHITE.contrast(color) >= 6.0, "{gradient:?} {paint:?}");
                }
            }
        }
    }
}
