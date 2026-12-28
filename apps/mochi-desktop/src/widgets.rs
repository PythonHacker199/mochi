//! Small cards that lie on the desktop, behind all windows.

use std::sync::Arc;

use mochi_design::Color;
use mochi_design::components::{self, Tone, badge, load_tone};
use mochi_design::icons::Icon;
use mochi_design::mascot::Expression;
use mochi_design::prefs::{Design, IconStyle};
use mochi_design::theme::Appearance;
use mochi_design::tokens::Text;
use mochi_music::Style;
use mochi_paint::{Align, Canvas, Lettering, Picture, Rect, Resources};
use serde::{Deserialize, Serialize};

use crate::apps::Pixels;
use crate::backdrop::Behind;
use crate::counters::Wanted;
use crate::effects::Effect;
use crate::facts::{Battery, Focus, Load, Now};
use crate::media::{Playing, Words};
use crate::pc::{CityTime, Pc};
use crate::player::{self, Look, Next, Player, progress_wake};
use crate::settings::{Own, Task};
use crate::skins::Skin;
use crate::sound::Bands;
use crate::touch::{Action, Touch};
use crate::weather::Report;

mod boards;
mod clocks;
mod more;
pub use more::PLACES;

/// Around each card, for its shadow.
pub const MARGIN: f32 = 14.0;
const UNIT: f32 = 156.0;
/// Between cards.
pub const GAP: f32 = 16.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Widget {
    Clock,
    Today,
    Calendar,
    System,
    Battery,
    Music,
    Focus,
    Mochi,
    Weather,
    Network,
    Processor,
    Drives,
    Sound,
    Note,
    Tasks,
    Countdown,
    World,
    Shortcuts,
    Photo,
    Words,
    Progress,
    Moon,
    Kind,
    ThisPc,
    Slim,
    BigDay,
    Rings,
    Ticks,
    Flip,
    Dots,
    Spaced,
    Colour,
    Stack,
    Orbit,
    Week,
    Month,
    YearDots,
    Sidebar,
    Hive,
    Album,
    Arch,
    Links,
    Figures,
    Dial,
    Board,
    Graphics,
    Activity,
    Heat,
}

impl Widget {
    pub const ALL: [Self; 48] = [
        Self::Clock,
        Self::Today,
        Self::Calendar,
        Self::System,
        Self::Battery,
        Self::Music,
        Self::Focus,
        Self::Mochi,
        Self::Weather,
        Self::Network,
        Self::Processor,
        Self::Drives,
        Self::Sound,
        Self::Note,
        Self::Tasks,
        Self::Countdown,
        Self::World,
        Self::Shortcuts,
        Self::Photo,
        Self::Words,
        Self::Progress,
        Self::Moon,
        Self::Kind,
        Self::ThisPc,
        Self::Slim,
        Self::BigDay,
        Self::Rings,
        Self::Ticks,
        Self::Flip,
        Self::Dots,
        Self::Spaced,
        Self::Colour,
        Self::Stack,
        Self::Orbit,
        Self::Week,
        Self::Month,
        Self::YearDots,
        Self::Sidebar,
        Self::Hive,
        Self::Album,
        Self::Arch,
        Self::Links,
        Self::Figures,
        Self::Dial,
        Self::Board,
        Self::Graphics,
        Self::Activity,
        Self::Heat,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Clock => "Clock",
            Self::Today => "Time and date",
            Self::Calendar => "Calendar",
            Self::System => "System",
            Self::Battery => "Battery",
            Self::Music => "Music",
            Self::Focus => "Focus timer",
            Self::Mochi => "Mochi",
            Self::Weather => "Weather",
            Self::Network => "Network speed",
            Self::Processor => "Processor",
            Self::Drives => "Drives",
            Self::Sound => "Dancing bars",
            Self::Note => "Note",
            Self::Tasks => "Tasks",
            Self::Countdown => "Countdown",
            Self::World => "World clock",
            Self::Shortcuts => "Shortcuts",
            Self::Photo => "Photos",
            Self::Words => "Time in words",
            Self::Progress => "Day, month, year",
            Self::Moon => "Moon",
            Self::Kind => "Kind words",
            Self::ThisPc => "This PC",
            Self::Slim => "Slim clock",
            Self::BigDay => "Big day",
            Self::Rings => "Ring clock",
            Self::Ticks => "Fine lines",
            Self::Flip => "Flip clock",
            Self::Dots => "Dot clock",
            Self::Spaced => "Airy letters",
            Self::Colour => "Colour clock",
            Self::Stack => "Tall clock",
            Self::Orbit => "Orbit clock",
            Self::Week => "This week",
            Self::Month => "Large calendar",
            Self::YearDots => "Year in dots",
            Self::Sidebar => "Side column",
            Self::Hive => "Honeycomb",
            Self::Album => "Album cover",
            Self::Arch => "Sound arch",
            Self::Links => "Words to click",
            Self::Figures => "Large numbers",
            Self::Dial => "Dial",
            Self::Board => "All readings",
            Self::Graphics => "Graphics card",
            Self::Activity => "Drives at work",
            Self::Heat => "Temperature",
        }
    }

    /// The card without its margin, in DIPs.
    pub const fn size(self) -> (f32, f32) {
        match self {
            Self::Clock | Self::Calendar | Self::Battery | Self::Focus | Self::Countdown | Self::Moon => {
                (UNIT, UNIT)
            }
            Self::Rings | Self::Ticks | Self::Orbit | Self::Dial => (UNIT, UNIT),
            Self::Stack => (UNIT, UNIT * 2.0 + GAP),
            Self::Sidebar => (UNIT, UNIT * 3.0 + GAP * 2.0),
            Self::Tasks | Self::Photo | Self::Month | Self::Album | Self::Board => {
                (UNIT * 2.0 + GAP, UNIT * 2.0 + GAP)
            }
            _ => (UNIT * 2.0 + GAP, UNIT),
        }
    }

    /// Whether the person can type or choose what it shows.
    pub const fn editable(self) -> bool {
        matches!(
            self,
            Self::Weather | Self::Sidebar | Self::Note | Self::Tasks | Self::Countdown | Self::Photo
        )
    }

    /// Whether it shows something that [`crate::pc::PcMeter`] reads.
    pub const fn measures(self) -> bool {
        matches!(
            self,
            Self::System
                | Self::Network
                | Self::Processor
                | Self::Drives
                | Self::ThisPc
                | Self::Sidebar
                | Self::Hive
                | Self::Figures
                | Self::Dial
                | Self::Board
                | Self::Graphics
                | Self::Activity
                | Self::Heat
        )
    }

    /// What it needs from the performance counters.
    pub const fn wants(self) -> Wanted {
        let board = matches!(self, Self::Board);
        Wanted {
            graphics: board || matches!(self, Self::Graphics),
            drives: board || matches!(self, Self::Activity),
            heat: board || matches!(self, Self::Heat),
        }
    }

    /// Whether it dances to the sound of the PC.
    pub const fn listens(self) -> bool {
        matches!(self, Self::Sound | Self::Arch)
    }

    /// Whether it shows the song.
    pub const fn sings(self) -> bool {
        matches!(self, Self::Music | Self::Album | Self::Mochi)
    }

    /// Whether it shows the weather.
    pub const fn forecasts(self) -> bool {
        matches!(self, Self::Weather | Self::Sidebar)
    }

    /// Whether it changes with the minute.
    pub const fn ticks(self) -> bool {
        matches!(self.group(), Group::Clocks | Group::Days)
            || matches!(self, Self::Battery | Self::Mochi | Self::Kind | Self::Hive)
    }

    pub const fn group(self) -> Group {
        match self {
            Self::Clock
            | Self::Today
            | Self::Words
            | Self::World
            | Self::Slim
            | Self::Rings
            | Self::Ticks
            | Self::Flip
            | Self::Dots
            | Self::Spaced
            | Self::Colour
            | Self::Stack
            | Self::Orbit => Group::Clocks,
            Self::BigDay
            | Self::Calendar
            | Self::Weather
            | Self::Countdown
            | Self::Progress
            | Self::Moon
            | Self::Week
            | Self::Month
            | Self::YearDots
            | Self::Sidebar => Group::Days,
            Self::System
            | Self::Battery
            | Self::Network
            | Self::Processor
            | Self::Drives
            | Self::ThisPc
            | Self::Hive
            | Self::Figures
            | Self::Dial
            | Self::Board
            | Self::Graphics
            | Self::Activity
            | Self::Heat => Group::Pc,
            Self::Music | Self::Album | Self::Sound | Self::Arch => Group::Music,
            Self::Focus
            | Self::Mochi
            | Self::Note
            | Self::Tasks
            | Self::Shortcuts
            | Self::Links
            | Self::Photo
            | Self::Kind => Group::Own,
        }
    }
}

/// Widgets that belong together, for the gallery and the menu.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Group {
    #[default]
    Clocks,
    Days,
    Music,
    Pc,
    Own,
}

impl Group {
    pub const ALL: [Self; 5] = [Self::Clocks, Self::Days, Self::Music, Self::Pc, Self::Own];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Clocks => "Clocks",
            Self::Days => "Days and weather",
            Self::Music => "Music",
            Self::Pc => "This PC",
            Self::Own => "For you",
        }
    }

    pub fn widgets(self) -> impl Iterator<Item = Widget> {
        Widget::ALL.into_iter().filter(move |kind| kind.group() == self)
    }
}

/// What a card keeps between two pictures.
#[derive(Default)]
pub struct Keep {
    pub player: Player,
    photo: Option<(Arc<Pixels>, Picture)>,
}

impl Keep {
    /// The graphics device is gone, and everything on it.
    pub fn forget(&mut self) {
        self.player.forget();
        self.photo = None;
    }
}

pub struct View<'a> {
    pub now: &'a Now,
    pub battery: Option<Battery>,
    pub load: Load,
    pub focus: &'a Focus,
    pub playing: Option<&'a Playing>,
    pub words: &'a Words,
    pub style: Style,
    pub elapsed: f32,
    pub own: &'a Own,
    pub pc: &'a Pc,
    pub cities: &'a [CityTime],
    pub weather: Report,
    pub photo: Option<Arc<Pixels>>,
    pub bands: Bands,
}

/// New cards keep clear of the notch. `scale` is the size of the cards.
pub fn notch_area(screen: (f32, f32), scale: f32) -> Rect {
    let (w, h) = (460.0 / scale, 40.0 / scale);
    Rect::new((screen.0 - w) / 2.0, 0.0, w, h)
}

/// Finds a free place on a sample screen, in DIPs. Below is room for a taskbar.
pub fn free_spot(size: (f32, f32), taken: &[Rect], screen: (f32, f32)) -> (f32, f32) {
    let area = Rect::new(0.0, 0.0, screen.0, screen.1 - 48.0);
    free_spot_in(size, taken, area).unwrap_or((screen.0 - 24.0 - size.0, 24.0))
}

/// Finds a free place in `area`, in DIPs: columns from the right, filled from the top.
pub fn free_spot_in(size: (f32, f32), taken: &[Rect], area: Rect) -> Option<(f32, f32)> {
    let edge = 24.0;
    let step = UNIT + GAP;
    let pair = step * 2.0;
    let rows = (((area.h - edge * 2.0 + GAP) / step) as usize).max(1);
    let pairs = (((area.w - edge * 2.0 + GAP) / pair) as usize).max(1);
    let spots = (0..pairs).flat_map(|column| {
        let left = area.right() - edge - pair * (column + 1) as f32 + GAP;
        (0..rows).flat_map(move |row| {
            [left, left + step].map(|x| Rect::new(x, area.y + edge + row as f32 * step, size.0, size.1))
        })
    });
    let free = |spot: &Rect| {
        taken.iter().all(|other| {
            let both = spot.intersect(*other);
            both.w <= 0.5 || both.h <= 0.5
        })
    };
    let inside = |spot: &Rect| {
        spot.x >= area.x && spot.right() <= area.right() - edge + 0.5 && spot.bottom() <= area.bottom()
    };
    let mut spots = spots;
    spots.find(|spot| free(spot) && inside(spot)).map(|spot| (spot.x, spot.y))
}

/// Moves a card to a nice place nearby: in line with another card, next to it,
/// or at the edge of the area. Everything is in the same unit.
pub fn snap(card: Rect, others: &[Rect], area: Rect, gap: f32) -> (f32, f32) {
    let reach = gap * 0.75;
    let nearest = |at: f32, wanted: Vec<f32>| {
        let best = wanted.into_iter().min_by(|a, b| (a - at).abs().total_cmp(&(b - at).abs()));
        best.filter(|best| (best - at).abs() <= reach).unwrap_or(at)
    };
    let edge = gap * 1.5;
    let mut across = vec![area.x + edge, area.right() - edge - card.w];
    let mut down = vec![area.y + edge, area.bottom() - edge - card.h];
    for o in others {
        across.extend([o.x, o.right() - card.w, o.right() + gap, o.x - gap - card.w]);
        down.extend([o.y, o.bottom() - card.h, o.bottom() + gap, o.y - gap - card.h]);
    }
    let x = nearest(card.x, across).clamp(area.x, (area.right() - card.w).max(area.x));
    let y = nearest(card.y, down).clamp(area.y, (area.bottom() - card.h).max(area.y));
    (x, y)
}

/// What a card is made of.
#[derive(Clone, Copy)]
pub struct Panel<'a> {
    pub skin: Skin,
    pub effect: Effect,
    pub behind: Option<&'a Behind<'a>>,
}

/// `design` comes from [`Skin::design`] of the same look.
#[allow(clippy::too_many_arguments)]
pub fn draw(
    kind: Widget,
    panel: &Panel,
    canvas: &Canvas,
    res: &Resources,
    design: &Design,
    view: &View,
    keep: &mut Keep,
    touch: &mut Touch,
) -> Next {
    touch.targets.clear();
    let (w, h) = kind.size();
    let card = Rect::new(MARGIN, MARGIN, w, h);
    let mut next = Next::Never;
    let Panel { skin, effect, behind } = *panel;
    let design = &*skin.material(effect).design(design, behind, card);
    canvas.lettered(&design.font, || {
        let radius = skin.panel(canvas, design, card, effect, behind);
        let ink = design.theme.color.text;
        let pen = Pen { canvas, res, design, card, ink, quiet: ink.fade(0.82) };
        let mut content = || next = pen.content(kind, view, keep, touch, radius);
        // A picture needs no glow, and a moving song would pay for it in every frame.
        match skin
            .halo(effect, design)
            .filter(|_| !matches!(kind, Widget::Photo | Widget::Music | Widget::Album))
        {
            Some((color, blur)) => canvas.halo(color, blur, content),
            None => content(),
        }
    });
    next
}

struct Pen<'a> {
    canvas: &'a Canvas<'a>,
    res: &'a Resources,
    design: &'a Design,
    card: Rect,
    /// Readable on a see-through panel.
    ink: Color,
    quiet: Color,
}

impl Pen<'_> {
    fn content(&self, kind: Widget, view: &View, keep: &mut Keep, touch: &mut Touch, radius: f32) -> Next {
        match kind {
            Widget::Clock => self.clock(view.now),
            Widget::Today => self.today(view.now),
            Widget::Calendar => self.calendar(view.now),
            Widget::System => self.system(view.load),
            Widget::Battery => self.battery(view.battery),
            Widget::Focus => return self.focus(view.focus, touch),
            Widget::Mochi => self.mochi(view),
            Widget::Music => return self.music(view, &mut keep.player, touch, radius),
            Widget::Weather => self.weather(&view.weather, view.now, touch),
            Widget::Network => self.network(view.pc),
            Widget::Processor => self.processor(view.pc),
            Widget::Drives => self.drives(&view.pc.drives),
            Widget::Sound => return self.sound(&view.bands),
            Widget::Note => self.note(&view.own.note, touch),
            Widget::Tasks => self.tasks(&view.own.tasks, touch),
            Widget::Countdown => self.countdown(view.own, view.now),
            Widget::World => self.world(view.cities),
            Widget::Shortcuts => self.shortcuts(touch),
            Widget::Photo => self.photo(view, keep, touch, radius),
            Widget::Words => self.words(view.now),
            Widget::Progress => self.progress(view.now),
            Widget::Moon => self.moon(view.now),
            Widget::Kind => self.kind_words(view.now),
            Widget::ThisPc => self.this_pc(view.pc),
            Widget::Slim => self.slim(view.now),
            Widget::BigDay => self.big_day(view.now),
            Widget::Rings => self.rings(view.now),
            Widget::Ticks => self.ticks(view.now),
            Widget::Flip => self.flip(view.now),
            Widget::Dots => self.dots(view.now),
            Widget::Spaced => self.spaced(view.now),
            Widget::Colour => self.colour(view.now),
            Widget::Stack => self.stack(view.now),
            Widget::Orbit => self.orbit(view.now),
            Widget::Week => self.week(view.now),
            Widget::Month => self.month(view.now),
            Widget::YearDots => self.year_dots(view.now),
            Widget::Sidebar => self.sidebar(view),
            Widget::Hive => self.hive(view),
            Widget::Album => return self.album(view, &mut keep.player, touch, radius),
            Widget::Arch => return self.arch(view),
            Widget::Links => self.links(touch),
            Widget::Figures => self.figures(view.load),
            Widget::Dial => self.dial(view.load),
            Widget::Board => self.board(view),
            Widget::Graphics => self.graphics(view.pc),
            Widget::Activity => self.activity(view.pc),
            Widget::Heat => self.heat(view.pc),
        }
        Next::Never
    }

    /// Large text, centred on `(x, y)` or starting at `x`.
    fn big(&self, text: &str, size: f32, x: f32, y: f32, align: Align) {
        let made =
            self.canvas.try_make(|| self.res.block(text, size, 10_000.0, &self.design.font, Align::Left));
        if let Some(block) = made {
            let x = if align == Align::Center { x - block.width / 2.0 } else { x };
            self.canvas.block(&block, x, y - block.height / 2.0, self.ink);
        }
    }

    fn middle(&self) -> (f32, f32) {
        (self.card.x + self.card.w / 2.0, self.card.y + self.card.h / 2.0)
    }

    /// The font for large numbers: narrow, unless the look brings a font of its own.
    fn face(&self) -> &str {
        match self.design.font.as_str() {
            own @ ("Georgia" | "Cascadia Mono") => own,
            _ => "Bahnschrift",
        }
    }

    fn accent(&self) -> Color {
        self.design.theme.color.accent
    }

    fn clock(&self, now: &Now) {
        let (x, y) = self.middle();
        let face = self.card.w / 2.0 - 12.0;
        for mark in 0..12u8 {
            let angle = f32::from(mark) * std::f32::consts::TAU / 12.0;
            let (dx, dy) = (angle.sin(), -angle.cos());
            let hour = mark % 3 == 0;
            let (from, width) = if hour { (face - 13.0, 2.4) } else { (face - 6.0, 1.2) };
            let color = if hour { self.ink } else { self.ink.fade(0.6) };
            let to = face;
            self.canvas.line((x + dx * from, y + dy * from), (x + dx * to, y + dy * to), width, color);
        }
        let hand = |part: f32, length: f32, width: f32, color: Color| {
            let angle = part * std::f32::consts::TAU;
            let end = (x + angle.sin() * length, y - angle.cos() * length);
            self.canvas.line((x, y), end, width, color);
        };
        let minutes = f32::from(now.minute) / 60.0;
        hand((f32::from(now.hour % 12) + minutes) / 12.0, face * 0.52, 4.0, self.ink);
        hand(minutes, face * 0.80, 2.2, self.ink);
        self.canvas.circle(x, y, 4.5, self.pair().0);
    }

    fn today(&self, now: &Now) {
        let left = self.card.x + 20.0;
        let how =
            Lettering { font: &self.design.font, size: 92.0, weight: 600, narrow: false, spacing: -4.0 };
        let size = self.fitting(&now.time, how, self.card.w - 44.0);
        let how = Lettering { size, spacing: how.spacing * size / how.size, ..how };
        self.sign(&now.time, &how, (left - 4.0, self.card.y + 62.0), Align::Left, self.ink);
        let below = Rect::new(left, self.card.bottom() - 40.0, self.card.w - 40.0, 22.0);
        self.canvas.text(below, &now.date, Text::Heading, self.quiet, Align::Left);
    }

    fn calendar(&self, now: &Now) {
        let (left, top) = (self.card.x + 13.0, self.card.y + 12.0);
        let (column, row) = ((self.card.w - 26.0) / 7.0, 16.6);
        let title = Rect::new(left + 3.0, top - 1.0, self.card.w - 30.0, 18.0);
        self.canvas.text(title, &now.month_name, Text::Label, self.ink, Align::Left);
        let cell = |place: u16, line: u16| {
            Rect::new(left + f32::from(place) * column, top + 18.0 + f32::from(line) * row, column, row)
        };
        for place in 0..7 {
            let name: String = now.days[usize::from((place + now.first_day) % 7)].chars().take(1).collect();
            self.canvas.text(cell(place, 0), &name, Text::Caption, self.ink.fade(0.7), Align::Center);
        }
        for day in 1..=now.days_in_month() {
            let at = day - 1 + now.blanks();
            let rect = cell(at % 7, at / 7 + 1);
            let today = day == now.day;
            if today {
                self.canvas.fill(rect.inset(0.3), 0.0, self.accent());
            }
            let color = if today { self.design.on_accent } else { self.ink };
            self.canvas.text(rect, &day.to_string(), Text::Caption, color, Align::Center);
        }
    }

    /// A thin ring that fills up, with a number inside.
    fn gauge(&self, x: f32, y: f32, radius: f32, part: f32, color: Color, text: &str) {
        // The colour must be visible on the panel on its own.
        let panel = self.design.theme.color.surface_raised;
        self.canvas.ring(x, y, radius, 1.2, 1.0, self.ink.fade(0.35));
        self.canvas.ring(x, y, radius, 4.0, part, color.readable_on(&[panel], 3.0));
        self.big(text, radius * 0.54, x, y, Align::Center);
    }

    /// The livelier colour of a status. `gauge` darkens it if it has to.
    fn status(&self, tone: Tone) -> Color {
        let status = badge(self.design, tone);
        if self.design.theme.appearance == Appearance::Dark { status.ink } else { status.fill }
    }

    fn system(&self, load: Load) {
        let third = self.card.w / 3.0;
        for (index, (name, part)) in
            [("CPU", load.cpu), ("Memory", load.memory), ("Disk", load.disk)].into_iter().enumerate()
        {
            let x = self.card.x + third * (index as f32 + 0.5);
            let color = match load_tone(part) {
                Tone::Warning | Tone::Danger => self.status(load_tone(part)),
                _ => components::meter_fill(self.design, part),
            };
            let percent = format!("{:.0}%", part * 100.0);
            self.gauge(x, self.card.y + 64.0, 36.0, part, color, &percent);
            let below = Rect::new(x - third / 2.0, self.card.y + 112.0, third, 20.0);
            self.canvas.text(below, name, Text::Label, self.quiet, Align::Center);
        }
    }

    /// The number, and a cell that is as full as the battery.
    fn battery(&self, battery: Option<Battery>) {
        let left = self.card.x + 18.0;
        let below = Rect::new(left, self.card.bottom() - 32.0, self.card.w - 30.0, 18.0);
        let Some(Battery { percent, charging }) = battery else {
            let (x, y) = self.middle();
            self.canvas.icon(Icon::Battery, x, y - 12.0, 44.0, self.ink, self.accent(), self.design.icons);
            self.canvas.text(below, "No battery", Text::Label, self.quiet, Align::Center);
            return;
        };
        let part = f32::from(percent) / 100.0;
        // A low battery is the same kind of warning as a high load.
        let tone = if charging || part > 0.25 { Tone::Success } else { load_tone(1.0 - part) };
        let how = Lettering { font: self.face(), size: 66.0, weight: 300, narrow: true, spacing: -1.0 };
        let place = (left - 2.0, self.card.y + 48.0);
        let number = self.sign(&percent.to_string(), &how, place, Align::Left, self.ink);
        let unit = Rect::new(number.right() + 3.0, self.card.y + 24.0, 20.0, 18.0);
        self.canvas.text(unit, "%", Text::Label, self.quiet, Align::Left);
        let cell = Rect::new(left, self.card.y + 92.0, self.card.w - 42.0, 20.0);
        self.canvas.outline(cell, 0.0, 1.4, self.ink.fade(0.75));
        self.canvas.fill(Rect::new(cell.right() + 1.0, cell.y + 6.0, 3.0, 8.0), 0.0, self.ink.fade(0.75));
        let inner = cell.inset(3.0);
        let panel = self.design.theme.color.surface_raised;
        let color = self.status(tone).readable_on(&[panel], 3.0);
        self.canvas.fill(Rect { w: inner.w * part, ..inner }, 0.0, color);
        let text = match (charging, percent) {
            (true, 100) => "Full",
            (true, _) => "Plugged in",
            (false, 0..=20) => "Running low",
            _ => "On battery",
        };
        self.canvas.text(below, text, Text::Label, self.quiet, Align::Left);
    }

    fn focus(&self, focus: &Focus, touch: &mut Touch) -> Next {
        let (x, y) = self.middle();
        let part = focus.left() / focus.length();
        let text = if focus.done() { "Done".to_owned() } else { focus.text() };
        self.gauge(x, y - 18.0, 42.0, part, self.design.theme.color.companion, &text);
        let row = self.card.bottom() - 25.0;
        let mut button = |x: f32, icon, action, main: bool| {
            let state = touch.target(Rect::new(x - 15.0, row - 15.0, 30.0, 30.0), action);
            let (fill, ink) = if main {
                (self.accent(), self.design.on_accent)
            } else {
                (self.ink.fade(0.10 + 0.08 * state.hover), self.ink)
            };
            self.canvas.circle(x, row, 15.0 + state.hover - state.press, fill);
            self.canvas.icon(icon, x, row, 15.0, ink, ink, IconStyle::Duotone);
        };
        let icon = if focus.running() { Icon::Pause } else { Icon::Play };
        if focus.started() {
            button(x - 20.0, icon, Action::FocusToggle, true);
            button(x + 20.0, Icon::Close, Action::FocusReset, false);
        } else {
            button(x, icon, Action::FocusToggle, true);
        }
        if focus.running() { Next::After(focus.left().fract().max(0.02)) } else { Next::Never }
    }

    fn mochi(&self, view: &View) {
        let late = !(5..22).contains(&view.now.hour);
        let low = view.battery.is_some_and(|b| b.percent <= 20 && !b.charging);
        let (face, line) = if low {
            (Expression::Concerned, "The battery is low. Plug in soon?")
        } else if view.focus.running() {
            (Expression::Curious, "You are focusing. I will be quiet.")
        } else if view.playing.is_some_and(|p| p.playing) {
            (Expression::Delighted, "I like this song.")
        } else if late {
            (Expression::Sleepy, "Time for a little rest.")
        } else {
            (Expression::Calm, "Have a soft and steady day.")
        };
        self.canvas.mascot(
            self.card.x + 18.0,
            self.card.y + 28.0,
            118.0,
            face,
            0.0,
            &self.design.theme.mascot,
        );
        let (x, width) = (self.card.x + 152.0, self.card.w - 168.0);
        let title = Rect::new(x, self.card.y + 42.0, width, 24.0);
        self.canvas.text(title, view.now.greeting(), Text::Heading, self.ink, Align::Left);
        self.canvas.paragraph(x, self.card.y + 70.0, width, line, Text::Body, self.quiet);
    }

    fn music(&self, view: &View, player: &mut Player, touch: &mut Touch, radius: f32) -> Next {
        let Some(playing) = view.playing else {
            let (x, y) = self.middle();
            self.canvas.icon(Icon::Music, x, y - 22.0, 36.0, self.ink, self.accent(), self.design.icons);
            let line = |y: f32, text: &str, style, color| {
                let rect = Rect::new(self.card.x, y, self.card.w, 20.0);
                self.canvas.text(rect, text, style, color, Align::Center);
            };
            line(y + 8.0, "Nothing is playing", Text::Label, self.ink);
            line(y + 30.0, "Start a song in any music app", Text::Caption, self.quiet);
            return Next::Never;
        };
        player.take_cover(self.canvas, Some(playing));
        let look = if player.backdrop(self.canvas, self.card, radius, 1.0) {
            Look::ON_DARK
        } else {
            Look::on_panel(self.design)
        };
        let (left, right) = (self.card.x + 16.0, self.card.right() - 16.0);
        player.draw_cover(self.canvas, self.design, &look, Rect::new(left, self.card.y + 14.0, 46.0, 46.0));
        let title = Rect::new(left + 58.0, self.card.y + 15.0, 118.0, 22.0);
        self.canvas.text(title, &playing.track.title, Text::Label, look.ink, Align::Left);
        let artist = Rect { y: self.card.y + 37.0, h: 18.0, ..title };
        self.canvas.text(artist, &playing.track.artist, Text::Caption, look.ink, Align::Left);
        player.controls(self.canvas, touch, &look, playing, right - 50.0, self.card.y + 37.0, 16.0);
        let words = Rect::new(left, self.card.y + 64.0, right - left, 66.0);
        let sing = player::View {
            playing,
            words: view.words,
            style: view.style,
            list: false,
            elapsed: view.elapsed,
        };
        let sizes = [23.0, 20.0, 18.0, 16.0];
        let next = player.lyrics(self.canvas, self.res, self.design, &sing, touch, &look, words, &sizes);
        let line = Rect::new(left, self.card.bottom() - 25.0, right - left, 14.0);
        player.progress(self.canvas, touch, &look, playing, line, false);
        next.sooner(progress_wake(playing))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: (f32, f32) = (1536.0, 960.0);

    #[test]
    fn all_widgets_find_places_without_overlap() {
        // All of them on a large screen, and as many as people would use on a small one.
        for (screen, count) in [((3840.0, 2160.0), 48), (SCREEN, 12), ((1280.0, 720.0), 8)] {
            let mut taken = vec![notch_area(screen, 1.0)];
            for kind in Widget::ALL.into_iter().take(count) {
                let size = kind.size();
                let (x, y) = free_spot(size, &taken, screen);
                let rect = Rect::new(x, y, size.0, size.1);
                assert!(rect.x >= 0.0 && rect.right() <= screen.0 && rect.bottom() <= screen.1, "{kind:?}");
                for other in &taken {
                    let both = rect.intersect(*other);
                    assert!(both.w < 1.0 || both.h < 1.0, "{kind:?} overlaps");
                }
                taken.push(rect);
            }
        }
    }

    #[test]
    fn cards_snap_to_neighbours_and_stay_on_screen() {
        let other = Rect::new(400.0, 300.0, 156.0, 156.0);
        let all = Rect::new(0.0, 0.0, SCREEN.0, SCREEN.1);
        let card = |x, y| Rect::new(x, y, 156.0, 156.0);
        assert_eq!(snap(card(577.0, 306.0), &[other], all, 16.0), (572.0, 300.0));
        assert_eq!(snap(card(800.0, 600.0), &[other], all, 16.0), (800.0, 600.0));
        assert_eq!(snap(card(-90.0, 2000.0), &[], all, 16.0), (0.0, 804.0));
    }
}
