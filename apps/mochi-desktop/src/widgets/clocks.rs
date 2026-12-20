//! Ten more ways to show the time.

use std::f32::consts::TAU;

use mochi_design::shape::{Path, Point, Shape};
use mochi_paint::Lettering;

use super::*;

/// Digits made of dots, five wide and seven high. Each row is five bits.
const DIGITS: [[u8; 7]; 10] = [
    [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
    [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
    [0b01110, 0b10001, 0b00001, 0b00110, 0b01000, 0b10000, 0b11111],
    [0b01110, 0b10001, 0b00001, 0b00110, 0b00001, 0b10001, 0b01110],
    [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
    [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
    [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
    [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
    [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
    [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
];

/// The name of the weekday, from the date in the person's language.
fn weekday(now: &Now) -> &str {
    now.date.split_whitespace().next().unwrap_or_default().trim_end_matches(',')
}

/// How far the short and the long hand are, from 0 to 1.
fn hands(now: &Now) -> (f32, f32) {
    let minutes = f32::from(now.minute) / 60.0;
    ((f32::from(now.hour % 12) + minutes) / 12.0, minutes)
}

impl Pen<'_> {
    /// One line in any lettering, centred on `y`. Returns where it begins and how wide it is.
    pub(super) fn sign(
        &self,
        text: &str,
        how: &Lettering,
        (x, y): (f32, f32),
        align: Align,
        color: Color,
    ) -> Rect {
        let Some(block) = self.canvas.try_make(|| self.res.letters(text, how)) else {
            return Rect::new(x, y, 0.0, 0.0);
        };
        let left = match align {
            Align::Left => x,
            Align::Center => x - block.width / 2.0,
            Align::Right => x - block.width,
        };
        self.canvas.block(&block, left, y - block.height / 2.0, color);
        Rect::new(left, y - block.height / 2.0, block.width, block.height)
    }

    /// The same, in smaller letters if it would be wider than `most`.
    pub(super) fn fitting(&self, text: &str, how: Lettering, most: f32) -> f32 {
        let width = self.canvas.try_make(|| self.res.letters(text, &how)).map_or(0.0, |b| b.width);
        if width > most { how.size * most / width } else { how.size }
    }

    /// The two colours of the theme, as far as they stand out from the panel.
    pub(super) fn pair(&self) -> (Color, Color) {
        (self.strong(self.accent()), self.strong(self.design.theme.color.companion))
    }

    /// A part of a ring that runs from one colour of the theme to the other.
    pub(super) fn arc(&self, (x, y): (f32, f32), radius: f32, width: f32, part: f32, colors: (Color, Color)) {
        self.canvas.ring(x, y, radius, width, 1.0, self.ink.fade(0.12));
        let part = part.clamp(0.0, 1.0);
        if part > 0.004 {
            let arc = Path::arc(Point(x, y), radius, radius, -90.0, 359.9 * part);
            let stops = [(0.0, colors.0), (1.0, colors.1)];
            let (from, to) = ((x + radius, y - radius), (x - radius, y + radius));
            self.canvas.gradient_stroke(&Shape::Path(arc), width, &stops, from, to);
        }
    }

    /// Tall thin numbers, with the weekday written across them.
    pub(super) fn slim(&self, now: &Now) {
        let (x, y) = self.middle();
        let thin = Lettering { font: "Bahnschrift", size: 124.0, weight: 300, narrow: true, spacing: 1.0 };
        let (hour, minute) = now.parts();
        self.sign(&format!("{hour}:{minute}"), &thin, (x, y - 6.0), Align::Center, self.ink);
        let pen = Lettering { font: "Segoe Script", size: 30.0, weight: 400, narrow: false, spacing: 0.0 };
        let name = weekday(now);
        let size = self.fitting(name, pen, self.card.w - 40.0);
        let below = (x + 12.0, self.card.bottom() - 28.0);
        self.sign(name, &Lettering { size, ..pen }, below, Align::Center, self.pair().0);
    }

    /// The number of the day, very large and pale, behind its name.
    pub(super) fn big_day(&self, now: &Now) {
        let heavy = Lettering { font: "Bahnschrift", size: 168.0, weight: 700, narrow: false, spacing: -6.0 };
        let (_, y) = self.middle();
        self.canvas.clipped(self.card, || {
            let place = (self.card.right() - 16.0, y - 4.0);
            self.sign(&now.day.to_string(), &heavy, place, Align::Right, self.ink.fade(0.13));
        });
        let left = self.card.x + 22.0;
        let name = weekday(now).to_uppercase();
        let letters = Lettering { font: "Bahnschrift", size: 38.0, weight: 600, narrow: false, spacing: 1.0 };
        let size = self.fitting(&name, letters, self.card.w - 44.0);
        let line = Lettering { size, ..letters };
        self.sign(&name, &line, (left, y - 20.0), Align::Left, self.ink);
        let month = Rect::new(left, y + 6.0, self.card.w - 44.0, 24.0);
        self.canvas.text(
            month,
            &format!("{} {}", now.day, now.month_name),
            Text::Heading,
            self.quiet,
            Align::Left,
        );
        let below = Rect { y: y + 32.0, ..month };
        self.canvas.text(below, &now.time, Text::Heading, self.pair().0, Align::Left);
    }

    /// Hours, minutes and the whole day as three rings.
    pub(super) fn rings(&self, now: &Now) {
        let at = self.middle();
        let (one, two) = self.pair();
        let (hour, minute) = hands(now);
        let day = (f32::from(now.hour) + minute) / 24.0;
        self.arc(at, 63.0, 8.0, minute, (one, two));
        self.arc(at, 50.0, 8.0, hour, (two, one));
        self.arc(at, 37.0, 8.0, day, (one.mix(two, 0.5), one));
        let (hour, minute) = now.parts();
        let text = Lettering { font: "Bahnschrift", size: 21.0, weight: 600, narrow: false, spacing: 0.0 };
        self.sign(&format!("{hour}:{minute}"), &text, at, Align::Center, self.ink);
    }

    /// Sixty fine lines. Those that are over have the colours of the theme.
    pub(super) fn ticks(&self, now: &Now) {
        let (x, y) = self.middle();
        let (one, two) = self.pair();
        for tick in 0..60u16 {
            let angle = f32::from(tick) * TAU / 60.0;
            let (dx, dy) = (angle.sin(), -angle.cos());
            let (from, to) = (if tick % 5 == 0 { 54.0 } else { 59.0 }, 67.0);
            let over = tick <= now.minute;
            let color = if over { one.mix(two, f32::from(tick) / 60.0) } else { self.ink.fade(0.20) };
            let width = if over { 2.6 } else { 1.6 };
            self.canvas.line((x + dx * from, y + dy * from), (x + dx * to, y + dy * to), width, color);
        }
        let (hour, minute) = now.parts();
        let text = Lettering { font: "Bahnschrift", size: 31.0, weight: 400, narrow: true, spacing: 0.5 };
        self.sign(&format!("{hour}:{minute}"), &text, (x, y - 6.0), Align::Center, self.ink);
        let below = Rect::new(x - 40.0, y + 12.0, 80.0, 18.0);
        let name: String = weekday(now).chars().take(3).collect();
        self.canvas.text(below, &name, Text::Caption, self.quiet, Align::Center);
    }

    /// Two cards, like the boards at old stations.
    pub(super) fn flip(&self, now: &Now) {
        let (x, y) = self.middle();
        let (w, h) = (134.0, 118.0);
        let (hour, minute) = now.parts();
        let panel = self.design.theme.color.surface_raised;
        let dark = panel.luminance() < 0.3;
        // The boards stand out from the panel on both kinds of theme.
        let board =
            if dark { panel.mix(Color::WHITE, 0.13) } else { panel.mix(Color::rgb(32, 38, 56), 0.90) };
        let ink = Color::WHITE.readable_on(&[board], 7.0);
        let how = Lettering { font: "Bahnschrift", size: 98.0, weight: 700, narrow: true, spacing: 0.0 };
        for (text, left) in [(hour, x - w - 5.0), (minute, x + 5.0)] {
            let card = Rect::new(left, y - h / 2.0, w, h);
            self.canvas.fill(card, 14.0, board);
            let light = [(0.0, Color::WHITE.fade(0.14)), (1.0, Color::WHITE.fade(0.02))];
            let upper = Rect { h: h / 2.0, ..card };
            self.canvas.clipped(upper, || {
                self.canvas.gradient(card, 14.0, &light, (0.0, upper.y), (0.0, upper.bottom()));
            });
            self.sign(&text, &how, (left + w / 2.0, y + 2.0), Align::Center, ink);
            self.canvas.fill(Rect::new(left, y - 1.2, w, 2.4), 0.0, board.mix(Color::BLACK, 0.55));
            for side in [left, left + w - 5.0] {
                self.canvas.fill(Rect::new(side, y - 8.0, 5.0, 16.0), 2.0, board.mix(Color::BLACK, 0.45));
            }
        }
    }

    /// Small lamps, some of them lit.
    pub(super) fn dots(&self, now: &Now) {
        let (hour, minute) = now.parts();
        let text: Vec<char> = format!("{hour:0>2}:{minute}").chars().collect();
        let (one, two) = self.pair();
        let columns = text.iter().map(|c| if *c == ':' { 2 } else { 6 }).sum::<usize>() - 1;
        let step = ((self.card.w - 36.0) / columns as f32).min(13.0);
        let (x, y) = self.middle();
        let left = x - step * (columns - 1) as f32 / 2.0;
        let top = y - step * 3.0;
        let mut column = 0;
        for letter in text {
            let digit = letter.to_digit(10).map(|digit| DIGITS[digit as usize]);
            let wide = if digit.is_some() { 5 } else { 1 };
            for dx in 0..wide {
                for dy in 0..7usize {
                    let lit = digit.map_or(dy == 2 || dy == 4, |rows| rows[dy] >> (4 - dx) & 1 == 1);
                    if digit.is_none() && !lit {
                        continue;
                    }
                    let place = (left + step * (column + dx) as f32, top + step * dy as f32);
                    let color = if lit {
                        one.mix(two, (column + dx) as f32 / columns as f32)
                    } else {
                        self.ink.fade(0.09)
                    };
                    self.canvas.circle(place.0, place.1, step * 0.38, color);
                }
            }
            column += wide + 1;
        }
    }

    /// Much air between the letters, and one fine line.
    pub(super) fn spaced(&self, now: &Now) {
        let (x, y) = self.middle();
        let most = self.card.w - 48.0;
        let name = weekday(now).to_uppercase();
        let wide =
            Lettering { font: "Segoe UI Light", size: 36.0, weight: 300, narrow: false, spacing: 12.0 };
        // Smaller letters get less air too.
        let size = self.fitting(&name, wide, most);
        let line = Lettering { size, spacing: 12.0 * size / wide.size, ..wide };
        self.sign(&name, &line, (x, y - 28.0), Align::Center, self.ink);
        let (one, two) = self.pair();
        let rule = Rect::new(x - 70.0, y + 1.0, 140.0, 1.6);
        let stops = [(0.0, one.fade(0.0)), (0.3, one), (0.7, two), (1.0, two.fade(0.0))];
        self.canvas.gradient(rule, 0.8, &stops, (rule.x, 0.0), (rule.right(), 0.0));
        let below = format!("{}   ·   {} {}", now.time, now.day, now.month_name);
        let small = Lettering { font: "Segoe UI", size: 16.0, weight: 400, narrow: false, spacing: 2.5 };
        let size = self.fitting(&below, small, most);
        self.sign(&below, &Lettering { size, ..small }, (x, y + 30.0), Align::Center, self.quiet);
    }

    /// Round, heavy numbers filled with a gradient.
    pub(super) fn colour(&self, now: &Now) {
        let (x, y) = self.middle();
        let (one, two) = self.pair();
        let (hour, minute) = now.parts();
        let how = Lettering { font: "Segoe UI Black", size: 92.0, weight: 900, narrow: false, spacing: -3.0 };
        let text = format!("{hour}:{minute}");
        let size = self.fitting(&text, how, self.card.w - 36.0);
        if let Some(block) = self.canvas.try_make(|| self.res.letters(&text, &Lettering { size, ..how })) {
            let (left, top) = (x - block.width / 2.0, y - 16.0 - block.height / 2.0);
            let stops = [(0.0, one), (0.55, two), (1.0, one.mix(two, 0.4))];
            let to = (left + block.width, top + block.height);
            self.canvas.gradient_block(&block, left, top, &stops, (left, top), to);
        }
        let below = Rect::new(self.card.x + 16.0, self.card.bottom() - 40.0, self.card.w - 32.0, 22.0);
        self.canvas.text(below, &now.date, Text::Label, self.quiet, Align::Center);
    }

    /// Hours above minutes, as large as the card allows.
    pub(super) fn stack(&self, now: &Now) {
        let (x, _) = self.middle();
        let (hour, minute) = now.parts();
        let how = Lettering { font: "Bahnschrift", size: 124.0, weight: 700, narrow: false, spacing: -4.0 };
        let (one, _) = self.pair();
        self.sign(&format!("{hour:0>2}"), &how, (x, self.card.y + 86.0), Align::Center, self.ink);
        self.sign(&minute, &how, (x, self.card.y + 190.0), Align::Center, one);
        let name = Rect::new(self.card.x + 10.0, self.card.bottom() - 58.0, self.card.w - 20.0, 22.0);
        self.canvas.text(name, weekday(now), Text::Heading, self.ink, Align::Center);
        let date = format!("{} {}", now.day, now.month_name);
        let below = Rect { y: name.y + 22.0, h: 18.0, ..name };
        self.canvas.text(below, &date, Text::Caption, self.quiet, Align::Center);
    }

    /// The hour and the minute travel around a small sun.
    pub(super) fn orbit(&self, now: &Now) {
        let (x, y) = self.middle();
        let (one, two) = self.pair();
        let (hour, minute) = hands(now);
        for radius in [36.0, 61.0] {
            self.canvas.ring(x, y, radius, 1.2, 1.0, self.ink.fade(0.28));
        }
        let at = |part: f32, radius: f32| {
            let angle = part * TAU;
            (x + angle.sin() * radius, y - angle.cos() * radius)
        };
        // Short marks at twelve, three, six and nine make it readable as a clock.
        for quarter in 0..4u8 {
            let (from, to) = (at(f32::from(quarter) / 4.0, 66.0), at(f32::from(quarter) / 4.0, 70.0));
            self.canvas.line(from, to, 2.0, self.ink.fade(0.6));
        }
        self.canvas.light(x, y, 24.0, one.fade(0.45));
        self.canvas.circle(x, y, 8.0, one);
        let (hx, hy) = at(hour, 36.0);
        self.canvas.circle(hx, hy, 10.0, self.ink);
        let (mx, my) = at(minute, 61.0);
        self.canvas.circle(mx, my, 7.0, two);
        self.canvas.circle(mx + 1.8, my - 1.8, 2.2, Color::WHITE.fade(0.6));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_digit_fits_its_dots_and_differs_from_the_others() {
        for (index, digit) in DIGITS.iter().enumerate() {
            assert!(digit.iter().all(|row| *row < 32 && *row > 0));
            assert!(DIGITS.iter().skip(index + 1).all(|other| other != digit));
        }
    }

    #[test]
    fn hands_point_where_a_clock_would() {
        let now = Now { hour: 15, minute: 30, ..Default::default() };
        assert_eq!(hands(&now), (3.5 / 12.0, 0.5));
        let now = Now { date: "Sunday 20 December".into(), ..Default::default() };
        assert_eq!(weekday(&now), "Sunday");
    }
}
