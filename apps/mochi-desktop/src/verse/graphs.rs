//! Graphs of what the speakers play. They are built like the scales of an instrument:
//! straight decibels, pitches as the ear orders them, and the time that is shown is
//! written on them. Without a measurement there is an empty scale that says so.

use std::f32::consts::{PI, TAU};

use mochi_design::Color;
use mochi_design::shape::{Path, Shape};
use mochi_paint::{Align, Canvas, Lettering, Rect, Resources};

use super::visuals::smooth;
use crate::sound::{BANDS, FLOOR, Heard, MINUTE, PAST, part_of, place_of};

pub struct Chart<'a> {
    pub canvas: &'a Canvas<'a>,
    pub res: &'a Resources,
    pub at: Rect,
    pub ink: Color,
    pub soft: Color,
    pub accent: Color,
    /// The size of small type on this stage.
    pub small: f32,
    pub heard: Option<&'a Heard>,
}

impl Chart<'_> {
    pub fn label(&self, text: &str, x: f32, y: f32, align: Align, color: Color) {
        let how =
            Lettering { font: "Cascadia Mono", size: self.small, weight: 400, narrow: false, spacing: 0.0 };
        if let Some(block) = self.canvas.try_make(|| self.res.letters(text, &how)) {
            let x = match align {
                Align::Left => x,
                Align::Center => x - block.width / 2.0,
                Align::Right => x - block.width,
            };
            self.canvas.block(&block, x, y, color);
        }
    }

    fn high(&self) -> f32 {
        self.small * 1.35
    }

    fn rule(&self, x: f32, y: f32, w: f32, h: f32, part: f32) {
        self.canvas.fill(Rect::new(x, y, w, h), 0.0, self.ink.fade(part));
    }

    /// Room for the graph itself, with its name above it. Returns `None` if nothing is
    /// measured, after saying so.
    fn field(&self, name: &str, foot: bool) -> (Rect, Option<&Heard>) {
        let high = self.high();
        let roomy = self.at.h > high * 4.0;
        let top = if roomy { high * 1.55 } else { 0.0 };
        let below = if foot && roomy { high * 1.2 } else { 0.0 };
        let field = Rect { y: self.at.y + top, h: (self.at.h - top - below).max(4.0), ..self.at };
        if roomy {
            self.label(name, self.at.x, self.at.y, Align::Left, self.soft);
        }
        if self.heard.is_none() {
            self.rule(field.x, field.bottom() - 1.0, field.w, 1.0, 0.5);
            let y = field.y + (field.h - high) / 2.0;
            self.label("not measured", field.x + field.w / 2.0, y, Align::Center, self.soft);
        }
        (field, self.heard)
    }

    /// The last moment of the sound itself.
    pub fn wave(&self, form: u8) {
        if form == 2 {
            return self.scroll();
        }
        let (field, heard) = self.field("Waveform, 43 ms", false);
        let middle = field.y + field.h / 2.0;
        if self.at.h > self.high() * 4.0 {
            let line = if heard.is_some() { 0.42 } else { 0.0 };
            for (part, y) in [(0.16, field.y), (line, middle), (0.16, field.bottom())] {
                self.rule(field.x, y, field.w, 1.0, part);
            }
        }
        let Some(heard) = heard else { return };
        let step = field.w / (heard.wave.len() - 1) as f32;
        // As large as the music needs, in steps, so that the scale does not breathe.
        let most = heard.wave.iter().fold(0.0f32, |most, v| most.max(v.abs()));
        let scale = [0.125, 0.25, 0.5, 1.0].into_iter().find(|scale| most <= *scale).unwrap_or(1.0);
        if self.at.h > self.high() * 4.0 {
            let text = format!("±{scale}");
            self.label(&text, self.at.right(), self.at.y, Align::Right, self.soft);
        }
        let at = |i: usize, v: f32| (field.x + step * i as f32, middle - v / scale * field.h / 2.0);
        if form == 1 {
            let wide = (field.w / 90.0).max(3.0);
            for index in 0..90usize {
                let from = index * heard.wave.len() / 90;
                let to = (index + 1) * heard.wave.len() / 90;
                let strong = heard.wave[from..to].iter().fold(0.0f32, |most, v| most.max(v.abs())) / scale;
                let h = (strong * field.h).max(1.5);
                let x = field.x + field.w / 90.0 * index as f32;
                self.canvas.fill(Rect::new(x, middle - h / 2.0, wide * 0.42, h), 0.0, self.ink);
            }
            return;
        }
        let first = at(0, heard.wave[0]);
        let line = heard.wave.iter().enumerate().skip(1);
        let path = line.fold(Path::start(first.0, first.1), |path, (i, v)| {
            let (x, y) = at(i, *v);
            path.to(x, y)
        });
        self.canvas.stroke_shape(&Shape::Path(path), 1.6, self.accent);
    }

    /// How loud the last minute was, on both sides of a line, new sounds at the right.
    fn scroll(&self) {
        let (field, heard) = self.field("Loudness, last 60 s", false);
        let middle = field.y + field.h / 2.0;
        self.rule(field.x, middle, field.w, 1.0, 0.42);
        let Some(heard) = heard else { return };
        let step = field.w / MINUTE as f32;
        let first = MINUTE - heard.minute.len();
        for (index, part) in heard.minute.iter().enumerate() {
            let h = (part * field.h).max(1.0);
            let x = field.x + step * (first + index) as f32;
            let color = if index + 8 > heard.minute.len() { self.accent } else { self.ink };
            self.canvas.fill(Rect::new(x, middle - h / 2.0, (step * 0.56).max(1.0), h), 0.0, color);
        }
    }

    /// How strong each pitch is.
    pub fn spectrum(&self, form: u8) {
        let scales = form == 0;
        let (field, heard) = self.field("Spectrum, dB", scales);
        let left = if scales { self.small * 2.4 } else { 0.0 };
        let field = Rect { x: field.x + left, w: field.w - left, ..field };
        if scales {
            for db in [0.0, -24.0, -48.0, FLOOR] {
                let y = field.y + (1.0 - part_of(db)) * field.h;
                self.rule(field.x, y, field.w, 1.0, if db == FLOOR { 0.6 } else { 0.16 });
                self.label(
                    &format!("{db:.0}"),
                    field.x - 6.0,
                    y - self.small * 0.72,
                    Align::Right,
                    self.soft,
                );
            }
            let marks: &[(f32, &str)] = if field.w > self.small * 22.0 {
                &[(100.0, "100"), (300.0, "300"), (1000.0, "1k"), (3000.0, "3k"), (10_000.0, "10k Hz")]
            } else {
                &[(100.0, "100"), (1000.0, "1k"), (10_000.0, "10k")]
            };
            for (hertz, name) in marks {
                let x = field.x + place_of(*hertz) * field.w;
                self.rule(x, field.y, 1.0, field.h, 0.12);
                let align = if x + self.small * 3.0 > field.right() { Align::Right } else { Align::Center };
                let x = if align == Align::Right { field.right() } else { x };
                self.label(name, x, field.bottom() + self.small * 0.2, align, self.soft);
            }
        }
        let Some(heard) = heard else { return };
        let step = field.w / BANDS as f32;
        if form == 2 {
            for (index, db) in heard.db.iter().enumerate() {
                let h = part_of(*db) * field.h;
                let x = field.x + step * index as f32;
                self.canvas.fill(Rect::new(x, field.bottom() - h, step * 0.62, h), 0.0, self.ink);
                let y = field.bottom() - part_of(heard.peaks[index]) * field.h;
                self.canvas.fill(Rect::new(x, y - 1.5, step * 0.62, 1.5), 0.0, self.accent);
            }
            return;
        }
        let points = |values: &[f32]| -> Vec<(f32, f32)> {
            let line = values.iter().enumerate();
            line.map(|(i, db)| (field.x + step * (i as f32 + 0.5), field.bottom() - part_of(*db) * field.h))
                .collect()
        };
        if let Some(line) = smooth(&points(&heard.db), false) {
            let end = field.x + step * (BANDS as f32 - 0.5);
            let area = line.clone().to(end, field.bottom()).to(field.x + step * 0.5, field.bottom()).close();
            self.canvas.fill_shape(&Shape::Path(area), self.accent.fade(0.20));
            self.canvas.stroke_shape(&Shape::Path(line), 2.0, self.accent);
        }
        // The highest of the last moments, as on an instrument that holds its peaks.
        if let Some(line) = smooth(&points(&heard.peaks), false) {
            self.canvas.stroke_shape(&Shape::Path(line), 1.0, self.ink.fade(0.55));
        }
    }

    /// The spectrum around a circle, deep sounds at the foot on both sides.
    pub fn wheel(&self) {
        let r = self.at;
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let (inner, outer) = (r.w.min(r.h) * 0.27, r.w.min(r.h) * 0.49);
        for part in [0.0, 1.0 / 3.0, 2.0 / 3.0, 1.0] {
            let radius = inner + (outer - inner) * part;
            let line = if part == 0.0 { 0.7 } else { 0.16 };
            self.canvas.ring(cx, cy, radius, 1.0, 1.0, self.ink.fade(line));
        }
        let Some(heard) = self.heard else {
            return self.label("not measured", cx, cy - self.small * 0.7, Align::Center, self.soft);
        };
        for side in [1.0, -1.0] {
            for (index, db) in heard.db.iter().enumerate() {
                let angle = PI - (index as f32 + 0.5) / BANDS as f32 * PI;
                let (sin, cos) = angle.sin_cos();
                let far = inner + (outer - inner) * part_of(*db);
                let place = |radius: f32| (cx + side * sin * radius, cy - cos * radius);
                self.canvas.line(place(inner), place(far), inner * PI / BANDS as f32 * 0.5, self.accent);
                let peak = inner + (outer - inner) * part_of(heard.peaks[index]);
                let (x, y) = place(peak);
                self.canvas.circle(x, y, 1.4, self.ink);
            }
        }
        let text = if heard.is_silent() { "silent".to_owned() } else { format!("{:.0} dB", heard.level) };
        self.label(&text, cx, cy - self.small * 0.7, Align::Center, self.ink);
    }

    /// The last ten seconds, new sounds at the right.
    pub fn past(&self, form: u8) {
        if form == 1 {
            return self.ridges("Pitch over time, last 9.6 s");
        }
        let (field, heard) = self.field("Pitch over time, last 9.6 s", true);
        self.rule(field.x, field.bottom(), field.w, 1.0, 0.5);
        self.label("now", field.right(), field.bottom() + self.small * 0.2, Align::Right, self.soft);
        self.label("deep", field.x, field.bottom() + self.small * 0.2, Align::Left, self.soft);
        let Some(heard) = heard else { return };
        let (wide, high) = (field.w / PAST as f32, field.h / BANDS as f32);
        let first = PAST - heard.past.len();
        for (column, bands) in heard.past.iter().enumerate() {
            let x = field.x + wide * (first + column) as f32;
            for (band, strong) in bands.iter().enumerate().filter(|(_, strong)| **strong > 0.05) {
                let y = field.bottom() - high * (band + 1) as f32;
                let color = if *strong > 0.86 { self.ink } else { self.accent.fade(*strong) };
                self.canvas.fill(Rect::new(x, y, wide + 0.3, high + 0.3), 0.0, color);
            }
        }
    }

    /// One profile behind the other, the newest in front.
    fn ridges(&self, name: &str) {
        let (field, heard) = self.field(name, false);
        let Some(heard) = heard else { return };
        let count = 26usize;
        let tall = field.h * 0.22;
        for row in 0..count {
            // The oldest row is at the back, which is the top.
            let back = (count - 1 - row) * heard.past.len().max(1) / count;
            let bands = heard.past.len().checked_sub(1 + back).and_then(|at| heard.past.get(at));
            let y = field.y + tall + (field.h - tall) * (row + 1) as f32 / count as f32;
            let points: Vec<_> = (0..=56)
                .map(|i| {
                    let place = i as f32 / 56.0;
                    // Both ends are calm, so that the rows look like a range of hills.
                    let calm = (place * PI).sin().max(0.0).powf(1.6);
                    let strong = bands.map_or(0.0, |bands| super::visuals::at(bands, place));
                    (field.x + field.w * place, y - calm * strong * tall)
                })
                .collect();
            if let Some(line) = smooth(&points, false) {
                let part = 0.30 + 0.70 * row as f32 / count as f32;
                self.canvas.stroke_shape(&Shape::Path(line), 1.3, self.ink.fade(part));
            }
        }
    }

    /// How loud the last minute was.
    pub fn loudness(&self) {
        let (field, heard) = self.field("Loudness, last 60 s", false);
        self.rule(field.x, field.bottom() - 1.0, field.w, 1.0, 0.5);
        let Some(heard) = heard else { return };
        if self.at.h > self.high() * 4.0 {
            let text = if heard.is_silent() { "silent".into() } else { format!("{:.1} dB", heard.level) };
            self.label(&text, self.at.right(), self.at.y, Align::Right, self.ink);
        }
        let step = field.w / MINUTE as f32;
        let first = MINUTE - heard.minute.len();
        for (index, part) in heard.minute.iter().enumerate() {
            let h = (part * field.h).max(1.0);
            let x = field.x + step * (first + index) as f32;
            let newest = index + 1 == heard.minute.len();
            let color = if newest { self.accent } else { self.ink.fade(0.75) };
            self.canvas.fill(Rect::new(x, field.bottom() - h, (step * 0.6).max(1.0), h), 0.0, color);
        }
    }

    /// Three needles, and a mark that lights up with a beat.
    pub fn parts(&self) {
        let (field, heard) = self.field("Deep   Middle   High", false);
        let beat = heard.map_or(0.0, |heard| heard.beat);
        let wide = field.w / 4.0;
        for index in 0..3 {
            let x = field.x + wide * index as f32;
            self.rule(x, field.bottom() - 1.0, wide * 0.8, 1.0, 0.5);
            let strong = heard.map_or(0.0, |heard| heard.parts[index]);
            let h = strong * field.h;
            self.canvas.fill(Rect::new(x, field.bottom() - h, wide * 0.8, h), 0.0, self.ink.fade(0.85));
        }
        let r = (wide * 0.32).min(field.h * 0.32);
        let (x, y) = (field.x + wide * 3.45, field.bottom() - r - 2.0);
        self.canvas.ring(x, y, r, 1.2, 1.0, self.ink.fade(0.6));
        if beat > 0.0 {
            self.canvas.circle(x, y, r * (0.35 + 0.55 * beat), self.accent);
        }
        if field.h > self.high() * 2.2 {
            self.label("beat", x, y - r - self.high() * 1.1, Align::Center, self.soft);
        }
    }
}

/// Points around a circle, for shapes that follow the sound.
pub fn around(count: usize, turn: f32) -> impl Iterator<Item = (f32, f32)> {
    (0..count).map(move |i| (i as f32 / count as f32 * TAU + turn).sin_cos())
}
