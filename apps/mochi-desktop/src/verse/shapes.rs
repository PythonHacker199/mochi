//! Geometry for a song. What it looks like at rest comes from the song's name, so every
//! song has its own and always the same. With the sound, each part follows its own pitch.

use std::f32::consts::{PI, TAU};

use mochi_design::Color;
use mochi_design::shape::{Path, Shape};
use mochi_paint::{Canvas, Rect};

use super::colours::Colours;
use super::visuals::smooth;
use super::words::chance;
use crate::sound::{BANDS, Heard, part_of};

pub struct Drawn<'a> {
    pub canvas: &'a Canvas<'a>,
    pub at: Rect,
    pub colours: &'a Colours,
    pub seed: usize,
    pub heard: Option<&'a Heard>,
    /// How much it may move, from 0 to 1.
    pub moves: f32,
}

impl Drawn<'_> {
    /// How strong one of `count` parts is heard, or `rest` without sound.
    fn strong(&self, index: usize, count: usize, rest: f32) -> f32 {
        let Some(heard) = self.heard.filter(|heard| !heard.is_silent()) else { return rest };
        let from = index * BANDS / count;
        let to = ((index + 1) * BANDS / count).max(from + 1);
        let now = heard.db[from..to].iter().map(|db| part_of(*db)).sum::<f32>() / (to - from) as f32;
        rest + (now - rest) * self.moves
    }

    fn pick(&self, salt: usize) -> f32 {
        chance(self.seed, salt)
    }

    fn arc(&self, (x, y): (f32, f32), radius: f32, width: f32, from: f32, part: f32, color: Color) {
        // Flat ends: this is a printed form, and not a pen.
        let steps = ((part * (radius * 0.35).max(72.0)) as usize).clamp(8, 160);
        let at = |i: usize, r: f32| {
            let (sin, cos) = ((from + part * i as f32 / steps as f32) * TAU).sin_cos();
            (x + sin * r, y - cos * r)
        };
        let (inner, outer) = (radius - width / 2.0, radius + width / 2.0);
        let first = at(0, outer);
        let mut path = Path::start(first.0, first.1);
        for i in 1..=steps {
            let p = at(i, outer);
            path = path.to(p.0, p.1);
        }
        for i in (0..=steps).rev() {
            let p = at(i, inner);
            path = path.to(p.0, p.1);
        }
        self.canvas.fill_shape(&Shape::Path(path.close()), color);
    }

    pub fn draw(&self, form: u8) {
        match form {
            0 => self.circles(),
            1 => self.grid(),
            2 => self.paper(),
            3 => self.arcs(),
            _ => self.bars(),
        }
    }

    /// Rings around one middle: deep sounds inside, high ones outside. A ring is as thick
    /// as its pitch is strong.
    fn circles(&self) {
        let r = self.at;
        let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        let count = 13usize;
        let gap = r.w.min(r.h) / 2.0 / (count as f32 + 1.2);
        let c = self.colours;
        for index in 0..count {
            let rest = 0.16 + 0.62 * self.pick(index + 20).powi(2);
            let strong = self.strong(index, count, rest);
            // The opening of each ring is where the one before ends, so they form a stair.
            let open = 0.10 + 0.34 * self.pick(index + 40);
            let from = self.pick(3) + index as f32 * (0.045 + 0.07 * self.pick(4));
            let color = match index {
                i if i == (self.pick(5) * count as f32) as usize => c.second,
                i if i % 5 == (self.seed % 5) => c.accent,
                _ => c.ink,
            };
            let width = gap * (0.10 + 0.82 * strong);
            self.arc((cx, cy), gap * (index as f32 + 1.5), width, from, 1.0 - open, color);
        }
        let deep = self.strong(0, 6, 0.4);
        self.canvas.circle(cx, cy, gap * (0.35 + 0.5 * deep), c.second);
    }

    /// A field of quarters, halves and squares. Each column hears another pitch.
    fn grid(&self) {
        let r = self.at;
        let columns = ((r.w / r.h).max(0.4) * 5.0).round().clamp(3.0, 12.0) as usize;
        let side = r.w / columns as f32;
        let rows = (r.h / side).ceil() as usize;
        let c = self.colours;
        for row in 0..rows {
            for column in 0..columns {
                let salt = row * 31 + column * 7;
                let (x, y) = (r.x + side * column as f32, r.y + side * row as f32);
                let cell = Rect::new(x, y, side, side);
                let strong = self.strong(column, columns, 0.75);
                let color = [c.ink, c.accent, c.second, c.ink][(self.pick(salt + 60) * 3.99) as usize];
                let kind = (self.pick(salt + 90) * 6.0) as usize;
                let part = 0.35 + 0.65 * strong;
                match kind {
                    // A quarter in one of the four corners.
                    0 | 1 => {
                        let corner = (self.pick(salt + 120) * 3.99) as usize;
                        let (kx, ky) = [(x, y), (x + side, y), (x + side, y + side), (x, y + side)][corner];
                        let from = [0.25, 0.5, 0.75, 0.0][corner];
                        let radius = side * part;
                        self.canvas.clipped(cell, || {
                            self.arc((kx, ky), radius / 2.0, radius, from, 0.25, color);
                        });
                    }
                    2 => {
                        let from = if self.pick(salt + 150) < 0.5 { 0.0 } else { 0.25 };
                        let radius = side / 2.0 * part;
                        self.arc((x + side / 2.0, y + side / 2.0), radius / 2.0, radius, from, 0.5, color);
                    }
                    3 => {
                        let inset = side * (1.0 - part) / 2.0;
                        self.canvas.fill(cell.inset(inset), 0.0, color);
                    }
                    4 => {
                        let lines = 5;
                        for line in 0..lines {
                            let high = side / lines as f32;
                            let row = Rect::new(x, y + high * line as f32, side, high * 0.62 * part);
                            self.canvas.fill(row, 0.0, color);
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    /// A few large forms, cut out by hand and laid over each other.
    fn paper(&self) {
        let r = self.at;
        let c = self.colours;
        // Large ones first. They keep the lower left free, where the words are.
        let forms = [
            (0.72, 0.31, 0.42, c.accent),
            (0.24, 0.17, 0.27, c.second),
            (0.98, 0.82, 0.27, c.ink),
            (0.47, 0.27, 0.17, c.paper.mix(if c.dark { Color::WHITE } else { Color::BLACK }, 0.10)),
            (0.79, 0.15, 0.13, c.ink),
            (0.62, 0.56, 0.10, c.second),
        ];
        let short = r.w.min(r.h);
        for (index, (x, y, size, color)) in forms.into_iter().enumerate() {
            let salt = index * 40 + 200;
            // Tall stages keep their foot free, and long ones their left half.
            let (x, y) = if r.h > r.w {
                (x, y * 0.62)
            } else if r.w > r.h * 2.6 {
                (0.48 + x * 0.52, y)
            } else {
                (x, y)
            };
            let x = r.x + r.w * (x + 0.07 * (self.pick(salt) - 0.5));
            let y = r.y + r.h * (y + 0.09 * (self.pick(salt + 1) - 0.5));
            let strong = self.strong(index, forms.len(), 0.4);
            let (count, turn) = (7 + index % 3, self.pick(salt + 2) * TAU);
            let points: Vec<_> = super::graphs::around(count, turn)
                .enumerate()
                .map(|(i, (sin, cos))| {
                    // Waves in the edge, as scissors leave them.
                    let wave = 0.62 + 0.62 * self.pick(salt + 5 + i);
                    let far = size * short * wave * (0.90 + 0.25 * strong);
                    (x + sin * far * 1.12, y - cos * far * 0.92)
                })
                .collect();
            if let Some(shape) = smooth(&points, true) {
                self.canvas.fill_shape(&Shape::Path(shape), color);
            }
        }
    }

    /// Stripes that turn a corner, as on record sleeves of the seventies.
    fn arcs(&self) {
        let r = self.at;
        let c = self.colours;
        let colors = [c.accent, c.second, c.ink, c.accent.mix(c.paper, 0.45), c.second.mix(c.paper, 0.45)];
        let count = colors.len();
        let far = r.w.min(r.h * 1.3);
        let step = far * 0.62 / count as f32;
        for (index, color) in colors.into_iter().enumerate() {
            let strong = self.strong(index, count, 0.8);
            let radius = far * 0.36 + step * index as f32;
            let width = step * (0.30 + 0.62 * strong);
            self.arc((r.right(), r.bottom()), radius, width, 0.75, 0.25, color);
        }
    }

    fn bars(&self) {
        let r = self.at;
        let c = self.colours;
        let mut x = r.x;
        let mut index = 0usize;
        while x < r.right() && index < 60 {
            let wide = r.w * (0.012 + 0.052 * self.pick(index + 300).powi(2));
            let strong = self.strong(index % 20, 20, 0.35 + 0.65 * self.pick(index + 360));
            let color = [c.ink, c.ink, c.accent, c.second][(self.pick(index + 420) * 3.99) as usize];
            let h = r.h * strong;
            self.canvas.fill(Rect::new(x, r.bottom() - h, wide.min(r.right() - x), h), 0.0, color);
            x += wide + r.w * 0.010;
            index += 1;
        }
    }
}

/// The outline of an arcade: a wall with one round opening, as points for a solid body.
pub fn arch(w: f32, h: f32, open: f32) -> (Vec<[f32; 2]>, Vec<Vec<[f32; 2]>>) {
    let half = open / 2.0;
    let spring = h * 0.52;
    let steps = 24;
    let curve: Vec<[f32; 2]> = (0..=steps)
        .map(|i| {
            let (sin, cos) = (i as f32 / steps as f32 * PI).sin_cos();
            [cos * half, spring + sin * half]
        })
        .collect();
    // From the right foot of the opening over the arch to the left one, then around the wall.
    let mut line = vec![[half, 0.0]];
    line.extend(&curve);
    line.push([-half, 0.0]);
    line.extend([[-w / 2.0, 0.0], [-w / 2.0, h], [w / 2.0, h], [w / 2.0, 0.0]]);
    let mut faces = Vec::new();
    let mut quad = |a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]| faces.extend([a, b, c, a, c, d]);
    quad([-w / 2.0, 0.0], [-half, 0.0], [-half, spring], [-w / 2.0, spring]);
    quad([half, 0.0], [w / 2.0, 0.0], [w / 2.0, spring], [half, spring]);
    quad([-w / 2.0, spring], [-half, spring], [-half, h], [-w / 2.0, h]);
    quad([half, spring], [w / 2.0, spring], [w / 2.0, h], [half, h]);
    for pair in curve.windows(2) {
        quad(pair[0], pair[1], [pair[1][0], h], [pair[0][0], h]);
    }
    (faces, vec![line])
}
