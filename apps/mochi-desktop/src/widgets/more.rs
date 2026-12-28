//! The widgets that came with version 0.3.

use std::f32::consts::{PI, TAU};

use mochi_design::shape::Shape;

use std::collections::VecDeque;

use super::*;
use crate::facts::{self, days_since_1970};
use crate::pc::{CityTime, Drive, PAST, bytes};
use crate::sound::BANDS;
use crate::weather::{Forecast, Report, Sky};

/// Written for MOCHI.
const KIND: [&str; 14] = [
    "Small steps count. You have already taken a few.",
    "You can begin again at any hour of the day.",
    "Rest is part of the work, not the end of it.",
    "Be as patient with yourself as with a good friend.",
    "Not everything has to be done today.",
    "One clear thing at a time is plenty.",
    "The sky changes all day and never hurries.",
    "Done and simple beats perfect and later.",
    "Take a slow breath. Nothing here will run away.",
    "Someone is glad that you are around.",
    "A short walk answers more than you would think.",
    "You learned something today, even if it was small.",
    "Let the easy things be easy.",
    "Clouds pass. So do hard afternoons.",
];

/// Opened by the shortcuts, in this order.
pub const PLACES: [(&str, Icon, &str); 5] = [
    ("Downloads", Icon::Folder, "shell:Downloads"),
    ("Documents", Icon::Note, "shell:Personal"),
    ("Pictures", Icon::Image, "shell:My Pictures"),
    ("Settings", Icon::Controls, "ms-settings:"),
    ("Bin", Icon::Trash, "shell:RecycleBinFolder"),
];

/// Days since a new moon, as a part of the whole round from 0 to 1.
fn moon_age(now: &Now) -> f32 {
    let days = days_since_1970(now.year, now.month, now.day) as f64 + f64::from(now.hour) / 24.0;
    // There was a new moon on 6 January 2000 at 18:14 world time.
    ((days - 10_962.76) / 29.530_588_853).rem_euclid(1.0) as f32
}

fn moon_name(age: f32) -> &'static str {
    const NAMES: [&str; 8] = [
        "New moon",
        "Waxing crescent",
        "First quarter",
        "Waxing gibbous",
        "Full moon",
        "Waning gibbous",
        "Last quarter",
        "Waning crescent",
    ];
    NAMES[(age * 8.0).round() as usize % 8]
}

/// The time in words, to the nearest five minutes: before the hour, and the hour.
fn spoken(hour: u16, minute: u16) -> (&'static str, &'static str) {
    const HOURS: [&str; 12] =
        ["twelve", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven"];
    const PARTS: [&str; 12] = [
        "exactly",
        "five past",
        "ten past",
        "quarter past",
        "twenty past",
        "twenty-five past",
        "half past",
        "twenty-five to",
        "twenty to",
        "quarter to",
        "ten to",
        "five to",
    ];
    let step = usize::from(minute + 2) / 5;
    let next = usize::from(step > 6);
    (PARTS[step % 12], HOURS[(usize::from(hour) + next) % 12])
}

/// The next larger of 1, 2, 5, 10, 20, 50... so that a scale does not change all the time.
fn round_top(most: f32) -> f32 {
    // Below this a quiet network would look busy.
    let most = most.max(50.0 * 1024.0);
    let unit = 1024f32.powf((most.log2() / 10.0).floor());
    let amount = most / unit;
    let steps = [1.0, 2.0, 5.0, 10.0, 20.0, 50.0, 100.0, 200.0, 500.0, 1024.0];
    steps.into_iter().find(|step| amount <= *step).unwrap_or(1024.0) * unit
}

/// How much of the day, month and year is over, from 0 to 1.
fn passed(now: &Now) -> [f32; 3] {
    let day = (f32::from(now.hour) + f32::from(now.minute) / 60.0) / 24.0;
    let month = (f32::from(now.day) - 1.0 + day) / f32::from(now.days_in_month());
    let first = days_since_1970(now.year, 1, 1);
    let length = days_since_1970(now.year + 1, 1, 1) - first;
    let year = ((days_since_1970(now.year, now.month, now.day) - first) as f32 + day) / length as f32;
    [day, month, year]
}

/// "3 days 4 h"
fn duration(seconds: u64) -> String {
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3600 % 24, seconds / 60 % 60);
    match (days, hours) {
        (0, 0) => format!("{minutes} min"),
        (0, _) => format!("{hours} h {minutes} min"),
        (1, _) => format!("1 day {hours} h"),
        _ => format!("{days} days {hours} h"),
    }
}

impl Pen<'_> {
    fn label(&self, text: &str) {
        let rect = Rect::new(self.card.x + 18.0, self.card.y + 12.0, self.card.w - 36.0, 18.0);
        self.canvas.text(rect, text, Text::Label, self.quiet, Align::Left);
    }

    fn at_right(&self, text: &str) {
        let rect = Rect::new(self.card.x + 18.0, self.card.y + 12.0, self.card.w - 36.0, 18.0);
        self.canvas.text(rect, text, Text::Label, self.ink, Align::Right);
    }

    /// A button with words, centred on `(x, y)`.
    fn offer(&self, touch: &mut Touch, text: &str, x: f32, y: f32, action: Action) {
        let w = self.canvas.measure(text, Text::Label) + 28.0;
        let rect = Rect::new(x - w / 2.0, y - 15.0, w, 30.0);
        let state = touch.target(rect, action);
        self.canvas.fill(rect, 3.0, self.ink.fade(1.0 - 0.14 * state.hover - 0.1 * state.press));
        let panel = self.design.theme.color.surface_raised;
        self.canvas.text(rect, text, Text::Label, panel, Align::Center);
    }

    /// A little round button, centred on `(x, y)`.
    fn small(&self, touch: &mut Touch, icon: Icon, x: f32, y: f32, action: Action) {
        let state = touch.target(Rect::new(x - 14.0, y - 14.0, 28.0, 28.0), action);
        self.canvas.circle(x, y, 13.0, self.ink.fade(0.07 + 0.10 * state.hover + 0.06 * state.press));
        self.canvas.icon(icon, x, y, 14.0, self.ink, self.ink.fade(0.0), IconStyle::Duotone);
    }

    /// Something that is missing, with a way to add it.
    fn empty(&self, touch: &mut Touch, icon: Icon, line: &str, button: &str, action: Action) {
        let (x, y) = self.middle();
        self.canvas.icon(icon, x, y - 40.0, 30.0, self.ink, self.accent(), self.design.icons);
        let rect = Rect::new(self.card.x + 10.0, y - 18.0, self.card.w - 20.0, 22.0);
        self.canvas.text(rect, line, Text::Label, self.ink, Align::Center);
        self.offer(touch, button, x, y + 32.0, action);
    }

    /// How much of something, as a thin line on a thinner one.
    pub(super) fn bar(&self, rect: Rect, part: f32, color: Color) {
        let middle = rect.y + rect.h / 2.0;
        self.canvas.fill(Rect::new(rect.x, middle - 0.5, rect.w, 1.0), 0.0, self.ink.fade(0.35));
        let full = Rect::new(rect.x, middle - 2.0, rect.w * part.clamp(0.0, 1.0), 4.0);
        self.canvas.fill(full, 0.0, color);
    }

    /// The accent, darkened or lightened until it stands out from the panel.
    pub(super) fn strong(&self, color: Color) -> Color {
        color.readable_on(&[self.design.theme.color.surface_raised], 3.0)
    }

    /// Values from 0 to 1, the newest at the right edge. Nothing is rounded away: the line
    /// goes through every reading and never beyond it.
    fn graph(&self, rect: Rect, values: &[f32], color: Color) {
        if values.len() < 2 {
            return;
        }
        let step = rect.w / (PAST - 1) as f32;
        let left = rect.right() - step * (values.len() - 1) as f32;
        let at = |i: usize| (left + step * i as f32, rect.bottom() - values[i].clamp(0.0, 1.0) * rect.h);
        let mut line = mochi_design::shape::Path::start(at(0).0, at(0).1);
        for i in 1..values.len() {
            let ((x0, y0), (x1, y1)) = (at(i - 1), at(i));
            let middle = (x0 + x1) / 2.0;
            line = line.curve((middle, y0), (middle, y1), (x1, y1));
        }
        let area = line.clone().to(rect.right(), rect.bottom()).to(left, rect.bottom()).close();
        self.canvas.fill_shape(&Shape::Path(area), color.fade(0.16));
        self.canvas.stroke_shape(&Shape::Path(line), 1.6, color);
    }

    /// The upper and lower end of a graph, what they mean, and how much time it shows.
    fn axes(&self, rect: Rect, top: &str, pc: &Pc) {
        for y in [rect.y, rect.bottom()] {
            self.canvas.fill(Rect::new(rect.x, y - 0.5, rect.w, 1.0), 0.0, self.ink.fade(0.28));
        }
        let small = Rect::new(rect.x, rect.bottom() + 1.0, rect.w, 16.0);
        self.canvas.text(small, &pc.window(), Text::Caption, self.quiet, Align::Left);
        self.canvas.text(small, "now", Text::Caption, self.quiet, Align::Right);
        let above = Rect { y: rect.y - 17.0, ..small };
        self.canvas.text(above, top, Text::Caption, self.quiet, Align::Right);
    }

    /// Two amounts over time on the same scale, with their names and newest values.
    fn two_lines(&self, pc: &Pc, title: &str, names: [&str; 2], lists: [&VecDeque<f32>; 2]) {
        self.label(title);
        let most = lists.iter().flat_map(|list| list.iter()).copied().fold(0.0, f32::max);
        let top = round_top(most);
        let colors = [self.pair().0, self.ink];
        let area = Rect::new(self.card.x + 18.0, self.card.y + 82.0, self.card.w - 36.0, 48.0);
        self.axes(area, &format!("{}/s", bytes(f64::from(top))), pc);
        for (list, color) in lists.iter().zip(colors) {
            let values: Vec<f32> = list.iter().map(|value| value / top).collect();
            self.graph(area, &values, color);
        }
        let half = (self.card.w - 36.0) / 2.0;
        for (index, (name, list)) in names.iter().zip(lists).enumerate() {
            let x = self.card.x + 18.0 + half * index as f32;
            self.canvas.fill(Rect::new(x, self.card.y + 45.0, 10.0, 3.0), 0.0, colors[index]);
            let value = format!("{}/s", bytes(f64::from(list.back().copied().unwrap_or(0.0))));
            let row = Rect::new(x + 16.0, self.card.y + 36.0, half - 18.0, 20.0);
            self.canvas.text(row, &value, Text::Heading, self.ink, Align::Left);
            let after = self.canvas.measure(&value, Text::Heading) + 6.0;
            let rest = Rect { x: row.x + after, w: (row.w - after).max(0.0), y: row.y + 1.0, ..row };
            self.canvas.text(rest, name, Text::Caption, self.quiet, Align::Left);
        }
    }

    /// One share over time, from 0 to 100 percent.
    fn one_line(&self, pc: &Pc, title: &str, list: &VecDeque<f32>) {
        self.label(title);
        let area = Rect::new(self.card.x + 18.0, self.card.y + 60.0, self.card.w - 36.0, 70.0);
        self.axes(area, "100 %", pc);
        self.graph(area, &list.iter().copied().collect::<Vec<_>>(), self.pair().0);
        let how = Lettering { font: self.face(), size: 34.0, weight: 400, narrow: true, spacing: 0.0 };
        let text = format!("{:.0} %", list.back().copied().unwrap_or(0.0) * 100.0);
        // On the graph, where it is on top of nothing but its own field.
        self.sign(&text, &how, (self.card.x + 19.0, self.card.y + 44.0), Align::Left, self.ink);
    }

    /// Something that this PC does not tell.
    fn unknown(&self, title: &str, line: &str) {
        self.label(title);
        let width = self.card.w - 36.0;
        self.canvas.paragraph(self.card.x + 18.0, self.card.y + 48.0, width, line, Text::Body, self.quiet);
    }

    pub(super) fn graphics(&self, pc: &Pc) {
        if pc.graphics.is_empty() {
            return self.unknown("Graphics card", "Windows has no reading for it yet, or none on this PC.");
        }
        self.one_line(pc, "Graphics card", &pc.graphics);
    }

    pub(super) fn activity(&self, pc: &Pc) {
        if pc.read.is_empty() {
            return self
                .unknown("Drives at work", "Windows has no reading for them yet, or none on this PC.");
        }
        self.two_lines(pc, "Drives at work", ["read", "written"], [&pc.read, &pc.written]);
    }

    pub(super) fn heat(&self, pc: &Pc) {
        let Some(celsius) = pc.heat else {
            return self.unknown(
                "Temperature",
                "Windows does not tell it on this PC. MOCHI installs no driver for it.",
            );
        };
        self.label("Temperature");
        let warm = facts::uses_fahrenheit();
        let (value, unit) = if warm { (celsius * 1.8 + 32.0, "°F") } else { (celsius, "°C") };
        let how = Lettering { font: self.face(), size: 84.0, weight: 300, narrow: true, spacing: -1.0 };
        let place = (self.card.x + 16.0, self.card.y + 82.0);
        let number = self.sign(&format!("{value:.0}"), &how, place, Align::Left, self.ink);
        let next = Rect::new(number.right() + 6.0, self.card.y + 52.0, 40.0, 22.0);
        self.canvas.text(next, unit, Text::Heading, self.quiet, Align::Left);
        let about = Rect::new(self.card.x + 150.0, self.card.y + 62.0, self.card.w - 168.0, 40.0);
        let text = "The warmest zone that Windows knows. It is not always the processor.";
        self.canvas.paragraph(about.x, about.y, about.w, text, Text::Caption, self.quiet);
    }

    /// Three numbers that can be read from the other side of the room.
    pub(super) fn figures(&self, load: Load) {
        let third = (self.card.w - 32.0) / 3.0;
        for (index, (name, part)) in
            [("CPU", load.cpu), ("Memory", load.memory), ("Disk", load.disk)].into_iter().enumerate()
        {
            let x = self.card.x + 18.0 + third * index as f32;
            let how = Lettering { font: self.face(), size: 66.0, weight: 300, narrow: true, spacing: -1.0 };
            let text = format!("{:.0}", part * 100.0);
            let size = self.fitting(&text, how, third - 26.0);
            let how = Lettering { size, ..how };
            let number = self.sign(&text, &how, (x - 2.0, self.card.y + 58.0), Align::Left, self.ink);
            let unit = Rect::new(number.right() + 2.0, self.card.y + 34.0, 16.0, 18.0);
            self.canvas.text(unit, "%", Text::Caption, self.quiet, Align::Left);
            self.bar(Rect::new(x, self.card.y + 100.0, third - 14.0, 6.0), part, self.load_color(part));
            let below = Rect::new(x, self.card.y + 112.0, third, 20.0);
            self.canvas.text(below, name, Text::Label, self.quiet, Align::Left);
        }
    }

    /// The colour of a load: the accent, or a warning when it is high.
    fn load_color(&self, part: f32) -> Color {
        self.strong(match load_tone(part) {
            Tone::Danger | Tone::Warning => self.status(load_tone(part)),
            _ => self.accent(),
        })
    }

    /// A dial with a needle, from 0 to 100.
    pub(super) fn dial(&self, load: Load) {
        let (x, y, r) = (self.middle().0, self.card.y + 96.0, 64.0);
        // Three quarters of a round, open at the bottom.
        let at = |part: f32, radius: f32| {
            let (sin, cos) = ((part * 1.5 - 0.75) * PI).sin_cos();
            (x + sin * radius, y - cos * radius)
        };
        for tick in 0..=20u8 {
            let part = f32::from(tick) / 20.0;
            let long = tick % 5 == 0;
            let width = if long { 2.0 } else { 1.0 };
            let ink =
                if part > 0.85 { self.load_color(1.0) } else { self.ink.fade(if long { 0.9 } else { 0.5 }) };
            self.canvas.line(at(part, if long { r - 10.0 } else { r - 6.0 }), at(part, r), width, ink);
        }
        let cpu = load.cpu.clamp(0.0, 1.0);
        self.canvas.line(at(cpu, -12.0), at(cpu, r - 12.0), 2.4, self.pair().0);
        self.canvas.circle(x, y, 4.0, self.ink);
        let how = Lettering { font: self.face(), size: 26.0, weight: 500, narrow: true, spacing: 0.0 };
        self.sign(&format!("{:.0}", cpu * 100.0), &how, (x, y + 30.0), Align::Center, self.ink);
        let below = Rect::new(self.card.x, y + 42.0, self.card.w, 16.0);
        self.canvas.text(below, "CPU %", Text::Caption, self.quiet, Align::Center);
    }

    /// Every reading in one table, each with its last minutes.
    pub(super) fn board(&self, view: &View) {
        let pc = view.pc;
        let (left, width) = (self.card.x + 18.0, self.card.w - 36.0);
        self.capitals("This PC now", left, self.card.y + 22.0);
        self.canvas.text(
            Rect::new(left, self.card.y + 12.0, width, 20.0),
            &pc.window(),
            Text::Caption,
            self.quiet,
            Align::Right,
        );
        let last = |list: &VecDeque<f32>| f64::from(list.back().copied().unwrap_or(0.0));
        let speed = |list: &VecDeque<f32>| format!("{}/s", bytes(last(list)));
        let share = |part: f32| format!("{:.0} %", part * 100.0);
        let none = "not known".to_owned();
        let graphics = pc.graphics.back().map_or(none.clone(), |part| share(*part));
        let empty = VecDeque::new();
        // The scale of each small line: all of it, or the largest amount in its time.
        let rows: [(&str, String, &VecDeque<f32>, bool); 7] = [
            ("CPU", share(view.load.cpu), &pc.busy, true),
            (
                "Memory",
                format!("{} of {}", bytes(pc.memory.0 as f64), bytes(pc.memory.1 as f64)),
                &pc.held,
                true,
            ),
            ("Graphics", graphics, &pc.graphics, true),
            ("Received", speed(&pc.down), &pc.down, false),
            ("Sent", speed(&pc.up), &pc.up, false),
            ("Drives read", if pc.read.is_empty() { none.clone() } else { speed(&pc.read) }, &pc.read, false),
            (
                "Temperature",
                pc.heat.map_or(none, |celsius| {
                    let warm = facts::uses_fahrenheit();
                    if warm {
                        format!("{:.0} °F", celsius * 1.8 + 32.0)
                    } else {
                        format!("{celsius:.0} °C")
                    }
                }),
                &empty,
                true,
            ),
        ];
        let row = (self.card.h - 54.0) / rows.len() as f32;
        for (index, (name, value, list, whole)) in rows.into_iter().enumerate() {
            let y = self.card.y + 42.0 + row * index as f32;
            self.canvas.fill(Rect::new(left, y, width, 1.0), 0.0, self.ink.fade(0.22));
            let line = Rect::new(left, y + 1.0, width, row - 1.0);
            self.canvas.text(line, name, Text::Caption, self.quiet, Align::Left);
            let value_at = Rect { x: left + 82.0, w: 118.0, ..line };
            self.canvas.text(value_at, &value, Text::Label, self.ink, Align::Left);
            let top = if whole { 1.0 } else { round_top(list.iter().copied().fold(0.0, f32::max)) };
            let values: Vec<f32> = list.iter().map(|value| value / top).collect();
            let small = Rect::new(left + 206.0, y + 7.0, width - 206.0, row - 13.0);
            self.graph(small, &values, self.pair().0);
        }
    }

    pub(super) fn weather(&self, report: &Report, now: &Now, touch: &mut Touch) {
        let change = Action::Edit(Widget::Weather);
        let wait = |text: &str| {
            let (x, y) = self.middle();
            self.sky(Sky::Partly, false, x, y - 22.0, 52.0);
            let below = Rect::new(self.card.x, y + 22.0, self.card.w, 22.0);
            self.canvas.text(below, text, Text::Label, self.quiet, Align::Center);
        };
        match report {
            Report::Found(forecast) => self.forecast(forecast, now),
            Report::Asking => wait("Looking at the sky"),
            Report::Offline => wait("No connection. Trying again soon"),
            Report::Off => {
                self.empty(touch, Icon::Cloud, "The weather where you are", "Choose a city", change);
            }
            Report::NoSuchCity => {
                self.empty(touch, Icon::Cloud, "That city was not found", "Try another name", change);
            }
        }
    }

    /// The temperature as large as it matters, and the days as bars from their lowest to
    /// their highest, all on one scale.
    fn forecast(&self, forecast: &Forecast, now: &Now) {
        let left = self.card.x + 18.0;
        let how = Lettering { font: self.face(), size: 58.0, weight: 300, narrow: true, spacing: -1.0 };
        let place = (left - 2.0, self.card.y + 38.0);
        let number = self.sign(&format!("{:.0}°", forecast.now), &how, place, Align::Left, self.ink);
        self.sky(forecast.sky, forecast.night, number.right() + 30.0, self.card.y + 38.0, 40.0);
        let words = Rect::new(left + 120.0, self.card.y + 18.0, self.card.w - 156.0, 22.0);
        self.canvas.text(words, &forecast.city, Text::Heading, self.ink, Align::Right);
        let below = Rect { y: words.y + 21.0, h: 18.0, ..words };
        self.canvas.text(below, forecast.sky.label(), Text::Caption, self.quiet, Align::Right);
        let column = (self.card.w - 36.0) / forecast.days.len().max(1) as f32;
        let lowest = forecast.days.iter().map(|day| day.low as f32).fold(f32::MAX, f32::min);
        let highest = forecast.days.iter().map(|day| day.high as f32).fold(f32::MIN, f32::max);
        let span = (highest - lowest).max(1.0);
        let (top, room) = (self.card.y + 74.0, 48.0);
        for (index, day) in forecast.days.iter().enumerate() {
            let x = left + column * index as f32;
            let at = |degrees: f32| top + room * (highest - degrees) / span;
            let (high, low) = (at(day.high as f32), at(day.low as f32));
            let bar = Rect::new(x, high, 4.0, (low - high).max(3.0));
            self.canvas.fill(bar, 0.0, if index == 0 { self.pair().0 } else { self.ink.fade(0.6) });
            let high = Rect::new(x + 9.0, top - 2.0, column - 10.0, 16.0);
            self.canvas.text(high, &format!("{:.0}°", day.high), Text::Caption, self.ink, Align::Left);
            let low = Rect { y: top + room - 14.0, ..high };
            self.canvas.text(low, &format!("{:.0}°", day.low), Text::Caption, self.quiet, Align::Left);
            self.sky(day.sky, false, x + column - 14.0, top + room / 2.0, 20.0);
            let name = if index == 0 { "Today" } else { now.days[day.weekday % 7].as_str() };
            let row = Rect::new(x, self.card.bottom() - 27.0, column, 16.0);
            self.canvas.text(row, name, Text::Caption, self.quiet, Align::Left);
        }
    }

    /// A small picture of the weather, centred on `(x, y)`.
    pub(super) fn sky(&self, sky: Sky, night: bool, x: f32, y: f32, size: f32) {
        let s = size / 54.0;
        let (sun, cloud, drop) = (Color::rgb(255, 196, 87), self.cloud_color(), Color::rgb(102, 178, 240));
        let light = |x: f32, y: f32, r: f32| {
            if night {
                // A crescent: a disc, and the same edge again moved inwards.
                let moon = mochi_design::shape::Path::start(x + r * 0.35, y - r)
                    .curve((x - r * 1.25, y - r * 1.05), (x - r * 1.25, y + r * 1.05), (x + r * 0.35, y + r))
                    .curve((x - r * 0.35, y + r * 0.5), (x - r * 0.35, y - r * 0.5), (x + r * 0.35, y - r))
                    .close();
                self.canvas.fill_shape(&Shape::Path(moon), Color::rgb(246, 222, 160));
                return;
            }
            self.canvas.circle(x, y, r * 0.66, sun);
            for ray in 0..8u8 {
                let (sin, cos) = (f32::from(ray) * TAU / 8.0).sin_cos();
                let (from, to) = (r * 0.88, r * 1.12);
                self.canvas.line(
                    (x + cos * from, y + sin * from),
                    (x + cos * to, y + sin * to),
                    3.0 * s,
                    sun,
                );
            }
        };
        let puff = |x: f32, y: f32, w: f32| self.canvas.cloud(x - w / 2.0, y - w * 0.04, w, cloud);
        match sky {
            Sky::Clear => return light(x, y, 20.0 * s),
            Sky::Partly => {
                light(x + 9.0 * s, y - 8.0 * s, 15.0 * s);
                puff(x - 3.0 * s, y + 5.0 * s, 42.0 * s);
                return;
            }
            Sky::Cloudy => {
                puff(x + 9.0 * s, y - 4.0 * s, 32.0 * s);
                puff(x - 3.0 * s, y + 5.0 * s, 44.0 * s);
                return;
            }
            _ => puff(x, y - 5.0 * s, 46.0 * s),
        }
        let line = |dx: f32, dy: f32, ex: f32, ey: f32, color: Color| {
            self.canvas.line((x + dx * s, y + dy * s), (x + ex * s, y + ey * s), 3.0 * s, color);
        };
        match sky {
            Sky::Rain => {
                for dx in [-12.0, 0.0, 12.0] {
                    line(dx, 12.0, dx - 3.0, 20.0, drop);
                }
            }
            Sky::Snow => {
                for (dx, dy) in [(-13.0, 13.0), (0.0, 18.0), (13.0, 13.0)] {
                    self.canvas.circle(
                        x + dx * s,
                        y + dy * s,
                        2.8 * s,
                        self.strong(Color::rgb(170, 205, 240)),
                    );
                }
            }
            Sky::Fog => {
                line(-18.0, 13.0, 14.0, 13.0, cloud);
                line(-12.0, 20.0, 18.0, 20.0, cloud);
            }
            _ => {
                let bolt = mochi_design::shape::Path::start(x + 2.0 * s, y + 6.0 * s)
                    .to(x - 7.0 * s, y + 17.0 * s)
                    .to(x - 0.5 * s, y + 17.0 * s)
                    .to(x - 4.0 * s, y + 26.0 * s)
                    .to(x + 8.0 * s, y + 13.0 * s)
                    .to(x + 1.5 * s, y + 13.0 * s)
                    .close();
                self.canvas.fill_shape(&Shape::Path(bolt), sun);
            }
        }
    }

    /// White on a dark panel; on a light one it has to be darker.
    fn cloud_color(&self) -> Color {
        let panel = self.design.theme.color.surface_raised;
        if panel.luminance() > 0.4 { Color::rgb(158, 178, 206) } else { Color::rgb(226, 234, 247) }
    }

    pub(super) fn network(&self, pc: &Pc) {
        self.two_lines(pc, "Network", ["received", "sent"], [&pc.down, &pc.up]);
    }

    pub(super) fn processor(&self, pc: &Pc) {
        self.label("Processor");
        let now = pc.busy.back().copied().unwrap_or(0.0);
        self.at_right(&format!("{:.0} %", now * 100.0));
        let color = self.pair().0;
        let area = Rect::new(self.card.x + 18.0, self.card.y + 38.0, self.card.w - 36.0, 46.0);
        for y in [area.y, area.bottom()] {
            self.canvas.fill(Rect::new(area.x, y - 0.5, area.w, 1.0), 0.0, self.ink.fade(0.28));
        }
        self.graph(area, &pc.busy.iter().copied().collect::<Vec<_>>(), color);
        let count = pc.cores.len().max(1) as f32;
        let gap = if count > 20.0 { 2.0 } else { 4.0 };
        let (left, width) = (area.x, area.w);
        let each = (width - gap * (count - 1.0)) / count;
        // One column for each core.
        for (index, core) in pc.cores.iter().enumerate() {
            let full = Rect::new(left + (each + gap) * index as f32, self.card.y + 94.0, each, 30.0);
            self.canvas.fill(Rect { y: full.bottom() - 1.0, h: 1.0, ..full }, 0.0, self.ink.fade(0.35));
            let h = full.h * core;
            self.canvas.fill(Rect { y: full.bottom() - h, h, ..full }, 0.0, color);
        }
        let below = Rect::new(left, self.card.y + 128.0, width, 16.0);
        let cores = format!("{} cores now", pc.cores.len());
        self.canvas.text(below, &cores, Text::Caption, self.quiet, Align::Left);
        self.canvas.text(below, &format!("line: {}", pc.window()), Text::Caption, self.quiet, Align::Right);
    }

    pub(super) fn drives(&self, drives: &[Drive]) {
        self.label("Drives");
        let shown = drives.len().clamp(1, 3) as f32;
        let row = 108.0 / shown;
        for (index, drive) in drives.iter().take(3).enumerate() {
            let y = self.card.y + 36.0 + row * (index as f32 + 0.5) - 14.0;
            let part = drive.used as f32 / drive.total as f32;
            let line = Rect::new(self.card.x + 18.0, y - 6.0, self.card.w - 36.0, 18.0);
            self.canvas.text(line, &format!("{}:", drive.letter), Text::Label, self.ink, Align::Left);
            let free =
                format!("{} free of {}", bytes((drive.total - drive.used) as f64), bytes(drive.total as f64));
            self.canvas.text(line, &free, Text::Caption, self.quiet, Align::Right);
            let color = match load_tone(part) {
                Tone::Danger | Tone::Warning => self.status(load_tone(part)),
                _ => self.accent(),
            };
            self.bar(Rect { y: y + 16.0, h: 9.0, ..line }, part, self.strong(color));
        }
    }

    pub(super) fn sound(&self, bands: &Bands) -> Next {
        let (left, width) = (self.card.x + 18.0, self.card.w - 36.0);
        let foot = self.card.bottom() - 22.0;
        let step = width / BANDS as f32;
        let color = self.pair().0;
        self.canvas.fill(Rect::new(left, foot, width, 1.0), 0.0, self.ink.fade(0.4));
        for (index, band) in bands.iter().enumerate() {
            let h = band * (self.card.h - 44.0);
            self.canvas.fill(Rect::new(left + step * index as f32, foot - h, step - 2.0, h), 0.0, color);
        }
        if bands.iter().any(|band| *band > 0.0) {
            return Next::After(0.03);
        }
        self.canvas.text(
            Rect::new(left, foot - 26.0, width, 20.0),
            "Waiting for a sound",
            Text::Caption,
            self.quiet,
            Align::Left,
        );
        Next::After(0.25)
    }

    pub(super) fn note(&self, text: &str, touch: &mut Touch) {
        let edit = Action::Edit(Widget::Note);
        if text.trim().is_empty() {
            return self.empty(touch, Icon::Note, "Something to remember?", "Write a note", edit);
        }
        let room = Rect::new(self.card.x + 18.0, self.card.y + 16.0, self.card.w - 62.0, self.card.h - 32.0);
        // A short note can be large.
        let style = [Text::Title, Text::Heading, Text::Body]
            .into_iter()
            .find(|style| self.canvas.text_height(text, *style, room.w) <= room.h)
            .unwrap_or(Text::Caption);
        self.canvas.clipped(room, || {
            self.canvas.paragraph(room.x, room.y, room.w, text, style, self.ink);
        });
        self.small(touch, Icon::Brush, self.card.right() - 24.0, self.card.y + 24.0, edit);
    }

    pub(super) fn tasks(&self, tasks: &[Task], touch: &mut Touch) {
        let edit = Action::Edit(Widget::Tasks);
        if tasks.is_empty() {
            return self.empty(touch, Icon::Check, "What would you like to do?", "Make a list", edit);
        }
        let done = tasks.iter().filter(|task| task.done).count();
        let head = Rect::new(self.card.x + 20.0, self.card.y + 16.0, self.card.w - 70.0, 24.0);
        self.canvas.text(
            head,
            &format!("{done} of {} done", tasks.len()),
            Text::Heading,
            self.ink,
            Align::Left,
        );
        self.small(touch, Icon::Brush, self.card.right() - 28.0, self.card.y + 28.0, edit);
        let line = Rect::new(self.card.x + 20.0, self.card.y + 50.0, self.card.w - 40.0, 7.0);
        self.bar(line, done as f32 / tasks.len() as f32, self.strong(self.accent()));
        let row = 32.0;
        let room = ((self.card.bottom() - line.bottom() - 18.0) / row) as usize;
        // What is left to do comes first.
        let order =
            (0..tasks.len()).filter(|i| !tasks[*i].done).chain((0..tasks.len()).filter(|i| tasks[*i].done));
        for (place, index) in order.take(room).enumerate() {
            let task = &tasks[index];
            let y = line.bottom() + 10.0 + row * place as f32;
            let rect = Rect::new(self.card.x + 12.0, y, self.card.w - 24.0, row);
            let state = touch.target(rect, Action::Task(index));
            self.canvas.fill(rect, 0.0, self.ink.fade(0.06 * state.hover));
            let tick = Rect::new(rect.x + 8.0, y + 6.0, 20.0, 20.0);
            if task.done {
                self.canvas.fill(tick, 0.0, self.ink);
                let ink = self.design.theme.color.surface_raised;
                self.canvas.icon(Icon::Check, tick.x + 10.0, tick.y + 10.0, 15.0, ink, ink, IconStyle::Line);
            } else {
                self.canvas.outline(tick, 0.0, 1.4, self.ink.fade(0.75));
            }
            let words = Rect::new(tick.right() + 12.0, y, rect.right() - tick.right() - 20.0, row);
            let ink = if task.done { self.quiet.fade(0.8) } else { self.ink };
            self.canvas.text(words, &task.text, Text::Body, ink, Align::Left);
            if task.done {
                let width = self.canvas.measure(&task.text, Text::Body).min(words.w);
                let y = y + row / 2.0 + 1.0;
                self.canvas.line((words.x, y), (words.x + width, y), 1.2, ink);
            }
        }
    }

    pub(super) fn countdown(&self, own: &Own, now: &Now) {
        let today = days_since_1970(now.year, now.month, now.day);
        let (name, day) = match own.event_day {
            Some((year, month, day)) => (own.event.as_str(), days_since_1970(year, month, day)),
            None => ("New Year", days_since_1970(now.year + 1, 1, 1)),
        };
        let (x, y) = self.middle();
        let left = day - today;
        let size = if left.abs() > 9999 { 38.0 } else { 56.0 };
        self.big(&left.abs().to_string(), size, x, y - 22.0, Align::Center);
        let words = match left {
            0 => "It is today",
            1 => "day to go",
            -1 => "day ago",
            2.. => "days to go",
            _ => "days ago",
        };
        let below = Rect::new(self.card.x + 10.0, y + 14.0, self.card.w - 20.0, 18.0);
        self.canvas.text(below, words, Text::Label, self.quiet, Align::Center);
        let name = if name.trim().is_empty() { "The big day" } else { name };
        self.canvas.text(
            Rect { y: y + 38.0, h: 22.0, ..below },
            name,
            Text::Heading,
            self.ink,
            Align::Center,
        );
    }

    pub(super) fn world(&self, cities: &[CityTime]) {
        let column = (self.card.w - 16.0) / cities.len().max(1) as f32;
        for (index, city) in cities.iter().enumerate() {
            let x = self.card.x + 8.0 + column * (index as f32 + 0.5);
            let (y, r) = (self.card.y + 54.0, 36.0);
            // Light by day, dark by night.
            let day = (6..18).contains(&city.hour);
            let (face, hands) = if day {
                (Color::rgb(250, 251, 255), Color::rgb(32, 38, 56))
            } else {
                (Color::rgb(38, 44, 72), Color::rgb(240, 243, 255))
            };
            self.canvas.circle(x, y, r, face);
            self.canvas.ring(x, y, r, 1.5, 1.0, self.ink.fade(0.25));
            let hand = |part: f32, length: f32, width: f32| {
                let (sin, cos) = (part * TAU).sin_cos();
                self.canvas.line((x, y), (x + sin * length, y - cos * length), width, hands);
            };
            let minute = f32::from(city.minute) / 60.0;
            hand((f32::from(city.hour % 12) + minute) / 12.0, r * 0.48, 3.6);
            hand(minute, r * 0.74, 2.4);
            self.canvas.circle(x, y, 3.6, self.strong(self.accent()));
            let name = Rect::new(x - column / 2.0, self.card.y + 98.0, column, 20.0);
            self.canvas.text(name, &city.name, Text::Label, self.ink, Align::Center);
            self.canvas.text(
                Rect { y: name.y + 19.0, ..name },
                &city.text,
                Text::Label,
                self.quiet,
                Align::Center,
            );
        }
    }

    pub(super) fn shortcuts(&self, touch: &mut Touch) {
        let column = (self.card.w - 8.0) / PLACES.len() as f32;
        for (index, (name, icon, _)) in PLACES.into_iter().enumerate() {
            let x = self.card.x + 4.0 + column * (index as f32 + 0.5);
            let y = self.card.y + self.card.h / 2.0 - 12.0;
            let rect = Rect::new(x - column / 2.0 + 2.0, y - 36.0, column - 4.0, 96.0);
            let state = touch.target(rect, Action::Open(index));
            let half = 23.0 + state.hover * 1.5 - state.press * 2.0;
            let tile = Rect::new(x - half, y - half, half * 2.0, half * 2.0);
            let line = Rect::new(tile.x, tile.bottom() - 2.0, tile.w, 2.0);
            self.canvas.fill(line, 0.0, self.ink.fade(0.9 * state.hover));
            self.canvas.icon(icon, x, y, 25.0, self.ink, self.accent(), self.design.icons);
            let below = Rect::new(x - column / 2.0, y + 32.0, column, 18.0);
            self.canvas.text(below, name, Text::Caption, self.ink, Align::Center);
        }
    }

    pub(super) fn photo(&self, view: &View, keep: &mut Keep, touch: &mut Touch, radius: f32) {
        let Some(photo) = &view.photo else {
            let edit = Action::Edit(Widget::Photo);
            let line =
                if view.own.photos.is_empty() { "Your favourite pictures" } else { "No pictures in there" };
            return self.empty(touch, Icon::Image, line, "Choose a folder", edit);
        };
        // The picture is on the graphics card; send it there only once.
        if !keep.photo.as_ref().is_some_and(|(old, _)| Arc::ptr_eq(old, photo)) {
            let made = self.canvas.make_picture(photo.width, photo.height, &photo.data);
            keep.photo = made.map(|made| (photo.clone(), made));
        }
        if let Some((_, picture)) = &keep.photo {
            self.canvas.picture(picture, self.card, radius, 1.0);
        }
        if touch.pointer.is_some() {
            let (x, y) = (self.card.right() - 34.0, self.card.bottom() - 34.0);
            let state = touch.target(Rect::new(x - 17.0, y - 17.0, 34.0, 34.0), Action::NextPhoto);
            self.canvas.circle(x, y, 17.0, Color::BLACK.fade(0.50 + 0.2 * state.hover));
            self.canvas.icon(Icon::Next, x, y, 17.0, Color::WHITE, Color::WHITE, IconStyle::Duotone);
        }
    }

    pub(super) fn words(&self, now: &Now) {
        let (part, hour) = spoken(now.hour, now.minute);
        let x = self.card.x + 22.0;
        let first = Rect::new(x, self.card.y + 18.0, self.card.w - 44.0, 20.0);
        self.canvas.text(first, "It is", Text::Label, self.quiet, Align::Left);
        // Long words in a wide font need to be smaller.
        let width = self.canvas.measure(part, Text::Title) / Text::Title.spec().size;
        let size = (34.0f32).min((self.card.w - 40.0) / (width * 1.06));
        self.big(part, size, x, self.card.y + 64.0, Align::Left);
        let made =
            self.canvas.try_make(|| self.res.block(hour, 44.0, 9999.0, &self.design.font, Align::Left));
        if let Some(block) = made {
            let color = self.accent().readable_on(&[self.design.theme.color.surface_raised], 4.5);
            self.canvas.block(&block, x, self.card.y + 108.0 - block.height / 2.0, color);
        }
    }

    pub(super) fn progress(&self, now: &Now) {
        let names = ["Today".to_owned(), now.month_name.clone(), now.year.to_string()];
        for (index, (name, part)) in names.iter().zip(passed(now)).enumerate() {
            let y = self.card.y + 16.0 + 44.0 * index as f32;
            let line = Rect::new(self.card.x + 20.0, y, self.card.w - 40.0, 20.0);
            self.canvas.text(line, name, Text::Label, self.ink, Align::Left);
            let percent = format!("{:.0}%", (part * 100.0).floor());
            self.canvas.text(line, &percent, Text::Label, self.quiet, Align::Right);
            let color = [self.accent(), self.design.theme.color.companion, self.accent()][index];
            self.bar(Rect { y: y + 23.0, h: 9.0, ..line }, part, self.strong(color));
        }
    }

    pub(super) fn moon(&self, now: &Now) {
        let age = moon_age(now);
        let (x, y) = self.middle();
        let (y, r) = (y - 14.0, 42.0);
        self.canvas.circle(x, y, r, Color::rgb(58, 64, 92));
        let turn = (age * TAU).cos();
        let steps = 40;
        let edge = |part: f32| {
            let angle = (part - 0.5) * PI;
            (angle.cos() * r, angle.sin() * r)
        };
        // Growing moons are lit on the right, shrinking ones on the left.
        let side = if age < 0.5 { 1.0 } else { -1.0 };
        let (_, top) = edge(0.0);
        let mut lit = mochi_design::shape::Path::start(x, y + top);
        for step in 1..=steps {
            let (half, down) = edge(step as f32 / steps as f32);
            lit = lit.to(x + half * side, y + down);
        }
        for step in (0..steps).rev() {
            let (half, down) = edge(step as f32 / steps as f32);
            lit = lit.to(x + half * side * turn, y + down);
        }
        self.canvas.fill_shape(&Shape::Path(lit.close()), Color::rgb(255, 240, 208));
        for (dx, dy, size) in [(-0.3, -0.25, 0.2), (0.3, 0.3, 0.15), (0.2, -0.45, 0.1), (-0.25, 0.45, 0.12)] {
            self.canvas.circle(x + dx * r, y + dy * r, size * r, Color::rgb(110, 100, 90).fade(0.20));
        }
        let below = Rect::new(self.card.x, self.card.bottom() - 32.0, self.card.w, 20.0);
        self.canvas.text(below, moon_name(age), Text::Label, self.ink, Align::Center);
    }

    pub(super) fn kind_words(&self, now: &Now) {
        let day = days_since_1970(now.year, now.month, now.day).rem_euclid(KIND.len() as i64);
        let line = KIND[day as usize];
        let (x, width) = (self.card.x + 24.0, self.card.w - 48.0);
        let made =
            self.canvas.try_make(|| self.res.block(line, 21.0, width, &self.design.font, Align::Center));
        if let Some(block) = made {
            let y = self.card.y + (self.card.h - block.height) / 2.0;
            self.canvas.block(&block, x, y, self.ink);
        }
    }

    pub(super) fn this_pc(&self, pc: &Pc) {
        let rows = [
            ("System", pc.windows.clone()),
            ("Processor", pc.processor.clone()),
            ("Memory", format!("{} of {}", bytes(pc.memory.0 as f64), bytes(pc.memory.1 as f64))),
            ("On for", duration(pc.on_for)),
        ];
        for (index, (name, value)) in rows.into_iter().enumerate() {
            let y = self.card.y + 14.0 + 33.0 * index as f32;
            let name_rect = Rect::new(self.card.x + 20.0, y, 84.0, 28.0);
            self.canvas.text(name_rect, name, Text::Label, self.quiet, Align::Left);
            let value_rect = Rect::new(self.card.x + 106.0, y, self.card.w - 124.0, 28.0);
            self.canvas.text(value_rect, &value, Text::Label, self.ink, Align::Left);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(year: u16, month: u16, day: u16, hour: u16, minute: u16) -> Now {
        Now { year, month, day, hour, minute, ..Default::default() }
    }

    #[test]
    fn the_moon_is_where_the_almanac_says() {
        // Full moons of 2024 and 2025, and new moons of both years.
        for (year, month, day) in [(2024, 1, 25), (2024, 9, 18), (2025, 3, 14), (2025, 11, 5)] {
            assert_eq!(
                moon_name(moon_age(&at(year, month, day, 12, 0))),
                "Full moon",
                "{year}-{month}-{day}"
            );
        }
        for (year, month, day) in [(2024, 4, 8), (2025, 1, 29), (2025, 9, 21)] {
            assert_eq!(moon_name(moon_age(&at(year, month, day, 12, 0))), "New moon", "{year}-{month}-{day}");
        }
    }

    #[test]
    fn the_time_is_spoken_like_people_say_it() {
        assert_eq!(spoken(10, 24), ("twenty-five past", "ten"));
        assert_eq!(spoken(10, 0), ("exactly", "ten"));
        assert_eq!(spoken(23, 45), ("quarter to", "twelve"));
        assert_eq!(spoken(12, 58), ("exactly", "one"));
        assert_eq!(spoken(0, 30), ("half past", "twelve"));
        assert_eq!(spoken(0, 32), ("half past", "twelve"));
    }

    #[test]
    fn scales_end_at_round_amounts_above_every_value() {
        let (kb, mb) = (1024.0, 1024.0 * 1024.0);
        assert_eq!(round_top(0.0), 50.0 * kb);
        assert_eq!(round_top(60.0 * kb), 100.0 * kb);
        assert_eq!(round_top(1.4 * mb), 2.0 * mb);
        assert_eq!(round_top(700.0 * kb), mb);
        for value in [1e3, 7e4, 9.9e5, 3e6, 8e7, 4e9] {
            assert!(round_top(value) >= value);
        }
    }

    #[test]
    fn progress_starts_and_ends_where_it_should() {
        assert_eq!(passed(&at(2026, 1, 1, 0, 0)), [0.0; 3]);
        assert!(passed(&at(2026, 12, 31, 23, 59)).iter().all(|part| (0.999..1.0).contains(part)));
        assert_eq!((duration(59), duration(3 * 86_400 + 7200)), ("0 min".into(), "3 days 2 h".into()));
    }
}
