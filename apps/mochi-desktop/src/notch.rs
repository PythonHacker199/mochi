//! The notch: a small shape at the top of the screen. Closed, it shows what goes on
//! right now; under the pointer it opens into a few useful pages.

use mochi_design::Color;
use mochi_design::icons::Icon;
use mochi_design::mascot::Expression;
use mochi_design::prefs::{Design, IconStyle};
use mochi_design::shape::{Path, Shape};
use mochi_design::tokens::{Motion, Text, approach};
use mochi_paint::{Align, Canvas, Rect, Resources};
use serde::{Deserialize, Serialize};

use crate::brain::{self, Round, wish};
use crate::colors::{Trio, stops};
use crate::dock::Quick;
use crate::facts::{Battery, Focus, Load, Now, Watch};
use crate::gadgets::Gadget;
use crate::media::{Playing, Words};
use crate::mixer::{App, Volume};
use crate::pc::Pc;
use crate::player::{self, Look, Next, Player, progress_wake};
use crate::pocket::Pocket;
use crate::settings::Settings;
use crate::signs::Signs;
use crate::touch::{Action, Touch};
use crate::weather::Report;

mod home;
mod live;
mod tabs;
pub use home::APPS;
use tabs::{Board, STRIP};
pub use tabs::{CLIPS, TASKS};
pub use tabs::{Field, Pages, Part, Tab};

/// The window, in DIPs. It is larger than the notch and lets clicks through.
pub const SIZE: (f32, f32) = (648.0, 496.0);
const FILL: Color = Color::rgb(8, 8, 11);
const LIP: (f32, f32) = (110.0, 5.0);
const CLOSED: f32 = 32.0;
/// The highest closed notch.
const TALLEST: f32 = 53.0;
const WIDTH: f32 = 584.0;
/// How far the island floats below the edge of the screen.
const DROP: f32 = 8.0;
const BARS: usize = 4;
/// Of the tiles in it.
const RADIUS: f32 = 14.0;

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
        /// Whatever goes on: the song, a timer, who listens, and otherwise the time.
        #[default]
        Mochi = "What goes on",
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
    /// Black glass with a soft light in it.
    #[default]
    Glass,
    Black,
    /// A gradient that is almost black.
    Deep,
    /// The same, as bright as white text allows.
    Vivid,
}

impl Paint {
    pub const ALL: [Self; 4] = [Self::Glass, Self::Black, Self::Deep, Self::Vivid];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Glass => "Dark glass",
            Self::Black => "Black",
            Self::Deep => "Dark gradient",
            Self::Vivid => "Bright gradient",
        }
    }

    /// Whether a gradient covers all of it. Its own colours would not be seen on it.
    const fn is_gradient(self) -> bool {
        matches!(self, Self::Deep | Self::Vivid)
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
#[derive(Clone, Debug, PartialEq)]
pub enum Notice {
    Volume(Volume),
    Plugged(u8),
    Unplugged(u8),
    Low(u8),
    Copied,
    /// A Bluetooth device has come.
    Arrived(Gadget),
    /// A picture of the screen is in its folder.
    Captured,
    /// Something did not work.
    Sorry(&'static str),
}

impl Notice {
    const fn icon(&self) -> Icon {
        match self {
            Self::Volume(volume) if volume.muted => Icon::Quiet,
            Self::Volume(_) => Icon::Speaker,
            Self::Plugged(_) => Icon::Bolt,
            Self::Unplugged(_) | Self::Low(_) => Icon::Battery,
            Self::Copied => Icon::Check,
            Self::Arrived(_) => Icon::Headphones,
            Self::Captured => Icon::Camera,
            Self::Sorry(_) => Icon::Close,
        }
    }

    fn text(&self) -> String {
        match self {
            Self::Volume(volume) if volume.muted => "Off".to_owned(),
            Self::Volume(volume) => format!("{:.0}%", volume.level * 100.0),
            Self::Plugged(percent) => format!("Charging · {percent}%"),
            Self::Unplugged(percent) => format!("On battery · {percent}%"),
            Self::Low(percent) => format!("Battery low · {percent}%"),
            Self::Copied => "Copied".to_owned(),
            Self::Arrived(Gadget { name, percent: Some(percent) }) => format!("{name} · {percent}%"),
            Self::Arrived(gadget) => format!("{} connected", gadget.name),
            Self::Captured => "Screenshot saved and copied".to_owned(),
            Self::Sorry(text) => (*text).to_owned(),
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
    pub notice: Option<&'a Notice>,
    pub volume: Option<Volume>,
    pub apps: &'a [App],
    pub pocket: &'a Pocket,
    pub load: Load,
    pub pc: &'a Pc,
    pub weather: &'a Report,
    pub extra: Extra<'a>,
}

/// What not every picture of the notch has to show.
#[derive(Clone, Copy, Default)]
pub struct Extra<'a> {
    pub gadgets: &'a [Gadget],
    pub signs: Option<&'a Signs>,
    pub round: Round,
    pub watch: Watch,
    /// The apps of the dock.
    pub quick: Option<&'a Quick>,
    /// Whether the microphone is off, if there is one.
    pub silent: Option<bool>,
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
    pub pages: Pages,
    /// Somebody pinned it, so it stays open.
    pub held: bool,
    /// How far each sign of a page has grown, and how far the page has come in.
    grow: [f32; Tab::ALL.len()],
    turn: f32,
    last: Tab,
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
                _ => (canvas.measure(&notice.text(), Text::Label).ceil() + 64.0).min(440.0),
            };
            return (w, CLOSED, drop);
        }
        match self.mode {
            Mode::Lip => (LIP.0, LIP.1, drop.min(2.0)),
            Mode::Closed => {
                let layout = view.settings.notch_layout;
                let w = match layout {
                    Layout::Mochi => live::width(canvas, view),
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
            Mode::Open => (WIDTH, STRIP + self.tab.height(view, &self.pages), drop),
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
        let mut grow = [0.0; Tab::ALL.len()];
        grow[tab.place()] = 1.0;
        let open = f32::from(u8::from(mode == Mode::Open));
        Self { mode, tab, last: tab, open, grow, turn: 1.0, ..Self::default() }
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
        let plain = [Color::WHITE, Color::WHITE.fade(0.6), Color::WHITE];
        let marks = if view.settings.notch_paint.is_gradient() { plain } else { trio };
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
        if self.mode == Mode::Closed && view.focus.running() {
            next = next.sooner(Next::After(view.focus.left().fract().max(0.02)));
        } else if self.mode == Mode::Closed && view.extra.watch.running() {
            next = next.sooner(Next::After(1.02 - view.extra.watch.seconds().fract()));
        }
        let large = (self.open * 2.0 - 1.0).clamp(0.0, 1.0);
        if large > 0.02 {
            next = next.sooner(self.walk(design, view.elapsed));
            let mut inner = Touch { pointer: touch.pointer, pressed: touch.pressed, ..Default::default() };
            let ink = Color::WHITE.fade(large);
            let pages = std::mem::take(&mut self.pages);
            let board = Board { canvas, res, design, view, rect, ink, marks, pages: &pages, large };
            canvas.clipped(rect, || {
                board.strip(self.tab, &self.grow, self.held, &mut inner);
                // A page comes in from the side where its sign is.
                let side = if self.tab.place() < self.last.place() { -1.0 } else { 1.0 };
                let shift = side * 26.0 * (1.0 - self.turn).powi(2);
                let coming = Board { ink: ink.fade(self.turn), large: large * self.turn, ..board };
                let below = Rect { y: rect.y + STRIP - 4.0, h: rect.h - STRIP + 4.0, ..rect };
                canvas.clipped(below, || {
                    canvas.posed(0.0, 0.0, 1.0, (shift, 0.0), || {
                        let more = match (self.tab, view.playing) {
                            (Tab::Music, Some(playing)) => self.music(&coming, playing, &mut inner),
                            (Tab::Home, _) => coming.home(&self.player, &mut inner),
                            (tab, _) => coming.page(tab, &mut inner),
                        };
                        next = next.sooner(more);
                    });
                });
            });
            self.pages = pages;
            if self.mode == Mode::Open {
                touch.targets.append(&mut inner.targets);
            }
        }
        next
    }

    /// Lets the signs of the pages grow and shrink, and the page come in.
    fn walk(&mut self, design: &Design, elapsed: f32) -> Next {
        let time = design.duration(Motion::Gentle);
        let mut moving = false;
        let mut go = |at: &mut f32, goal: f32| {
            *at = if time <= 0.0 { goal } else { approach(*at, goal, elapsed, time) };
            if (*at - goal).abs() < 0.01 {
                *at = goal;
            }
            moving |= *at != goal;
        };
        for (place, grown) in self.grow.iter_mut().enumerate() {
            go(grown, f32::from(u8::from(place == self.tab.place())));
        }
        go(&mut self.turn, 1.0);
        if moving { Next::Frame } else { Next::Never }
    }

    /// Shows another page.
    pub fn turn_to(&mut self, tab: Tab) {
        if self.tab != tab {
            (self.last, self.turn) = (self.tab, 0.0);
        }
        self.tab = tab;
        self.pages.scroll = 0;
        self.pages.typing = None;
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
        } else if settings.notch_paint == Paint::Glass {
            self.glass(canvas, view, &shape, rect, trio);
        } else {
            let [a, b, c] = settings.notch_paint.shades(trio);
            let colors = [(0.0, a), (0.5, b), (1.0, c)];
            canvas.gradient_shape(&shape, &colors, from, (rect.right(), rect.bottom()));
        }
    }

    /// Black glass: the light of the colours lies low in it, and its edge catches some.
    fn glass(&self, canvas: &Canvas, view: &View, shape: &Shape, rect: Rect, [a, b, _]: Trio) {
        let (top, low) = (Color::rgb(4, 4, 7), Color::rgb(13, 14, 21));
        let (from, to) = ((rect.x, rect.y), (rect.x, rect.bottom()));
        // At the edge of the screen it is as black as the frame around it.
        canvas.gradient_shape(shape, &[(0.0, top), (0.25, top), (1.0, low.fade(0.97))], from, to);
        if rect.h <= LIP.1 + 1.0 {
            return;
        }
        // It wanders with the song and stands still without one.
        let time = view.playing.map_or(0.0, |playing| playing.position() as f32);
        let sway = |speed: f32, much: f32| (time * speed).sin() * much * rect.w;
        let strong = 0.10 + 0.16 * self.open;
        let left = (rect.x + rect.w * 0.12 + sway(0.31, 0.10), rect.bottom() + rect.h * 0.05);
        canvas.light_in(shape, left, rect.w * 0.52, a.fade(strong));
        let right = (rect.right() - rect.w * 0.10 - sway(0.23, 0.12), rect.y + rect.h * 0.55);
        canvas.light_in(shape, right, rect.w * 0.46, b.fade(strong * 0.8));
        let edge =
            [(0.0, Color::WHITE.fade(0.0)), (0.35, Color::WHITE.fade(0.05)), (1.0, Color::WHITE.fade(0.17))];
        canvas.gradient_stroke(shape, 1.0, &edge, from, to);
    }

    fn closed(&mut self, canvas: &Canvas, design: &Design, view: &View, rect: Rect, alpha: f32, marks: Trio) {
        let look = Look::ON_DARK.fade(alpha);
        // Anchored to the bottom, so the content slides in with the notch.
        let layout = view.settings.notch_layout;
        let middle = rect.bottom() - layout.height() / 2.0 - 1.0;
        let part = view.playing.filter(|p| p.track.duration > 0.0);
        let part = part.map(|p| (p.position() / p.track.duration).clamp(0.0, 1.0) as f32);
        if layout != Layout::Mochi {
            // Whoever listens or watches is shown in every layout.
            live::signs(canvas, view, (rect.right() - 7.0, middle), alpha);
        }
        match layout {
            Layout::Mochi => {
                self.live(canvas, design, view, Rect { y: middle - 16.0, h: 32.0, ..rect }, alpha, marks);
            }
            Layout::Time => {
                let text = Rect::new(rect.x, middle - 21.0, rect.w, 42.0);
                canvas.text(text, &view.now.time, Text::Display, look.ink, Align::Center);
                if let Some(part) = part {
                    let line = Rect::new(rect.x + 22.0, rect.bottom() - 4.0, (rect.w - 44.0) * part, 1.5);
                    canvas.fill(line, 0.0, marks[0].fade(alpha));
                }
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
            }
            Layout::Dot => {
                // One line: how far the song or the focus time is, or only that MOCHI is there.
                let running = view.focus.running().then(|| 1.0 - view.focus.left() / view.focus.length());
                let line = Rect::new(rect.x + 18.0, middle - 1.5, rect.w - 36.0, 3.0);
                canvas.fill(line, 1.5, look.ink.fade(0.35));
                if let Some(part) = running.or(part) {
                    canvas.fill(Rect { w: line.w * part, ..line }, 1.5, marks[0].fade(alpha));
                }
            }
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

    /// The song on the left, and what is being sung on the right.
    fn music(&mut self, board: &Board, playing: &Playing, touch: &mut Touch) -> Next {
        let Board { canvas, res, design, view, large, .. } = *board;
        let look = Look::ON_DARK.fade(large);
        let tall = view.settings.notch_tall;
        let field = board.field();
        // The person chose either the cover or colours of their own as a background.
        board.tile(field, 0.0);
        if !view.settings.notch_paint.is_gradient() {
            self.player.backdrop(canvas, field, RADIUS, large * 0.62);
            canvas.outline(field, RADIUS, 1.0, look.ink.fade(0.08));
        }
        let (left, wide) = (field.x + 14.0, 206.0);
        let player_view = player::View {
            playing,
            words: view.words,
            style: view.settings.style(),
            list: tall,
            elapsed: view.elapsed,
        };
        // With the whole list there is room for a large cover, too.
        let side = if tall { wide } else { 60.0 };
        self.player.draw_cover(canvas, design, &look, Rect::new(left, field.y + 14.0, side, side));
        let (x, y) = if tall { (left, field.y + side + 28.0) } else { (left + 72.0, field.y + 22.0) };
        let title = Rect::new(x, y, left + wide - x, 22.0);
        canvas.text(title, &playing.track.title, Text::Heading, look.ink, Align::Left);
        let artist = Rect { y: y + 22.0, h: 20.0, ..title };
        canvas.text(artist, &playing.track.artist, Text::Body, look.ink.fade(0.85), Align::Left);
        let line = Rect::new(left, field.bottom() - 90.0, wide, 18.0);
        self.player.progress(canvas, touch, &look, playing, line, true);
        let middle = left + wide / 2.0;
        self.player.controls(canvas, touch, &look, playing, middle, field.bottom() - 34.0, 19.0);

        let start = left + wide + 22.0;
        let words = Rect::new(start, field.y + 12.0, field.right() - start - 14.0, field.h - 62.0);
        let sizes: &[f32] = if tall { &[28.0, 25.0, 22.0, 19.0] } else { &[24.0, 21.0, 18.0, 16.0] };
        let next = self.player.lyrics(canvas, res, design, &player_view, touch, &look, words, sizes);
        if matches!(view.words, Words::Found(_)) {
            let (right, middle) = (field.right() - 14.0, field.bottom() - 28.0);
            let button = Rect::new(right - 30.0, middle - 15.0, 30.0, 30.0);
            let state = touch.target(button, Action::Taller);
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
        }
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
fn tell(canvas: &Canvas, rect: Rect, notice: &Notice, alpha: f32, marks: Trio) {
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
