//! The colours of a composition. They belong to the song: from its artwork, or, if there
//! is none, from its name. The same song always looks the same.

use mochi_design::Color;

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
