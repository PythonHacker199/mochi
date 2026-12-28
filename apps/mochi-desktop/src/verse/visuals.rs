//! Shapes that follow the sound.
//!
//! They only move when MOCHI may listen and something can be heard. Otherwise they
//! stand still: nothing here pretends to hear music.

use std::f32::consts::{PI, TAU};

use mochi_design::Color;
use mochi_design::shape::{Path, Shape};
use mochi_paint::{Canvas, Rect};

use super::Visual;
use super::style::GRID;
use crate::colors::Trio;
use crate::sound::{BANDS, Bands};

/// No sound, or none that MOCHI may hear.
pub const SILENCE: Bands = [0.0; BANDS];

/// The mean of some neighbours, for shapes with fewer parts than there are bands.
fn part(bands: &Bands, index: usize, count: usize) -> f32 {
    let from = (index * BANDS / count.max(1)).min(BANDS - 1);
    let to = ((index + 1) * BANDS / count.max(1)).clamp(from + 1, BANDS);
    bands[from..to].iter().sum::<f32>() / (to - from) as f32
}

/// The strength at any place from 0 to 1. Neighbours are blended, so that a shape has no
/// single teeth that flicker.
pub fn at(bands: &Bands, place: f32) -> f32 {
    let middle = place.clamp(0.0, 1.0) * (BANDS - 1) as f32;
    let (mut sum, mut weight) = (0.0, 0.0);
    for (index, band) in bands.iter().enumerate().skip((middle as usize).saturating_sub(2)).take(6) {
        let near = (1.0 - (index as f32 - middle).abs() / 2.6).max(0.0);
        (sum, weight) = (sum + band * near, weight + near);
    }
    sum / weight.max(0.01)
}

/// Deep in the middle and high at both ends, which is calmer to look at.
fn mirrored(bands: &Bands, place: f32) -> f32 {
    at(bands, (place * 2.0 - 1.0).abs())
}

/// A soft line through the points.
pub fn smooth(points: &[(f32, f32)], closed: bool) -> Option<Path> {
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
    Some(if closed { path.close() } else { path })
}

pub struct Scene<'a> {
    pub canvas: &'a Canvas<'a>,
    pub area: Rect,
    pub bands: &'a Bands,
    /// The one colour of most shapes.
    pub ink: Color,
    /// For light in the colours of the cover.
    pub trio: Trio,
    /// Around 1.
    pub detail: f32,
}

impl Scene<'_> {
    pub fn draw(&self, visual: Visual) {
        let Rect { x, y, w, h } = self.area;
        let (cx, cy) = (x + w / 2.0, y + h / 2.0);
        let (canvas, bands, ink) = (self.canvas, self.bands, self.ink);
        match visual {
            Visual::None => {}
            // One line. It is flat in silence.
            Visual::Wave => {
                let count = (48.0 * self.detail.min(1.6)) as usize;
                let points: Vec<_> = (0..=count)
                    .map(|i| {
                        let place = i as f32 / count as f32;
                        let up = if i % 2 == 0 { -1.0 } else { 1.0 };
                        let calm = (place * PI).sin();
                        (x + w * place, cy + up * calm * mirrored(bands, place) * h * 0.42)
                    })
                    .collect();
                if let Some(line) = smooth(&points, false) {
                    canvas.stroke_shape(&Shape::Path(line), 2.0, ink.fade(0.85));
                }
            }
            Visual::Mirror => {
                let step = GRID;
                let count = (w / step) as usize;
                let left = x + (w - count as f32 * step) / 2.0;
                for i in 0..count {
                    let strong = mirrored(bands, i as f32 / count.max(2) as f32);
                    let tall = 2.0 + strong * h * 0.86;
                    let one = Rect::new(left + i as f32 * step + 2.5, cy - tall / 2.0, 3.0, tall);
                    canvas.fill(one, 1.5, ink.fade(0.34 + 0.5 * strong));
                }
            }
            Visual::Ring => {
                let radius = w.min(h) * 0.30;
                let count = (96.0 * self.detail.min(1.6)) as usize;
                canvas.stroke_shape(&Shape::circle(cx, cy, radius - 5.0), 1.0, ink.fade(0.28));
                for i in 0..count {
                    let place = i as f32 / count as f32;
                    // From the top down on both sides.
                    let strong = at(bands, 1.0 - (place * 2.0 - 1.0).abs());
                    let (sin, cos) = (place * TAU).sin_cos();
                    let far = radius + 2.0 + strong * w.min(h) * 0.17;
                    let from = (cx + sin * radius, cy + cos * radius);
                    canvas.line(from, (cx + sin * far, cy + cos * far), 1.8, ink.fade(0.42 + 0.5 * strong));
                }
            }
            // Dots on a grid that swell where their pitch is heard.
            Visual::Field => {
                let step = GRID * 2.5;
                let (columns, rows) = ((w / step) as usize, ((h / step) as usize).max(1));
                let (left, top) =
                    (x + (w - (columns - 1) as f32 * step) / 2.0, y + (h - (rows - 1) as f32 * step) / 2.0);
                for column in 0..columns {
                    let strong = at(bands, column as f32 / columns.max(2) as f32);
                    for row in 0..rows {
                        let height = 1.0 - (row as f32 + 0.5) / rows as f32;
                        let lit = ((strong * 1.15 - height) * rows as f32 * 0.6 + 0.5).clamp(0.0, 1.0);
                        let place = (left + column as f32 * step, top + row as f32 * step);
                        canvas.circle(place.0, place.1, 1.4 + 2.6 * lit, ink.fade(0.18 + 0.66 * lit));
                    }
                }
            }
            // Three lights of the cover: deep, middle and high sounds.
            Visual::Lights => {
                for (i, color) in self.trio.iter().enumerate() {
                    let strong = part(bands, i, 3);
                    let far = h * (0.34 + 0.15 * strong);
                    let place = x + w * (0.2 + 0.3 * i as f32);
                    canvas.light(place, cy, far, color.fade(0.22 + 0.62 * strong));
                }
            }
            // Lines one behind the other, like the profile of hills.
            Visual::Flow => {
                let rows = 6usize;
                let gap = h * 0.62 / rows as f32;
                for row in 0..rows {
                    let depth = row as f32 / (rows - 1) as f32;
                    let base = y + h * 0.34 + gap * row as f32;
                    let points: Vec<_> = (0..=32usize)
                        .map(|i| {
                            let place = i as f32 / 32.0;
                            let calm = (place * PI).sin().powi(2);
                            // Each row hears a slightly other pitch.
                            let strong = mirrored(bands, place * 0.86 + 0.14 * depth);
                            (x + w * place, base - calm * strong * h * (0.20 + 0.14 * depth))
                        })
                        .collect();
                    if let Some(line) = smooth(&points, false) {
                        canvas.stroke_shape(&Shape::Path(line), 1.6, ink.fade(0.30 + 0.55 * depth));
                    }
                }
            }
            // Squares inside each other. A strong sound turns and widens its own.
            Visual::Shapes => {
                let count = 7usize;
                for i in 0..count {
                    let strong = part(bands, i, count);
                    let half = w.min(h) * (0.07 + 0.05 * i as f32) * (1.0 + 0.10 * strong);
                    let turn = PI / 4.0 + strong * 0.42;
                    let corner = |k: f32| {
                        let (sin, cos) = (turn + k * TAU / 4.0).sin_cos();
                        (cx + cos * half * 1.41, cy + sin * half * 1.41)
                    };
                    let (a, b, c, d) = (corner(0.0), corner(1.0), corner(2.0), corner(3.0));
                    let square = Path::start(a.0, a.1).to(b.0, b.1).to(c.0, c.1).to(d.0, d.1).close();
                    canvas.stroke_shape(&Shape::Path(square), 1.6, ink.fade(0.30 + 0.6 * strong));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parts_cover_all_bands_for_any_count() {
        let bands: Bands = std::array::from_fn(|i| i as f32);
        for count in 1..90 {
            let parts: Vec<f32> = (0..count).map(|i| part(&bands, i, count)).collect();
            assert!(parts.windows(2).all(|pair| pair[1] >= pair[0]), "{count}");
            assert!(parts[count - 1] <= 39.0 && parts[0] >= 0.0);
        }
    }

    #[test]
    fn neighbours_are_blended_and_nothing_gets_louder() {
        let mut bands = SILENCE;
        bands[20] = 1.0;
        let here = at(&bands, 20.0 / 39.0);
        let beside = at(&bands, 21.0 / 39.0);
        assert!(here < 0.6 && beside > 0.15 && beside < here, "{here} {beside}");
        let loud: Bands = [1.0; BANDS];
        for place in 0..=50 {
            let place = place as f32 / 50.0;
            assert!((at(&loud, place) - 1.0).abs() < 1e-4 && at(&SILENCE, place) == 0.0);
            assert!((mirrored(&bands, place) - mirrored(&bands, 1.0 - place)).abs() < 1e-4);
        }
    }
}
