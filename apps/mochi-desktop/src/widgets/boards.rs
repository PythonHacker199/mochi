//! Weeks, months and years, gauges, and two larger ways to show music.

use std::f32::consts::PI;

use mochi_design::shape::{Path, Shape};
use mochi_paint::Lettering;

use super::more::PLACES;
use super::*;
use crate::facts::days_since_1970;
use crate::sound::BANDS;

/// A hexagon that stands on one corner.
fn hexagon(x: f32, y: f32, r: f32) -> Path {
    let corner = |i: u8| {
        let angle = (f32::from(i) * 60.0 - 90.0).to_radians();
        (x + angle.cos() * r, y + angle.sin() * r)
    };
    let mut path = Path::start(corner(0).0, corner(0).1);
    for i in 1..6 {
        path = path.to(corner(i).0, corner(i).1);
    }
    path.close()
}

/// The days of each month of a year.
fn months(year: u16) -> [u16; 12] {
    std::array::from_fn(|month| Now { year, month: month as u16 + 1, ..Default::default() }.days_in_month())
}

impl Pen<'_> {
    pub(super) fn week(&self, now: &Now) {
        let (left, width) = (self.card.x + 14.0, self.card.w - 28.0);
        let head = Rect::new(left + 6.0, self.card.y + 16.0, width - 12.0, 22.0);
        self.canvas.text(head, &now.month_name, Text::Heading, self.ink, Align::Left);
        self.canvas.text(head, &now.time, Text::Heading, self.quiet, Align::Right);
        let column = width / 7.0;
        let (one, two) = self.pair();
        for (index, (weekday, day, today)) in now.week().into_iter().enumerate() {
            let cell = Rect::new(left + column * index as f32 + 2.0, self.card.y + 54.0, column - 4.0, 84.0);
            let mut ink = self.ink;
            if today {
                let stops = [(0.0, one), (1.0, two)];
                self.canvas.gradient(cell, 14.0, &stops, (cell.x, cell.y), (cell.right(), cell.bottom()));
                // Whatever is more readable on both ends of the gradient.
                let least = |ink: Color| ink.contrast(one).min(ink.contrast(two));
                let (light, dark) = (Color::WHITE, Color::rgb(24, 28, 42));
                ink = if least(light) >= least(dark) { light } else { dark };
            } else {
                self.canvas.fill(cell, 14.0, self.ink.fade(0.06));
            }
            let name: String = now.days[weekday].chars().take(2).collect();
            let above = Rect { y: cell.y + 14.0, h: 18.0, ..cell };
            self.canvas.text(above, &name, Text::Caption, ink, Align::Center);
            let number = Rect { y: cell.y + 40.0, h: 24.0, ..cell };
            self.canvas.text(number, &day.to_string(), Text::Heading, ink, Align::Center);
        }
    }

    pub(super) fn month(&self, now: &Now) {
        let (left, width) = (self.card.x + 18.0, self.card.w - 36.0);
        let head = Rect::new(left + 8.0, self.card.y + 18.0, width - 16.0, 30.0);
        self.canvas.text(head, &now.month_name, Text::Title, self.ink, Align::Left);
        self.canvas.text(head, &now.year.to_string(), Text::Title, self.quiet, Align::Right);
        let lines = (now.blanks() + now.days_in_month()).div_ceil(7);
        let (column, top) = (width / 7.0, self.card.y + 88.0);
        let row = (self.card.bottom() - 14.0 - top) / f32::from(lines);
        let cell = |place: u16, y: f32, h: f32| Rect::new(left + column * f32::from(place), y, column, h);
        for place in 0..7 {
            let name: String = now.days[usize::from((place + now.first_day) % 7)].chars().take(2).collect();
            let at = cell(place, self.card.y + 60.0, 20.0);
            self.canvas.text(at, &name, Text::Caption, self.quiet, Align::Center);
        }
        for day in 1..=now.days_in_month() {
            let at = day - 1 + now.blanks();
            let rect = cell(at % 7, top + row * f32::from(at / 7), row);
            if day == now.day {
                let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
                self.canvas.circle(x, y, 16.0, self.accent());
            }
            let weekend = (at + now.first_day) % 7 >= 5;
            let color = match (day == now.day, weekend) {
                (true, _) => self.design.on_accent,
                (_, true) => self.quiet,
                _ => self.ink,
            };
            self.canvas.text(rect, &day.to_string(), Text::Label, color, Align::Center);
        }
    }

    /// One dot for each day, one row for each month.
    pub(super) fn year_dots(&self, now: &Now) {
        let months = months(now.year);
        let (one, two) = self.pair();
        let (left, top) = (self.card.x + 20.0, self.card.y + 18.0);
        let (step, row) = ((self.card.w - 40.0) / 30.0, 8.6);
        for (index, days) in months.into_iter().enumerate() {
            let month = index as u16 + 1;
            for day in 1..=days {
                let at = (left + step * f32::from(day - 1), top + row * index as f32);
                let over = (month, day) < (now.month, now.day);
                if (month, day) == (now.month, now.day) {
                    self.canvas.circle(at.0, at.1, 4.6, two);
                } else {
                    let color = if over { one } else { self.ink.fade(0.20) };
                    self.canvas.circle(at.0, at.1, 2.5, color);
                }
            }
        }
        let first = days_since_1970(now.year, 1, 1);
        let today = days_since_1970(now.year, now.month, now.day) - first + 1;
        let all: u16 = months.iter().sum();
        let below = Rect::new(left - 2.0, self.card.bottom() - 32.0, self.card.w - 36.0, 20.0);
        self.canvas.text(below, &now.year.to_string(), Text::Label, self.ink, Align::Left);
        self.canvas.text(below, &format!("Day {today} of {all}"), Text::Label, self.quiet, Align::Right);
    }

    /// A tall column with the most useful things.
    pub(super) fn sidebar(&self, view: &View) {
        let now = view.now;
        let (x, left) = (self.middle().0, self.card.x + 18.0);
        let width = self.card.w - 36.0;
        let (hour, minute) = now.parts();
        let thin = Lettering { font: "Bahnschrift", size: 66.0, weight: 350, narrow: true, spacing: 1.0 };
        self.sign(&format!("{hour}:{minute}"), &thin, (x, self.card.y + 56.0), Align::Center, self.ink);
        let line = |y: f32, text: &str, style, color, align| {
            self.canvas.text(Rect::new(left, self.card.y + y, width, 20.0), text, style, color, align);
        };
        let (day, rest) = now.date.split_once(' ').unwrap_or((now.date.as_str(), ""));
        line(96.0, day, Text::Heading, self.ink, Align::Center);
        line(118.0, rest, Text::Caption, self.quiet, Align::Center);
        let rule = |y: f32| {
            self.canvas.fill(Rect::new(left, self.card.y + y, width, 1.0), 0.0, self.ink.fade(0.16));
        };
        rule(152.0);
        match &view.weather {
            Report::Found(sky) => {
                self.sky(sky.sky, sky.night, left + 26.0, self.card.y + 190.0, 44.0);
                let place = (left + 60.0, self.card.y + 188.0);
                let how =
                    Lettering { font: "Bahnschrift", size: 32.0, weight: 400, narrow: true, spacing: 0.0 };
                self.sign(&format!("{:.0}°", sky.now), &how, place, Align::Left, self.ink);
                line(218.0, sky.sky.label(), Text::Caption, self.quiet, Align::Center);
            }
            _ => {
                let (icon, y) = (self.design.icons, self.card.y + 186.0);
                self.canvas.icon(Icon::Cloud, x, y, 34.0, self.ink, self.accent(), icon);
                line(212.0, now.greeting(), Text::Caption, self.quiet, Align::Center);
            }
        }
        rule(252.0);
        let (one, two) = self.pair();
        let mut rows = vec![("CPU", view.load.cpu), ("Memory", view.load.memory), ("Disk", view.load.disk)];
        rows.extend(view.battery.map(|battery| ("Battery", f32::from(battery.percent) / 100.0)));
        for (index, (name, part)) in rows.into_iter().enumerate() {
            let y = 272.0 + 54.0 * index as f32;
            line(y, name, Text::Label, self.ink, Align::Left);
            line(y, &format!("{:.0}%", part * 100.0), Text::Label, self.quiet, Align::Right);
            let bar = Rect::new(left, self.card.y + y + 25.0, width, 7.0);
            self.canvas.fill(bar, 3.5, self.ink.fade(0.13));
            let full = Rect { w: (width * part.clamp(0.0, 1.0)).max(7.0), ..bar };
            let stops = [(0.0, one), (1.0, two)];
            self.canvas.gradient(full, 3.5, &stops, (bar.x, 0.0), (bar.right(), 0.0));
        }
    }

    /// Hexagons that fill up.
    pub(super) fn hive(&self, view: &View) {
        let (one, two) = self.pair();
        let mut cells = vec![("CPU", view.load.cpu), ("Memory", view.load.memory), ("Disk", view.load.disk)];
        cells.extend(view.battery.map(|battery| ("Battery", f32::from(battery.percent) / 100.0)));
        let r = 44.0;
        // Rows of a honeycomb are offset by half a cell.
        let step = (self.card.w - 28.0) / cells.len() as f32;
        for (index, (name, part)) in cells.into_iter().enumerate() {
            let x = self.card.x + 14.0 + step * (index as f32 + 0.5);
            let y = self.card.y + self.card.h / 2.0 + if index % 2 == 0 { -12.0 } else { 12.0 };
            let shape = Shape::Path(hexagon(x, y, r));
            self.canvas.fill_shape(&shape, self.ink.fade(0.09));
            let top = y + r - r * 2.0 * part.clamp(0.0, 1.0);
            let stops = [(0.0, one.fade(0.75)), (1.0, two.fade(0.75))];
            self.canvas.clipped(Rect::new(x - r, top, r * 2.0, y + r - top), || {
                self.canvas.gradient_shape(&shape, &stops, (x, y - r), (x, y + r));
            });
            self.canvas.stroke_shape(&shape, 2.0, one.mix(two, 0.5));
            // The level moves behind the words, so they get a plate of their own.
            let plate = Rect::new(x - 27.0, y - 19.0, 54.0, 38.0);
            self.canvas.fill(plate, 11.0, self.design.theme.color.surface_raised.fade(0.88));
            let number = Rect { y: y - 18.0, h: 20.0, ..plate };
            self.canvas.text(number, &format!("{:.0}%", part * 100.0), Text::Label, self.ink, Align::Center);
            let below = Rect { y, h: 17.0, ..plate };
            self.canvas.text(below, name, Text::Caption, self.ink, Align::Center);
        }
    }

    /// The whole cover, with the song at its lower edge.
    pub(super) fn album(&self, view: &View, player: &mut Player, touch: &mut Touch, radius: f32) -> Next {
        let Some(playing) = view.playing else { return self.music(view, player, touch, radius) };
        player.take_cover(self.canvas, Some(playing));
        let look = if player.draw_whole(self.canvas, self.card, radius) {
            // White words need a dark ground on any cover.
            let dark = |part| Color::rgb(8, 8, 14).fade(part);
            let stops = [(0.0, dark(0.0)), (0.32, dark(0.10)), (0.62, dark(0.78)), (1.0, dark(0.94))];
            let (top, bottom) = ((0.0, self.card.y), (0.0, self.card.bottom()));
            self.canvas.gradient(self.card, radius, &stops, top, bottom);
            Look::ON_DARK
        } else {
            let look = Look::on_panel(self.design);
            let (x, y) = (self.middle().0, self.card.y + 100.0);
            self.canvas.circle(x, y, 60.0, look.main);
            self.canvas.circle(x, y, 18.0, look.on_main);
            self.canvas.ring(x, y, 42.0, 2.0, 1.0, look.on_main.fade(0.4));
            look
        };
        let (left, right) = (self.card.x + 22.0, self.card.right() - 22.0);
        let title = Rect::new(left, self.card.bottom() - 136.0, right - left, 28.0);
        self.canvas.text(title, &playing.track.title, Text::Title, look.ink, Align::Left);
        let artist = Rect { y: title.bottom() + 1.0, h: 20.0, ..title };
        self.canvas.text(artist, &playing.track.artist, Text::Body, look.ink, Align::Left);
        let line = Rect::new(left, self.card.bottom() - 78.0, right - left, 14.0);
        player.progress(self.canvas, touch, &look, playing, line, false);
        player.controls(self.canvas, touch, &look, playing, self.middle().0, self.card.bottom() - 36.0, 19.0);
        progress_wake(playing)
    }

    /// Half a circle of bars over the time.
    pub(super) fn arch(&self, view: &View) -> Next {
        let (x, y) = (self.middle().0, self.card.bottom() - 34.0);
        let (one, two) = self.pair();
        for (index, band) in view.bands.iter().enumerate() {
            let part = index as f32 / (BANDS - 1) as f32;
            let angle = PI * (1.0 - part);
            let (dx, dy) = (angle.cos(), -angle.sin());
            let (from, to) = (62.0, 64.0 + 34.0 * band);
            let color = one.mix(two, part);
            self.canvas.line((x + dx * from, y + dy * from), (x + dx * to, y + dy * to), 3.4, color);
        }
        let (hour, minute) = view.now.parts();
        let how = Lettering { font: "Bahnschrift", size: 38.0, weight: 400, narrow: true, spacing: 0.5 };
        self.sign(&format!("{hour}:{minute}"), &how, (x, y - 22.0), Align::Center, self.ink);
        let below = Rect::new(self.card.x + 16.0, y + 4.0, self.card.w - 32.0, 20.0);
        self.canvas.text(below, &view.now.date, Text::Caption, self.quiet, Align::Center);
        Next::After(if view.bands.iter().any(|band| *band > 0.0) { 0.033 } else { 0.25 })
    }

    /// The shortcuts as plain words.
    pub(super) fn links(&self, touch: &mut Touch) {
        let half = self.card.w / 2.0 - 16.0;
        for (index, (name, ..)) in PLACES.into_iter().enumerate() {
            let (column, row) = ((index % 2) as f32, (index / 2) as f32);
            let place = Rect::new(
                self.card.x + 16.0 + half * column,
                self.card.y + 15.0 + 43.0 * row,
                half - 6.0,
                40.0,
            );
            let state = touch.target(place, Action::Open(index));
            let (one, two) = self.pair();
            let how =
                Lettering { font: "Segoe UI Light", size: 21.0, weight: 300, narrow: false, spacing: 1.5 };
            let middle = place.y + place.h / 2.0 - 2.0;
            let color = if state.hover > 0.0 { one } else { self.ink };
            let words = self.sign(&name.to_lowercase(), &how, (place.x + 8.0, middle), Align::Left, color);
            let w = if state.hover > 0.0 { words.w } else { 18.0 };
            let line = Rect::new(words.x, place.bottom() - 4.0, w, 2.0);
            let stops = [(0.0, one), (1.0, two)];
            self.canvas.gradient(line, 1.0, &stops, (line.x, 0.0), (line.right(), 0.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_year_has_all_its_days() {
        assert_eq!(months(2026).iter().sum::<u16>(), 365);
        assert_eq!(months(2028).iter().sum::<u16>(), 366);
        assert_eq!(months(2026)[..3], [31, 28, 31]);
    }
}
