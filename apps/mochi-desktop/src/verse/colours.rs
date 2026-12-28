//! The colours of a composition. They belong to the song: from its artwork, or, if there
//! is none, from its name. The same song always looks the same.

use mochi_design::Color;
use mochi_paint::Rect;

use super::piece::{Ink, Scheme};
use crate::apps::Pixels;
use crate::colors::Trio;

const fn rgb(value: u32) -> Color {
    Color::rgb((value >> 16) as u8, (value >> 8) as u8, value as u8)
}

/// Pairs that were chosen by eye: an accent, and a second colour that holds its own.
const PAIRS: [(u32, u32); 10] = [
    (0xD9402A, 0x1F4E79),
    (0x1F49D6, 0xF0B21B),
    (0x1E6B4A, 0xE58A5C),
    (0x7A2E6B, 0xE3B341),
    (0xC77A12, 0x24565C),
    (0x0F7C8C, 0xEC6A4C),
    (0xB3203F, 0xE8C6B4),
    (0x3B3BA6, 0xF08FA0),
    (0x4B6B1E, 0xD9402A),
    (0xE2572B, 0x2B2B66),
];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colours {
    pub paper: Color,
    pub ink: Color,
    pub soft: Color,
    pub accent: Color,
    pub second: Color,
    /// The ground is darker than the ink.
    pub dark: bool,
}

/// A number that only depends on the name.
pub fn seed(name: &str) -> usize {
    // FNV, because it has to be the same on every PC and in every version.
    let hash =
        name.bytes().fold(0x811C_9DC5u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193));
    hash as usize
}

fn vivid(color: Color) -> u8 {
    color.r.max(color.g).max(color.b) - color.r.min(color.g).min(color.b)
}

/// Colours that glow on black become colours that could be printed.
fn printed(color: Color) -> Color {
    let deep = Color::rgb(24, 20, 30);
    color.mix(deep, if color.luminance() > 0.5 { 0.24 } else { 0.10 })
}

impl Colours {
    /// `cover` are the strongest colours of the artwork, and `light` says whether a light
    /// wallpaper lies behind a stage without a ground.
    pub fn of(scheme: Scheme, cover: Option<Trio>, seed: usize, light: bool) -> Self {
        let (one, two) = match cover {
            Some([main, second, _]) => (printed(main), printed(second)),
            None => {
                let (one, two) = PAIRS[seed % PAIRS.len()];
                (rgb(one), rgb(two))
            }
        };
        let (white, black) = (rgb(0xF4F1EA), rgb(0x141317));
        let on = |paper: Color, ink: Color, accent: Color, second: Color| {
            let accent = accent.readable_on(&[paper], 3.2);
            Self {
                paper,
                ink,
                soft: ink.mix(paper, 0.36).readable_on(&[paper], 4.5),
                accent,
                second: second.readable_on(&[paper], 1.6),
                dark: paper.luminance() < 0.2,
            }
        };
        match scheme {
            Scheme::Paper => on(rgb(0xEFEBE2), black, one, two),
            Scheme::Night => {
                on(rgb(0x0E0F13), white, one.mix(Color::WHITE, 0.16), two.mix(Color::WHITE, 0.12))
            }
            Scheme::Cover => on(one.mix(rgb(0x0B0B10), 0.74), white, one.mix(Color::WHITE, 0.3), two),
            Scheme::Grey => on(rgb(0x0B0B0C), rgb(0xEDEBE6), rgb(0xC9C5BC), rgb(0x6C6A66)),
            Scheme::Colour => {
                // Whatever ink can be read on it; yellow wants black, blue wants white.
                let ink = if white.contrast(one) >= black.contrast(one) * 0.8 { white } else { black };
                let ground = one.readable_on(&[ink], 4.5);
                let other = if ink == white { black } else { white };
                // The second colour has to be another one, not a shade of the first.
                let second = if vivid(two) > 40 && two.contrast(ground) > 1.5 { two } else { other };
                Self {
                    paper: ground,
                    ink,
                    soft: ink.mix(ground, 0.16).readable_on(&[ground], 4.5),
                    accent: if other.contrast(ground) >= 3.0 { other } else { ink },
                    second,
                    dark: ground.luminance() < 0.2,
                }
            }
            Scheme::Clear if light => {
                Self { paper: white, dark: false, ..on(rgb(0xE8E6E0), black, one, two) }
            }
            Scheme::Clear => on(rgb(0x1B1C22), white, one.mix(Color::WHITE, 0.3), two.mix(Color::WHITE, 0.2)),
        }
    }

    pub fn ink(&self, ink: Ink) -> Color {
        match ink {
            Ink::Main => self.ink,
            Ink::Soft => self.soft,
            Ink::Accent => self.accent,
            Ink::Second => self.second,
            Ink::Paper if self.paper.luminance() < 0.5 => Color::WHITE,
            Ink::Paper => self.paper.mix(Color::WHITE, 0.5),
        }
    }
}

fn light_of(pixel: [u8; 4]) -> f32 {
    let [b, g, r, _] = pixel.map(f32::from);
    (r * 0.299 + g * 0.587 + b * 0.114) / 255.0
}

/// Darkest and lightest places become black and white, so that a dull picture works too.
fn stretch(pixels: &Pixels) -> (f32, f32) {
    let mut counts = [0usize; 64];
    for pixel in pixels.data.as_chunks::<4>().0.iter().step_by(5) {
        counts[(light_of(*pixel) * 63.0) as usize] += 1;
    }
    let all: usize = counts.iter().sum();
    let reach = |part: f32| {
        let goal = (all as f32 * part) as usize;
        let mut sum = 0;
        counts.iter().position(|count| {
            sum += count;
            sum >= goal
        })
    };
    let (low, high) = (reach(0.03).unwrap_or(0) as f32 / 63.0, reach(0.97).unwrap_or(63) as f32 / 63.0);
    if high - low < 0.12 { (0.0, 1.0) } else { (low, high) }
}

/// The artwork printed in two colours: dark places in one, light ones in the other.
pub fn two_tones(pixels: &Pixels, dark: Color, light: Color) -> Pixels {
    let (low, high) = stretch(pixels);
    let mut data = Vec::with_capacity(pixels.data.len());
    for pixel in pixels.data.as_chunks::<4>().0 {
        let part = ((light_of(*pixel) - low) / (high - low)).clamp(0.0, 1.0);
        // A little more contrast in the middle, as on press.
        let color = dark.mix(light, part * part * (3.0 - 2.0 * part));
        data.extend([color.b, color.g, color.r, 255]);
    }
    Pixels { width: pixels.width, height: pixels.height, data }
}

/// The artwork as a print screen: dots that grow with the light. `side` is the size of the
/// new picture, and `step` the distance of the dots in it.
pub fn half_tone(pixels: &Pixels, side: u32, step: f32, ground: Color, dot: Color) -> Pixels {
    let (low, high) = stretch(pixels);
    // Dark dots on light paper grow with the shadow instead.
    let shadow = dot.luminance() < ground.luminance();
    let (w, h) = (pixels.width as f32, pixels.height as f32);
    let square = w.min(h);
    let light = |x: f32, y: f32| {
        // The middle of the picture, so that nothing is stretched.
        let at =
            |v: f32, whole: f32| ((v / side as f32 - 0.5) * square + whole / 2.0).clamp(0.0, whole - 1.0);
        let index = (at(y, h) as usize * pixels.width as usize + at(x, w) as usize) * 4;
        let pixel = &pixels.data[index..index + 4];
        let light = ((light_of([pixel[0], pixel[1], pixel[2], 0]) - low) / (high - low)).clamp(0.0, 1.0);
        if shadow { 1.0 - light } else { light }
    };
    let (sin, cos) = std::f32::consts::FRAC_PI_4.sin_cos();
    let mut data = Vec::with_capacity((side * side * 4) as usize);
    for y in 0..side {
        for x in 0..side {
            let (fx, fy) = (x as f32 + 0.5, y as f32 + 0.5);
            let (u, v) = ((fx * cos + fy * sin) / step, (fy * cos - fx * sin) / step);
            let (mu, mv) = (u.floor() + 0.5, v.floor() + 0.5);
            let (mx, my) = ((mu * cos - mv * sin) * step, (mu * sin + mv * cos) * step);
            // The light in the middle of the dot decides about its size.
            let radius = light(mx, my).powf(0.8).sqrt() * step * 0.72;
            let far = (fx - mx).hypot(fy - my);
            let color = ground.mix(dot, (radius - far + 0.5).clamp(0.0, 1.0));
            data.extend([color.b, color.g, color.r, 255]);
        }
    }
    Pixels { width: side, height: side, data }
}

/// How light a colour of the screen really is, from its byte.
fn linear(value: f32) -> f32 {
    (value / 255.0).max(0.0).powf(2.2)
}

/// The part of a picture that a stage of this shape should show: where most is to be
/// seen, but rather in the middle. In parts of the picture: left, top, width and height.
pub fn focus(art: &Pixels, aspect: f32) -> (f32, f32, f32, f32) {
    const CELLS: usize = 40;
    let own = art.width as f32 / art.height.max(1) as f32;
    let (w, h) = if aspect >= own { (1.0, own / aspect) } else { (aspect / own, 1.0) };
    let cell = |x: usize, y: usize| {
        let at = |v: usize, whole: u32| (v * whole as usize / CELLS).min(whole as usize - 1);
        let index = (at(y, art.height) * art.width as usize + at(x, art.width)) * 4;
        light_of([art.data[index], art.data[index + 1], art.data[index + 2], 0])
    };
    // How much changes from one place to the next, in each row and column.
    let mut busy = [[0.0f32; CELLS]; 2];
    for y in 1..CELLS {
        for x in 1..CELLS {
            let change = (cell(x, y) - cell(x - 1, y)).abs() + (cell(x, y) - cell(x, y - 1)).abs();
            busy[0][x] += change;
            busy[1][y] += change;
        }
    }
    let best = |busy: &[f32; CELLS], part: f32| {
        let long = ((part * CELLS as f32) as usize).clamp(1, CELLS);
        let worth = |from: usize| {
            let off = (from as f32 / (CELLS - long).max(1) as f32 - 0.5).abs();
            busy[from..from + long].iter().sum::<f32>() * (1.0 - 0.45 * off)
        };
        let from = (0..=CELLS - long).max_by(|a, b| worth(*a).total_cmp(&worth(*b))).unwrap_or(0);
        (from as f32 / CELLS as f32).min(1.0 - part)
    };
    (best(&busy[0], w), best(&busy[1], h), w, h)
}

/// The artwork over a whole stage. Players only give small pictures, so it is enlarged
/// softly and gets a little grain, as a photograph would when it is printed this large.
/// `words` is where the lyric stands, from 0 to 1. There it goes over into `paper` just as
/// far as `ink` needs to be read.
pub fn full_bleed(art: &Pixels, aspect: f32, words: Rect, paper: Color, ink: Color) -> Pixels {
    const LONG: f32 = 960.0;
    let (w, h) = if aspect >= 1.0 { (LONG, LONG / aspect) } else { (LONG * aspect, LONG) };
    let (w, h) = (w.max(8.0) as usize, h.max(8.0) as usize);
    let (left, top, wide, high) = focus(art, aspect);
    let (aw, ah) = (art.width as usize, art.height as usize);
    // Four neighbours in each direction, weighted by a curve without corners.
    let curve = |t: f32| {
        let (t2, t3) = (t * t, t * t * t);
        [
            (1.0 - 3.0 * t + 3.0 * t2 - t3) / 6.0,
            (4.0 - 6.0 * t2 + 3.0 * t3) / 6.0,
            (1.0 + 3.0 * t + 3.0 * t2 - 3.0 * t3) / 6.0,
            t3 / 6.0,
        ]
    };
    let spots = |count: usize, from: f32, part: f32, whole: usize| -> Vec<([usize; 4], [f32; 4])> {
        (0..count)
            .map(|i| {
                let at = (from + part * (i as f32 + 0.5) / count as f32) * whole as f32 - 0.5;
                let first = at.floor();
                let near = |k: usize| (first as isize - 1 + k as isize).clamp(0, whole as isize - 1) as usize;
                (std::array::from_fn(near), curve(at - first))
            })
            .collect()
    };
    let (columns, rows) = (spots(w, left, wide, aw), spots(h, top, high, ah));
    // First every row of the artwork, then between them.
    let used =
        rows.iter().flat_map(|(near, _)| near).fold((usize::MAX, 0), |(a, b), y| (a.min(*y), b.max(*y)));
    let mut lines = vec![[0.0f32; 3]; (used.1 - used.0 + 1) * w];
    for y in used.0..=used.1 {
        for (x, (near, weights)) in columns.iter().enumerate() {
            let mut sum = [0.0f32; 3];
            for (column, weight) in near.iter().zip(weights) {
                let index = (y * aw + column) * 4;
                for (total, value) in sum.iter_mut().zip(&art.data[index..index + 3]) {
                    *total += f32::from(*value) * weight;
                }
            }
            lines[(y - used.0) * w + x] = sum;
        }
    }
    let mut made: Vec<[f32; 3]> = Vec::with_capacity(w * h);
    for (near, weights) in &rows {
        for x in 0..w {
            let mut sum = [0.0f32; 3];
            for (row, weight) in near.iter().zip(weights) {
                let from = lines[(row - used.0) * w + x];
                for (total, value) in sum.iter_mut().zip(from) {
                    *total += value * weight;
                }
            }
            made.push(sum);
        }
    }
    let bright = |c: &[f32; 3]| linear(c[0]) * 0.0722 + linear(c[1]) * 0.7152 + linear(c[2]) * 0.2126;
    let veil = [paper.b, paper.g, paper.r].map(f32::from);
    // What is hard to read on: bright places for light ink, dark ones for dark ink.
    let mut under: Vec<f32> = Vec::new();
    for y in (0..h).step_by(7) {
        for x in (0..w).step_by(7) {
            if words.contains((x as f32 + 0.5) / w as f32, (y as f32 + 0.5) / h as f32) {
                under.push(bright(&made[y * w + x]));
            }
        }
    }
    under.sort_by(f32::total_cmp);
    let dark = ink.luminance() > paper.luminance();
    let pick = if dark { 0.96 } else { 0.04 };
    let worst = under.get((under.len() as f32 * pick) as usize).copied().unwrap_or(0.5);
    let contrast = |ground: f32| {
        let ink = ink.luminance();
        (ink.max(ground) + 0.05) / (ink.min(ground) + 0.05)
    };
    let (mut strong, own) = (0.12f32, paper.luminance());
    while strong < 0.94 {
        // The colours are mixed as bytes, so the light has to be worked out from those.
        let mixed = worst.powf(1.0 / 2.2) * (1.0 - strong) + own.powf(1.0 / 2.2) * strong;
        // Dark words need more, because the quiet ones beside them are only grey.
        if contrast(mixed.powf(2.2)) >= if dark { 5.4 } else { 9.0 } {
            break;
        }
        strong += 0.02;
    }
    let weak = strong * 0.30;
    let mut data = Vec::with_capacity(w * h * 4);
    for (index, color) in made.iter().enumerate() {
        let (x, y) = ((index % w) as f32 / w as f32, (index / w) as f32 / h as f32);
        let away = |v: f32, from: f32, long: f32| (from - v).max(v - from - long).max(0.0);
        let far = (away(x, words.x, words.w).hypot(away(y, words.y, words.h)) / 0.42).min(1.0);
        let far = far * far * (3.0 - 2.0 * far);
        let part = strong + (weak - strong) * far;
        let grain = (super::words::chance(index, 77) - 0.5) * 9.0;
        for (value, veil) in color.iter().zip(veil) {
            data.push((value * (1.0 - part) + veil * part + grain).clamp(0.0, 255.0) as u8);
        }
        data.push(255);
    }
    Pixels { width: w as u32, height: h as u32, data }
}

/// A dark place with one pool of light, in the colours of the song.
pub fn low_light(colours: &Colours, aspect: f32, seed: usize) -> Pixels {
    const LONG: f32 = 640.0;
    let (w, h) = if aspect >= 1.0 { (LONG, LONG / aspect) } else { (LONG * aspect, LONG) };
    let (w, h) = (w.max(8.0) as usize, h.max(8.0) as usize);
    let pick = |salt: usize| super::words::chance(seed, salt);
    let (cx, cy) = (0.62 + 0.3 * pick(11), 0.10 + 0.3 * pick(12));
    let deep = colours.paper.mix(Color::BLACK, if colours.dark { 0.35 } else { 0.05 });
    let lamp = colours.paper.mix(colours.accent, 0.34);
    let mut data = Vec::with_capacity(w * h * 4);
    for y in 0..h {
        for x in 0..w {
            let (u, v) = (x as f32 / w as f32, y as f32 / h as f32);
            let far = ((u - cx) * aspect.min(1.8)).hypot(v - cy) / 1.05;
            let light = (1.0 - far.min(1.0)).powi(2);
            let color = deep.mix(lamp, light);
            let grain = (super::words::chance(y * w + x, 78) - 0.5) * 5.0;
            for value in [color.b, color.g, color.r] {
                data.push((f32::from(value) + grain).clamp(0.0, 255.0) as u8);
            }
            data.push(255);
        }
    }
    Pixels { width: w as u32, height: h as u32, data }
}

/// The middle of a picture that is not square.
pub fn square(pixels: &Pixels) -> Pixels {
    let side = pixels.width.min(pixels.height);
    let (left, top) = ((pixels.width - side) / 2, (pixels.height - side) / 2);
    let row = |y: u32| {
        let from = ((top + y) * pixels.width + left) as usize * 4;
        &pixels.data[from..from + side as usize * 4]
    };
    Pixels { width: side, height: side, data: (0..side).flat_map(row).copied().collect() }
}

/// A sleeve for a song without artwork: a few printed forms, always the same for the same
/// name. It says nothing about the song and does not pretend to be its cover.
pub fn sleeve(seed: usize) -> Pixels {
    const SIDE: u32 = 480;
    let (one, two) = PAIRS[seed % PAIRS.len()];
    let (one, two, paper, black) = (rgb(one), rgb(two), rgb(0xEAE4D8), rgb(0x17151A));
    let pick = |salt: usize| super::words::chance(seed, salt);
    let ground = if pick(1) < 0.5 { one } else { paper };
    let (disc, bar) = if ground == one { (paper, two) } else { (one, black) };
    let (cx, cy, r) = (0.3 + 0.4 * pick(2), 0.32 + 0.3 * pick(3), 0.22 + 0.14 * pick(4));
    let (level, thick) = (0.62 + 0.2 * pick(5), 0.05 + 0.16 * pick(6));
    let split = pick(7) < 0.5;
    let mut data = Vec::with_capacity((SIDE * SIDE * 4) as usize);
    let soft = |edge: f32| (0.5 - edge * SIDE as f32).clamp(0.0, 1.0);
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (u, v) = ((x as f32 + 0.5) / SIDE as f32, (y as f32 + 0.5) / SIDE as f32);
            let mut color = ground;
            let far = (u - cx).hypot(v - cy) - r;
            let half = if split { far.max(u - cx) } else { far };
            color = color.mix(disc, soft(half));
            if split {
                color = color.mix(bar, soft(far.max(cx - u)));
            }
            color = color.mix(bar, soft((v - level).abs() - thick / 2.0));
            data.extend([color.b, color.g, color.r, 255]);
        }
    }
    Pixels { width: SIDE, height: SIDE, data }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ink_can_be_read_in_every_scheme_for_every_song() {
        let covers = [
            None,
            Some([rgb(0xF5E04A), rgb(0xF5B0A0), rgb(0xFFFFFF)]),
            Some([rgb(0x1020F5), rgb(0x2030F0), rgb(0x3040F0)]),
            Some([rgb(0x20F560), rgb(0xF520E0), rgb(0x20F0F5)]),
        ];
        for scheme in Scheme::ALL {
            for cover in covers {
                for seed in 0..PAIRS.len() {
                    for light in [false, true] {
                        let c = Colours::of(*scheme, cover, seed, light);
                        assert!(c.ink.contrast(c.paper) >= 4.5, "{scheme:?} {cover:?} {c:?}");
                        assert!(c.soft.contrast(c.paper) >= 4.4, "{scheme:?} {cover:?} {c:?}");
                        // Only for large type and shapes.
                        assert!(c.accent.contrast(c.paper) >= 3.0, "{scheme:?} {cover:?} {c:?}");
                    }
                }
            }
        }
    }

    /// Words over the artwork can be read, whatever it shows, and the rest of it stays.
    #[test]
    fn a_line_over_any_artwork_can_be_read_and_nothing_is_stretched() {
        let flat = |v: u8| Pixels { width: 90, height: 90, data: [v, v, v, 255].repeat(90 * 90) };
        let words = Rect::new(0.05, 0.5, 0.6, 0.4);
        for (paper, ink) in [(rgb(0x14100F), rgb(0xF4F1EA)), (rgb(0xEFEBE2), rgb(0x141317))] {
            for value in [0, 90, 170, 255] {
                for aspect in [16.0 / 9.0, 9.0 / 16.0, 3.4] {
                    let made = full_bleed(&flat(value), aspect, words, paper, ink);
                    assert!((made.width as f32 / made.height as f32 / aspect - 1.0).abs() < 0.02);
                    let at = |u: f32, v: f32| {
                        let x = (u * made.width as f32) as usize;
                        let y = (v * made.height as f32) as usize;
                        let i = (y * made.width as usize + x) * 4;
                        Color::rgb(made.data[i + 2], made.data[i + 1], made.data[i])
                    };
                    let contrast = at(0.3, 0.7).contrast(ink);
                    assert!(contrast >= 4.3, "{value} {aspect}: {contrast}");
                }
            }
        }
        // A bright artwork is still bright where no words are.
        let made = full_bleed(&flat(230), 1.8, words, rgb(0x14100F), rgb(0xF4F1EA));
        assert!(made.data[(made.width as usize - 3) * 4] > 150);
        // The busy part of a picture is what is shown.
        let mut art = flat(20);
        for y in 0..24usize {
            for x in 0..90usize {
                let v = if (x / 3 + y / 3) % 2 == 0 { 240 } else { 10 };
                art.data[(y * 90 + x) * 4..][..3].fill(v);
            }
        }
        let (_, top, _, high) = focus(&art, 2.0);
        assert!(top < 0.2 && (high - 0.5).abs() < 0.01, "{top}");
    }

    #[test]
    fn the_same_name_always_gives_the_same_look_and_pictures_keep_their_size() {
        assert_eq!(seed("Björk - Jóga"), seed("Björk - Jóga"));
        assert_ne!(seed("a"), seed("b"));
        assert_eq!(sleeve(7).data, sleeve(7).data);
        let made = sleeve(3);
        let tones = two_tones(&made, Color::BLACK, Color::WHITE);
        assert_eq!((tones.width, tones.data.len()), (made.width, made.data.len()));
        let grey = Pixels { width: 4, height: 2, data: vec![90; 32] };
        let dots = half_tone(&grey, 64, 6.0, Color::BLACK, Color::WHITE);
        assert_eq!(dots.data.len(), 64 * 64 * 4);
    }
}
