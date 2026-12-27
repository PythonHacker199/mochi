//! What moves with the sound. Without the person's yes to listening, the same
//! shapes move calmly by themselves.

use std::f32::consts::TAU;

use mochi_design::Color;
use mochi_design::shape::{Path, Shape};
use mochi_paint::{Canvas, Rect};

use super::words::chance;
use super::{Motes, Visual};
use crate::colors::{Trio, stops};
use crate::sound::{BANDS, Bands};

/// Slow waves for when there is no sound to go by.
pub fn calm(time: f32) -> Bands {
    std::array::from_fn(|i| {
        let i = i as f32;
        let wave = (time * 1.1 + i * 0.42).sin() * (time * 0.7 - i * 0.17).cos();
        (0.10 + 0.34 * wave.abs()) * (1.0 - i / BANDS as f32 * 0.4)
    })
}

/// The mean of some neighbours, for shapes with fewer parts than there are bands.
fn part(bands: &Bands, index: usize, count: usize) -> f32 {
    let from = index * BANDS / count.max(1);
    let to = ((index + 1) * BANDS / count.max(1)).clamp(from + 1, BANDS);
    let some = &bands[from.min(BANDS - 1)..to];
    some.iter().sum::<f32>() / some.len().max(1) as f32
}

/// How strong the deep sounds are.
pub fn beat(bands: &Bands) -> f32 {
    bands[..6].iter().sum::<f32>() / 6.0
}

fn along(trio: Trio, at: f32) -> Color {
    let at = at.clamp(0.0, 0.999) * 2.0;
    trio[at as usize].mix(trio[at as usize + 1], at.fract())
}

/// A soft line through the points.
fn smooth(points: &[(f32, f32)], closed: bool) -> Option<Shape> {
    let count = points.len();
    if count < 3 {
        return None;
    }
    let at = |i: isize| {
        let last = count as isize;
        points[if closed { i.rem_euclid(last) } else { i.clamp(0, last - 1) } as usize]
    };
    let mut path = Path::start(points[0].0, points[0].1);
    for i in 0..(if closed { count } else { count - 1 }) as isize {
        let (a, b, c, d) = (at(i - 1), at(i), at(i + 1), at(i + 2));
        let first = (b.0 + (c.0 - a.0) / 6.0, b.1 + (c.1 - a.1) / 6.0);
        let second = (c.0 - (d.0 - b.0) / 6.0, c.1 - (d.1 - b.1) / 6.0);
        path = path.curve(first, second, c);
    }
    Some(Shape::Path(if closed { path.close() } else { path }))
}

pub struct Scene<'a> {
    pub canvas: &'a Canvas<'a>,
    pub area: Rect,
    pub bands: &'a Bands,
    pub trio: Trio,
    pub time: f32,
    /// Around 1.
    pub detail: f32,
    pub alpha: f32,
}

impl Scene<'_> {
    pub fn draw(&self, visual: Visual) {
        let Rect { x, y, w, h } = self.area;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let (canvas, bands) = (self.canvas, self.bands);
        let radius = w.min(h) * 0.30;
        let color = |at: f32, part: f32| along(self.trio, at).fade(part * self.alpha);
        match visual {
            Visual::None => {}
            Visual::Bars | Visual::Mirror => {
                let count = ((w / 13.0) as usize).clamp(8, 72);
                let step = w / count as f32;
                for i in 0..count {
                    let strong = part(bands, i, count);
                    let (tall, at) = (4.0 + strong * h * 0.9, i as f32 / count as f32);
                    let left = x + step * (i as f32 + 0.18);
                    let top = if visual == Visual::Bars { y + h - tall } else { cy - tall / 2.0 };
                    canvas.fill(Rect::new(left, top, step * 0.64, tall), step * 0.32, color(at, 0.85));
                }
            }
            Visual::Towers => {
                let count = ((w / 26.0) as usize).clamp(6, 32);
                let (step, cell) = (w / count as f32, 8.0);
                let rows = (h / cell) as usize;
                for i in 0..count {
                    let lit = (part(bands, i, count) * rows as f32 * 1.05).round() as usize;
                    for row in 0..rows {
                        let height = row as f32 / rows as f32;
                        let light = if row < lit.max(1) { 0.92 } else { 0.10 };
                        let top = y + h - (row + 1) as f32 * cell;
                        let one = Rect::new(x + step * (i as f32 + 0.12), top, step * 0.76, cell - 2.5);
                        canvas.fill(one, 1.5, color(height, light));
                    }
                }
            }
            Visual::Wave => {
                for (row, tint) in [(0u8, 0.95), (1, 0.55), (2, 0.3)] {
                    let row = f32::from(row);
                    let points: Vec<_> = (0..=24usize)
                        .map(|i| {
                            let at = i as f32 / 24.0;
                            let strong = part(bands, i.min(23), 24);
                            let swing = (at * 17.0 - self.time * (2.0 + row * 0.6) + row).sin();
                            let calm = (at * std::f32::consts::PI).sin();
                            (x + w * at, cy + swing * calm * (4.0 + strong * h * 0.46))
                        })
                        .collect();
                    if let Some(line) = smooth(&points, false) {
                        let colors = stops(self.trio, row * 0.2, tint * self.alpha);
                        canvas.gradient_stroke(&line, 2.6 - row * 0.5, &colors, (x, 0.0), (x + w, 0.0));
                    }
                }
            }
            Visual::Ring => {
                let count = (56.0 * self.detail).clamp(28.0, 96.0) as usize;
                for i in 0..count {
                    // Both halves show the same, so the ring has no seam.
                    let half = if i * 2 < count { i * 2 } else { (count - i) * 2 - 1 };
                    let strong = part(bands, half, count);
                    let (sin, cos) = (i as f32 / count as f32 * TAU + self.time * 0.08).sin_cos();
                    let far = radius + 4.0 + strong * radius * 1.05;
                    let from = (cx + cos * radius, cy + sin * radius);
                    let to = (cx + cos * far, cy + sin * far);
                    canvas.line(from, to, 3.0, color(half as f32 / count as f32, 0.9));
                }
            }
            Visual::Loop => {
                for (row, tint) in [(0u8, 0.95), (1, 0.45)] {
                    let row = f32::from(row);
                    let points: Vec<_> = (0..36usize)
                        .map(|i| {
                            let half = if i < 18 { i } else { 35 - i };
                            let swing = if i % 2 == 0 { 1.0 } else { -0.55 };
                            let far =
                                radius * (1.0 + row * 0.16) + swing * part(bands, half, 18) * radius * 0.7;
                            let (sin, cos) =
                                (i as f32 / 36.0 * TAU + self.time * (0.12 - row * 0.3)).sin_cos();
                            (cx + cos * far, cy + sin * far)
                        })
                        .collect();
                    if let Some(line) = smooth(&points, true) {
                        let colors = stops(self.trio, 0.0, tint * self.alpha);
                        let ends = ((cx - radius * 1.4, 0.0), (cx + radius * 1.4, 0.0));
                        canvas.gradient_stroke(&line, 2.6, &colors, ends.0, ends.1);
                    }
                }
            }
            Visual::Pulse => {
                let strong = beat(bands);
                canvas.light(cx, cy, radius * (0.9 + strong), color(0.0, 0.45));
                for i in 0..5u8 {
                    let way = (self.time * 0.22 + f32::from(i) / 5.0).fract();
                    let far = radius * (0.35 + way * 1.3);
                    let thick = 1.5 + 5.0 * strong * (1.0 - way);
                    let ring = Shape::circle(cx, cy, far);
                    canvas.stroke_shape(&ring, thick, color(way, (1.0 - way) * 0.85));
                }
            }
            Visual::Field => {
                let strong = beat(bands);
                for i in 0..(90.0 * self.detail) as usize {
                    let own = part(bands, i % 20, 20);
                    let way = (self.time * (0.05 + 0.07 * chance(i, 11)) + chance(i, 12)).fract();
                    let angle = chance(i, 13) * TAU + way * 0.9;
                    let far = way * (w * 0.5) * (1.0 + strong * 0.25);
                    let at = (cx + angle.cos() * far, cy + angle.sin() * far * (h / w).max(0.4));
                    let bright = (way * 5.0).min(1.0) * (1.0 - way) * (0.4 + own * 1.4);
                    let r = 1.0 + 3.4 * own + chance(i, 14);
                    canvas.circle(at.0, at.1, r, color(chance(i, 15), bright.min(1.0)));
                }
            }
            Visual::Lights => {
                canvas.clipped(self.area, || {
                    for i in 0..6usize {
                        let own = part(bands, i, 6);
                        let n = i as f32;
                        let at = (
                            x + w * (0.1 + 0.16 * n) + (self.time * 0.23 + n * 1.9).sin() * w * 0.08,
                            cy + (self.time * 0.19 + n * 2.6).cos() * h * 0.16,
                        );
                        // Never beyond the edge, where it would end in a line.
                        let far = (h * (0.34 + 0.3 * own)).min(h / 2.0 - (at.1 - cy).abs());
                        canvas.light(at.0, at.1, far, color(n / 6.0, 0.24 + 0.5 * own));
                    }
                });
            }
            Visual::Shapes => {
                for i in 0..5usize {
                    let own = part(bands, i, 5);
                    let far = radius * (0.35 + 0.24 * i as f32 + 0.5 * own);
                    let way = if i % 2 == 0 { 1.0 } else { -1.0 };
                    let turn = self.time * way * (0.16 + 0.05 * i as f32);
                    let corners = 3 + i;
                    let corner = |k: usize| {
                        let (sin, cos) = (turn + k as f32 / corners as f32 * TAU).sin_cos();
                        (cx + cos * far, cy + sin * far)
                    };
                    let mut path = Path::start(corner(0).0, corner(0).1);
                    for k in 1..corners {
                        path = path.to(corner(k).0, corner(k).1);
                    }
                    let line = Shape::Path(path.close());
                    canvas.stroke_shape(&line, 1.6 + 2.6 * own, color(i as f32 / 5.0, 0.35 + 0.6 * own));
                }
            }
        }
    }

    /// Small lights that drift upwards.
    pub fn motes(&self, motes: Motes) {
        let count = match motes {
            Motes::None => return,
            Motes::Few => 16.0,
            Motes::Many => 44.0,
        };
        let Rect { x, y, w, h } = self.area;
        for i in 0..(count * self.detail) as usize {
            let way = (self.time * (0.018 + 0.03 * chance(i, 51)) + chance(i, 52)).fract();
            let sway = (self.time * 0.4 + i as f32 * 1.7).sin() * 14.0;
            let at = (x + w * chance(i, 53) + sway, y + h * (1.0 - way));
            // They appear and vanish inside the area, never at its edge.
            let shown = (way * 5.0).min((1.0 - way) * 5.0).min(1.0) * self.alpha;
            let color = along(self.trio, chance(i, 54));
            let r = 1.2 + 1.8 * chance(i, 55);
            self.canvas.circle(at.0, at.1, r * 2.6, color.fade(0.18 * shown));
            self.canvas.circle(at.0, at.1, r, color.mix(Color::WHITE, 0.4).fade(0.85 * shown));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_number_of_parts_covers_all_bands() {
        let bands: Bands = std::array::from_fn(|i| i as f32);
        for count in [1, 5, 6, 18, 20, 32, 40, 72, 96] {
            let parts: Vec<f32> = (0..count).map(|i| part(&bands, i, count)).collect();
            assert!(parts.windows(2).all(|w| w[0] <= w[1]), "{count}");
            assert!(parts[count - 1] <= 39.0 && parts[0] >= 0.0);
        }
        assert_eq!(part(&bands, 0, 1), 19.5);
    }

    #[test]
    fn the_calm_waves_stay_in_range() {
        for step in 0..400 {
            assert!(calm(step as f32 * 0.37).iter().all(|v| (0.0..=1.0).contains(v)));
        }
    }
}
