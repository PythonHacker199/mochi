//! Moving pictures for behind the desktop icons, drawn by MOCHI itself.
//!
//! Every scene is a function of time, so it needs no memory of earlier frames,
//! can be paused anywhere, and looks the same in the gallery and on the desktop.

use std::cell::RefCell;
use std::f32::consts::TAU;

use mochi_design::Color;
use mochi_design::mascot::Expression;
use mochi_design::prefs::Design;
use mochi_design::shape::{Path, Point, Shape};
use mochi_paint::{Align, Block, Canvas, Rect, Resources};

use crate::sound::{BANDS, Bands};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scene {
    Clouds,
    Stars,
    Aurora,
    Rain,
    Snow,
    Petals,
    Fireflies,
    Waves,
    Code,
    Sound,
    /// Compositions of flat planes. They change so slowly that nobody sees it happen.
    Court,
    Dusk,
    Room,
    Grid,
    Letters,
}

/// Wallpapers that belong together.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Collection {
    Architecture,
    Nature,
    Sky,
    Graphic,
}

impl Collection {
    pub const ALL: [Self; 4] = [Self::Architecture, Self::Nature, Self::Sky, Self::Graphic];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Architecture => "Architecture",
            Self::Nature => "Nature",
            Self::Sky => "Sky",
            Self::Graphic => "Graphic",
        }
    }

    pub const fn about(self) -> &'static str {
        match self {
            Self::Architecture => "Walls, light and long shadows",
            Self::Nature => "Water, snow, petals and trees",
            Self::Sky => "Clouds by day, stars by night",
            Self::Graphic => "Type, shapes and signs",
        }
    }

    pub fn scenes(self) -> impl Iterator<Item = Scene> {
        Scene::ALL.into_iter().filter(move |scene| scene.collection() == self)
    }
}

impl Scene {
    pub const ALL: [Self; 15] = [
        Self::Court,
        Self::Dusk,
        Self::Room,
        Self::Clouds,
        Self::Stars,
        Self::Aurora,
        Self::Rain,
        Self::Snow,
        Self::Petals,
        Self::Fireflies,
        Self::Waves,
        Self::Grid,
        Self::Letters,
        Self::Code,
        Self::Sound,
    ];

    pub const fn collection(self) -> Collection {
        match self {
            Self::Court | Self::Dusk | Self::Room => Collection::Architecture,
            Self::Snow | Self::Petals | Self::Fireflies | Self::Waves | Self::Rain => Collection::Nature,
            Self::Clouds | Self::Stars | Self::Aurora => Collection::Sky,
            Self::Grid | Self::Letters | Self::Code | Self::Sound => Collection::Graphic,
        }
    }

    /// About the darkest and the lightest colour of it, to choose an ink before it is drawn.
    pub const fn tones(self, dark: bool) -> (Color, Color) {
        match (self, dark) {
            (Self::Clouds | Self::Court | Self::Grid | Self::Letters | Self::Room, false)
            | (Self::Petals, _) => (Color::rgb(190, 205, 226), Color::rgb(250, 248, 246)),
            (Self::Waves | Self::Dusk, _) => (Color::rgb(28, 30, 60), Color::rgb(214, 142, 132)),
            (Self::Snow, _) => (Color::rgb(44, 62, 110), Color::rgb(170, 190, 226)),
            _ => (Color::rgb(10, 14, 30), Color::rgb(70, 82, 118)),
        }
    }

    /// Milliseconds between two pictures. What hardly moves needs few of them.
    pub const fn pace(self) -> u32 {
        match self {
            Self::Court | Self::Dusk | Self::Room | Self::Grid => 1000,
            // Only Mochi blinks there.
            Self::Letters => 100,
            _ => 33,
        }
    }

    /// The name in the settings file.
    pub const fn slug(self) -> &'static str {
        match self {
            Self::Clouds => "clouds",
            Self::Stars => "stars",
            Self::Aurora => "aurora",
            Self::Rain => "rain",
            Self::Snow => "snow",
            Self::Petals => "petals",
            Self::Fireflies => "fireflies",
            Self::Waves => "waves",
            Self::Code => "code",
            Self::Sound => "sound",
            Self::Court => "court",
            Self::Dusk => "dusk",
            Self::Room => "room",
            Self::Grid => "grid",
            Self::Letters => "letters",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Clouds => "Drifting clouds",
            Self::Stars => "Night sky",
            Self::Aurora => "Northern lights",
            Self::Rain => "Rainy evening",
            Self::Snow => "Silent snow",
            Self::Petals => "Blossom wind",
            Self::Fireflies => "Fireflies",
            Self::Waves => "Evening sea",
            Self::Code => "Falling code",
            Self::Sound => "Dancing Mochi",
            Self::Court => "White court",
            Self::Dusk => "City at dusk",
            Self::Room => "Grey room",
            Self::Grid => "Open grid",
            Self::Letters => "Big letters",
        }
    }

    pub fn from_slug(slug: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scene| scene.slug() == slug)
    }
}

/// A number from 0 to 1 that only depends on its inputs.
fn chance(index: usize, what: u32) -> f32 {
    let mut x = (index as u32).wrapping_mul(0x9E37_79B9) ^ what.wrapping_mul(0x85EB_CA6B);
    x = (x ^ (x >> 15)).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ (x >> 12)).wrapping_mul(0x297A_2D39);
    ((x ^ (x >> 15)) >> 8) as f32 / 16_777_216.0
}

const fn rgb(hex: u32) -> Color {
    Color::rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// Signs for the falling code. Making text is slow, so they are kept.
#[derive(Default)]
pub struct Painter {
    signs: RefCell<Vec<Block>>,
}

struct Stage<'a> {
    canvas: &'a Canvas<'a>,
    w: f32,
    h: f32,
    /// Seconds.
    t: f32,
    /// 1.0 on a screen that is 900 high.
    s: f32,
}

impl Painter {
    /// Fills `w` by `h` DIPs. `time` is in seconds.
    #[allow(clippy::too_many_arguments)]
    pub fn draw(
        &self,
        scene: Scene,
        canvas: &Canvas,
        res: &Resources,
        design: &Design,
        (w, h): (f32, f32),
        time: f32,
        bands: &Bands,
    ) {
        let stage = Stage { canvas, w, h, t: time, s: h / 900.0 };
        canvas.clipped(Rect::new(0.0, 0.0, w, h), || match scene {
            Scene::Clouds => stage.clouds(design),
            Scene::Stars => stage.stars(),
            Scene::Aurora => stage.aurora(),
            Scene::Rain => stage.rain(),
            Scene::Snow => stage.snow(),
            Scene::Petals => stage.petals(),
            Scene::Fireflies => stage.fireflies(),
            Scene::Waves => stage.waves(),
            Scene::Code => stage.code(res, &self.signs),
            Scene::Sound => stage.sound(design, bands),
            Scene::Court => stage.court(design),
            Scene::Dusk => stage.dusk(),
            Scene::Room => stage.room(design),
            Scene::Grid => stage.grid(design),
            Scene::Letters => stage.letters(design),
        });
    }
}

impl Stage<'_> {
    fn plane(&self, points: &[(f32, f32)], color: Color) {
        let at = |(x, y): (f32, f32)| (x * self.w, y * self.h);
        let first = at(points[0]);
        let path = points[1..].iter().fold(Path::start(first.0, first.1), |path, point| {
            let (x, y) = at(*point);
            path.to(x, y)
        });
        self.canvas.fill_shape(&Shape::Path(path.close()), color);
    }

    /// An opening with a round top. `x` is its middle; everything is in heights of the screen.
    fn arch(&self, x: f32, top: f32, half: f32, foot: f32, color: Color) {
        let (x, half, top, foot) = (x, half * self.h, top * self.h, foot * self.h);
        let round = Path::arc(Point(x, top + half), half, half, 180.0, 180.0);
        self.canvas.fill_shape(&Shape::Path(round.to(x + half, foot).to(x - half, foot).close()), color);
    }

    /// Two walls, a stair and an opening to the sky. The shadow goes with the sun.
    fn court(&self, design: &Design) {
        let night = design.theme.is_dark();
        let [sky, wall, shade, floor, deep, step] = if night {
            [0x26315A, 0x4A5070, 0x363B58, 0x2C3048, 0x1C2036, 0x5B6284].map(rgb)
        } else {
            [0xA8D8F0, 0xF4F2EC, 0xDDD9D0, 0xE9E6DE, 0xB9C3CE, 0xFFFFFF].map(rgb)
        };
        let (w, h) = (self.w, self.h);
        let ratio = h / w;
        self.canvas.fill(Rect::new(0.0, 0.0, w, h), 0.0, sky);
        // The low wall on the right, with the sky above it.
        self.plane(&[(0.56, 0.46), (1.0, 0.40), (1.0, 1.0), (0.56, 1.0)], shade);
        self.plane(&[(0.56, 0.46), (1.0, 0.40), (1.0, 0.415), (0.56, 0.478)], step);
        // The high wall on the left, and a way through it.
        self.plane(&[(0.0, 0.0), (0.56, 0.0), (0.56, 1.0), (0.0, 1.0)], wall);
        let middle = w * 0.27;
        self.arch(middle, 0.20, 0.17, 0.80, deep);
        self.arch(middle + 0.045 * h, 0.235, 0.135, 0.80, sky);
        // The sun needs an hour from one side to the other.
        let sun = (self.t / 3600.0 * TAU).sin() * 0.05;
        let dark = rgb(0x1B2440).fade(if night { 0.30 } else { 0.10 });
        self.plane(&[(0.40 + sun, 0.0), (0.56, 0.0), (0.56, 0.80), (0.47 + sun, 0.80)], dark);
        self.plane(&[(0.56, 0.478), (0.70 + sun, 0.458), (0.86 + sun, 0.80), (0.56, 0.80)], dark);
        self.plane(&[(0.0, 0.80), (1.0, 0.80), (1.0, 1.0), (0.0, 1.0)], floor);
        self.plane(
            &[(0.12 + sun, 0.80), (0.42 + sun, 0.80), (0.60 + sun * 2.0, 1.0), (0.24 + sun * 2.0, 1.0)],
            dark,
        );
        let count = 7usize;
        for i in 0..count {
            let (left, rise) = (0.60 + 0.05 * i as f32, 0.8 - 0.044 * (i + 1) as f32);
            let edge = left + 0.05 * (count - i) as f32;
            self.plane(&[(left, rise), (edge, rise), (edge, rise + 0.044), (left, rise + 0.044)], wall);
            self.plane(&[(left, rise), (edge, rise), (edge, rise + 0.010), (left, rise + 0.010)], step);
        }
        // Somebody has found the best seat.
        let size = 0.085 * h;
        let seat = (0.60 + 0.05 * 4.0 + 0.004) * w;
        let top = (0.8 - 0.044 * 5.0) * h - size * 88.0 / 120.0;
        let face = if night { Expression::Sleepy } else { Expression::Calm };
        if size * ratio > 0.0 {
            self.canvas.mascot(seat, top, size, face, 0.0, &design.theme.mascot);
        }
    }

    /// Flat bands of an evening sky behind three rows of houses.
    fn dusk(&self) {
        let bands = [0x141832, 0x1F2347, 0x3A2F5E, 0x6A4270, 0xA85B72, 0xE08B70, 0xF4B98A];
        let mut top = 0.0;
        for (i, color) in bands.into_iter().enumerate() {
            let tall = 0.20 - 0.018 * i as f32;
            self.canvas.fill(Rect::new(0.0, top * self.h, self.w, self.h), 0.0, rgb(color));
            top += tall;
        }
        self.canvas.circle(self.w * 0.30, self.h * 0.66, self.h * 0.13, rgb(0xFBE0B4));
        let rows = [(0x4A2F58, 26, 0.60, 0.20), (0x2A2145, 19, 0.70, 0.22), (0x12122A, 13, 0.80, 0.20)];
        for (row, (color, count, level, spread)) in rows.into_iter().enumerate() {
            let mut x = -0.01f32;
            for i in 0..count * 2 {
                if x > 1.0 {
                    break;
                }
                let key = row * 100 + i;
                let wide = (0.6 + 0.9 * chance(key, 1)) / count as f32;
                let tall = level - spread * chance(key, 2).powi(2);
                let house = Rect::new(x * self.w, tall * self.h, wide * self.w + 1.0, self.h);
                self.canvas.fill(house, 0.0, rgb(color));
                if row > 0 {
                    self.windows(house, key, row);
                }
                x += wide;
            }
        }
    }

    /// Lit windows. Now and then somebody comes home, or goes to bed.
    fn windows(&self, house: Rect, key: usize, row: usize) {
        let step = self.h * (0.016 + 0.006 * row as f32);
        let (columns, floors) =
            (((house.w - step) / step) as usize, ((self.h - house.y) / (step * 1.5)) as usize);
        for column in 0..columns.min(24) {
            for floor in 0..floors.min(22) {
                let window = key * 577 + column * 31 + floor;
                let round = (self.t / 90.0 + chance(window, 5)).floor() as u32;
                if chance(window, 7 + round % 64) > 0.17 {
                    continue;
                }
                let place =
                    (house.x + step * (column as f32 + 0.75), house.y + step * 1.5 * (floor as f32 + 0.6));
                let light = if chance(window, 6) > 0.8 { rgb(0xA8D8F0) } else { rgb(0xF6CF94) };
                let lit = Rect::new(place.0, place.1, step * 0.45, step * 0.62);
                self.canvas.fill(lit, 0.0, light.fade(0.45 + 0.4 * chance(window, 8)));
            }
        }
    }

    /// A disc behind a slab, in greys only.
    fn room(&self, design: &Design) {
        let dark = design.theme.is_dark();
        let [wall, floor, disc, slab, side, shadow] = if dark {
            [0x1C1C20, 0x141417, 0x3A3A41, 0x2A2A2F, 0x222226, 0x0C0C0E].map(rgb)
        } else {
            [0xDEDEE1, 0xCDCDD2, 0xF6F6F7, 0xEAEAEC, 0xC2C2C8, 0xAFAFB6].map(rgb)
        };
        let (w, h) = (self.w, self.h);
        self.canvas.fill(Rect::new(0.0, 0.0, w, h), 0.0, wall);
        self.canvas.fill(Rect::new(0.0, h * 0.78, w, h * 0.22), 0.0, floor);
        let slow = (self.t / 1800.0 * TAU).sin();
        let x = w * (0.36 + 0.02 * slow);
        self.canvas.circle(x, h * 0.44, h * 0.30, disc);
        self.plane(
            &[(0.40, 0.78), (0.56, 0.78), (0.80 + 0.05 * slow, 1.0), (0.56 + 0.05 * slow, 1.0)],
            shadow,
        );
        self.plane(&[(0.40, 0.14), (0.54, 0.14), (0.54, 0.78), (0.40, 0.78)], slab);
        self.plane(&[(0.54, 0.14), (0.56, 0.17), (0.56, 0.775), (0.54, 0.78)], side);
    }

    /// The working drawing of a poster: columns, one circle, one bar.
    fn grid(&self, design: &Design) {
        let color = &design.theme.color;
        let (w, h) = (self.w, self.h);
        self.canvas.fill(Rect::new(0.0, 0.0, w, h), 0.0, color.background);
        let line = color.text.fade(0.10);
        for column in 1..12u8 {
            self.canvas.fill(Rect::new(w / 12.0 * f32::from(column), 0.0, 1.0, h), 0.0, line);
        }
        for row in 1..8u8 {
            self.canvas.fill(Rect::new(0.0, h / 8.0 * f32::from(row), w, 1.0), 0.0, line);
        }
        let slow = (self.t / 2400.0 * TAU).sin();
        let unit = w / 12.0;
        self.canvas.circle(unit * 3.0, h * (0.80 + 0.03 * slow), h * 0.46, color.accent);
        self.canvas.fill(Rect::new(unit * 4.0, h / 8.0 * 2.0, unit * 3.0, h / 8.0), 0.0, color.companion);
        self.canvas.fill(Rect::new(unit, h / 8.0, unit * 2.0, 14.0 * self.s), 0.0, color.text);
        self.canvas.fill(Rect::new(unit * 6.0, h / 8.0 * 5.0, unit, h / 8.0 * 3.0), 0.0, color.text);
    }

    /// The word MOCHI, larger than the screen.
    fn letters(&self, design: &Design) {
        let color = &design.theme.color;
        let (ground, ink) = if design.theme.is_dark() {
            (color.background, color.surface_raised)
        } else {
            (color.accent, color.accent.mix(Color::WHITE, 0.42))
        };
        self.canvas.fill(Rect::new(0.0, 0.0, self.w, self.h), 0.0, ground);
        let height = (self.h * 0.60).max(self.w * 0.30);
        let blink = if self.t.rem_euclid(6.1) < 0.2 { 1.0 } else { 0.0 };
        let mochi = Some((&design.theme.mascot, Expression::Calm, blink));
        self.canvas.wordmark((-height * 0.30, self.h * 0.96 - height), height, ink, mochi);
    }

    fn sky(&self, colors: &[Color]) {
        let last = (colors.len() - 1).max(1) as f32;
        let stops: Vec<_> = colors.iter().enumerate().map(|(i, c)| (i as f32 / last, *c)).collect();
        self.canvas.gradient(Rect::new(0.0, 0.0, self.w, self.h), 0.0, &stops, (0.0, 0.0), (0.0, self.h));
    }

    /// Land or water: a soft line from edge to edge, filled to the bottom.
    fn ground(&self, line: impl Fn(f32) -> f32) -> Shape {
        let steps = 72;
        let mut path = Path::start(0.0, self.h + 2.0);
        for step in 0..=steps {
            let x = self.w * step as f32 / steps as f32;
            path = path.to(x, line(x));
        }
        Shape::Path(path.to(self.w, self.h + 2.0).close())
    }

    /// Wraps a moving position, with room outside both edges.
    fn around(at: f32, size: f32, margin: f32) -> f32 {
        (at + margin).rem_euclid(size + margin * 2.0) - margin
    }

    fn night(&self, count: usize, lowest: f32) {
        for i in 0..count {
            let blink = 0.55 + 0.45 * (self.t * (0.4 + chance(i, 3) * 1.4) + chance(i, 4) * TAU).sin();
            let size = (0.6 + chance(i, 5).powi(3) * 1.7) * self.s.max(0.35);
            let (x, y) = (chance(i, 1) * self.w, chance(i, 2) * self.h * lowest);
            self.canvas.circle(x, y, size, Color::WHITE.fade(0.25 + 0.65 * blink * chance(i, 6)));
        }
    }

    fn clouds(&self, design: &Design) {
        let scene = &design.theme.scene;
        let dark = scene.top.luminance() < 0.3;
        let stops = [(0.0, scene.top), (0.55, scene.middle), (1.0, scene.bottom)];
        let all = Rect::new(0.0, 0.0, self.w, self.h);
        self.canvas.gradient(all, 0.0, &stops, (0.0, 0.0), (self.w * 0.35, self.h));
        if dark {
            self.night(70, 0.6);
        }
        for i in 0..13 {
            let near = i as f32 / 12.0;
            let width = self.h * (0.16 + 0.30 * near);
            let speed = self.h * (0.004 + 0.012 * near);
            let x = Self::around(chance(i, 1) * self.w * 1.5 + self.t * speed, self.w, width);
            let y = self.h * (0.06 + 0.80 * (i as f32 * 0.618).fract())
                + (self.t * 0.16 + i as f32).sin() * 5.0 * self.s;
            self.canvas.cloud(x, y, width, Color::WHITE.fade(if dark { 0.05 } else { 0.16 + 0.14 * near }));
        }
        // Now and then Mochi drifts past.
        let width = self.h * 0.13;
        let x = Self::around(self.w * 0.55 + self.t * self.h * 0.013, self.w, width * 2.0);
        let y = self.h * 0.60 + (self.t * 0.55).sin() * 10.0 * self.s;
        let blink = if self.t.rem_euclid(5.3) < 0.14 { 1.0 } else { 0.0 };
        let face = if dark { Expression::Sleepy } else { Expression::Calm };
        self.canvas.mascot(x, y, width, face, blink, &design.theme.mascot);
    }

    fn stars(&self) {
        self.sky(&[rgb(0x070A1C), rgb(0x141A3F), rgb(0x3A2F63), rgb(0x6B4A78)]);
        self.canvas.light(self.w * 0.30, self.h * 0.34, self.h * 0.55, rgb(0x5A4BA8).fade(0.28));
        self.canvas.light(self.w * 0.52, self.h * 0.22, self.h * 0.42, rgb(0x3C6FB0).fade(0.22));
        self.night(190, 0.86);
        let (x, y, r) = (self.w * 0.80, self.h * 0.20, self.h * 0.052);
        self.canvas.light(x, y, r * 4.0, rgb(0xFFF1CF).fade(0.34));
        self.canvas.circle(x, y, r, rgb(0xFFF4DC));
        for (dx, dy, size) in [(-0.3, -0.2, 0.22), (0.28, 0.30, 0.16), (0.18, -0.42, 0.11)] {
            self.canvas.circle(x + r * dx, y + r * dy, r * size, rgb(0xE7D8B8));
        }
        // A shooting star every eight seconds, each time somewhere else.
        let round = (self.t / 8.0).floor();
        let part = (self.t - round * 8.0) / 0.9;
        if part < 1.0 {
            let i = round as usize;
            let (x, y) = (self.w * (0.1 + 0.6 * chance(i, 11)), self.h * (0.05 + 0.3 * chance(i, 12)));
            let reach = self.h * 0.34;
            let head = (x + reach * part, y + reach * part * 0.42);
            let fade = (part * std::f32::consts::PI).sin();
            for step in 0..9 {
                let back = step as f32 * 0.018 * self.h;
                let from = (head.0 - back, head.1 - back * 0.42);
                let to = (from.0 - 0.018 * self.h, from.1 - 0.018 * 0.42 * self.h);
                let strength = fade * (1.0 - step as f32 / 9.0);
                self.canvas.line(from, to, 2.2 * self.s, Color::WHITE.fade(strength * 0.9));
            }
        }
        self.hills(&[(0.88, 0.030, 2.1, rgb(0x2A2350)), (0.93, 0.022, 3.4, rgb(0x15122E))]);
    }

    fn hills(&self, rows: &[(f32, f32, f32, Color)]) {
        for (index, (level, height, bends, color)) in rows.iter().enumerate() {
            let shape = self.ground(|x| {
                let at = x / self.w * TAU * bends + index as f32 * 1.7;
                self.h * (level - height * at.sin() - height * 0.5 * (at * 1.9).cos())
            });
            self.canvas.fill_shape(&shape, *color);
        }
    }

    fn aurora(&self) {
        self.sky(&[rgb(0x050B1E), rgb(0x0B2038), rgb(0x123B4A), rgb(0x0D2433)]);
        self.night(130, 0.75);
        let curtains = [(0.30, rgb(0x4DF0B4), 0.0), (0.22, rgb(0x57B8FF), 2.4), (0.38, rgb(0xB57BFF), 4.1)];
        for (index, (level, color, phase)) in curtains.into_iter().enumerate() {
            let edge = |x: f32| {
                let at = x / self.w * TAU;
                let slow = self.t * (0.10 + 0.03 * index as f32);
                self.h
                    * (level
                        + 0.075 * (at * 0.8 + slow + phase).sin()
                        + 0.035 * (at * 2.3 - slow * 1.6 + phase).sin()
                        + 0.014 * (at * 5.7 + slow * 2.6).sin())
            };
            let tall = self.h * (0.34 + 0.05 * (self.t * 0.21 + phase).sin());
            let shine = 0.46 + 0.12 * (self.t * 0.33 + phase).sin();
            let stops =
                [(0.0, color.fade(0.0)), (0.70, color.fade(0.5)), (0.95, color), (1.0, color.fade(0.0))];
            // Narrow strips let the light end in a ragged, living edge. They start on
            // whole pixels, so there are no seams.
            let step = (self.w / 240.0).ceil();
            let strips = (0..(self.w / step) as usize + 1).map(|i| {
                let x = i as f32 * step;
                let at = x / self.w * TAU;
                let ripple = 0.60
                    + 0.22 * (at * 9.0 + self.t * 0.55 + phase).sin()
                    + 0.18 * (at * 23.0 - self.t * 0.8 + phase).sin();
                let low = edge(x);
                let top = low - tall * (0.55 + 0.45 * ripple);
                (Rect::new(x, top, step, low - top), shine * ripple)
            });
            self.canvas.gradient_strips(&stops, strips);
        }
        self.hills(&[(0.86, 0.040, 1.6, rgb(0x0A1B2A)), (0.92, 0.028, 2.9, rgb(0x050D17))]);
        self.trees(26, 0.965, rgb(0x03080F), 0.15);
    }

    /// A row of fir trees.
    fn trees(&self, count: usize, level: f32, color: Color, size: f32) {
        for i in 0..count {
            let x = (i as f32 + chance(i, 21)) / count as f32 * self.w;
            let high = self.h * size * (0.45 + 0.75 * chance(i, 22));
            let foot = self.h * (level + 0.05);
            let mut path = Path::start(x, foot - high);
            for step in 1..=4 {
                let part = step as f32 / 4.0;
                let wide = high * 0.20 * part;
                path = path
                    .to(x + wide, foot - high * (1.0 - part))
                    .to(x + wide * 0.55, foot - high * (1.0 - part));
            }
            for step in (1..=4).rev() {
                let part = step as f32 / 4.0;
                let wide = high * 0.20 * part;
                path = path
                    .to(x - wide * 0.55, foot - high * (1.0 - part))
                    .to(x - wide, foot - high * (1.0 - part));
            }
            self.canvas.fill_shape(&Shape::Path(path.close()), color);
        }
    }

    fn rain(&self) {
        self.sky(&[rgb(0x141B30), rgb(0x2B3355), rgb(0x59507A), rgb(0x2A2B45)]);
        // Lights of a town, far out of focus.
        for i in 0..26 {
            let color = [rgb(0xFFC37A), rgb(0xFF8FA3), rgb(0x8FD3FF), rgb(0xFFE3A8)][i % 4];
            let breathe = 0.8 + 0.2 * (self.t * 0.5 + i as f32 * 1.3).sin();
            let (x, y) = (chance(i, 1) * self.w, self.h * (0.50 + 0.26 * chance(i, 2)));
            let r = self.h * (0.014 + 0.030 * chance(i, 3));
            self.canvas.circle(x, y, r, color.fade(0.13 * breathe));
            self.canvas.circle(x, y, r * 0.82, color.fade(0.13 * breathe));
            self.canvas.light(x, self.h * 1.0 - (y - self.h * 0.78), r * 2.6, color.fade(0.16 * breathe));
        }
        let water = self.h * 0.80;
        let stops = [(0.0, rgb(0x1B1E36).fade(0.0)), (1.0, rgb(0x10132A))];
        let floor = Rect::new(0.0, water, self.w, self.h - water);
        self.canvas.gradient(floor, 0.0, &stops, (0.0, water), (0.0, self.h));
        for i in 0..150 {
            let near = chance(i, 3);
            let speed = self.h * (0.75 + 0.75 * near);
            let y = Self::around(chance(i, 2) * self.h * 2.0 + self.t * speed, self.h, self.h * 0.06);
            let x = Self::around(chance(i, 1) * self.w - y * 0.08, self.w, 20.0);
            let long = self.h * (0.018 + 0.032 * near);
            let color = rgb(0xCFE2FF).fade(0.10 + 0.22 * near);
            self.canvas.line((x, y), (x - long * 0.08, y + long), (0.7 + near) * self.s.max(0.4), color);
        }
        for i in 0..20 {
            let time = self.t * 0.8 + chance(i, 6);
            let (part, round) = (time.fract(), time as usize * 31 + i);
            let (x, y) =
                (chance(round, 7) * self.w, water + (self.h - water) * (0.1 + 0.85 * chance(round, 8)));
            let r = self.h * 0.030 * part * (0.5 + (y - water) / (self.h - water));
            let ring = Shape::Ellipse { c: (x, y).into(), rx: r, ry: r * 0.30 };
            self.canvas.stroke_shape(&ring, 1.2 * self.s.max(0.5), rgb(0xCFE2FF).fade(0.40 * (1.0 - part)));
        }
    }

    fn snow(&self) {
        self.sky(&[rgb(0x1D2B53), rgb(0x41558A), rgb(0x8FA3CB), rgb(0xD5DEEF)]);
        self.night(50, 0.35);
        self.hills(&[(0.74, 0.045, 1.3, rgb(0x9DB0D3)), (0.82, 0.035, 2.2, rgb(0xC3D0E8))]);
        self.trees(20, 0.86, rgb(0x4A5F8C), 0.20);
        self.hills(&[(0.92, 0.022, 1.7, rgb(0xEEF3FB))]);
        for i in 0..150 {
            let near = chance(i, 3).powi(2);
            let y =
                Self::around(chance(i, 2) * self.h + self.t * self.h * (0.025 + 0.07 * near), self.h, 12.0);
            let sway = (self.t * (0.3 + chance(i, 4) * 0.5) + chance(i, 5) * TAU).sin();
            let drift = self.t * self.h * 0.012 + sway * self.h * 0.018;
            let x = Self::around(chance(i, 1) * self.w + drift, self.w, 12.0);
            let size = (1.1 + 3.6 * near) * self.s.max(0.35);
            self.canvas.circle(x, y, size, Color::WHITE.fade(0.50 + 0.45 * near));
        }
    }

    fn petals(&self) {
        self.sky(&[rgb(0xFFE6EF), rgb(0xFBCFE0), rgb(0xE6C6F0), rgb(0xC9D5F7)]);
        self.canvas.light(self.w * 0.74, self.h * 0.24, self.h * 0.62, Color::WHITE.fade(0.60));
        for (x, y, w) in [(0.08, 0.16, 0.30), (0.52, 0.30, 0.24), (0.30, 0.62, 0.36)] {
            let x = Self::around(self.w * x + self.t * self.h * 0.006, self.w, self.h * w);
            self.canvas.cloud(x, self.h * y, self.h * w, Color::WHITE.fade(0.30));
        }
        self.hills(&[(0.84, 0.035, 1.4, rgb(0xD9B4DC)), (0.91, 0.028, 2.3, rgb(0xC79BCB))]);
        for i in 0..62 {
            let near = chance(i, 3);
            let y =
                Self::around(chance(i, 2) * self.h + self.t * self.h * (0.03 + 0.05 * near), self.h, 24.0);
            let gust = (self.t * 0.24).sin() * self.h * 0.06;
            let wave = (self.t * (0.5 + chance(i, 4)) + chance(i, 5) * TAU).sin() * self.h * 0.02;
            let x = chance(i, 1) * self.w + self.t * self.h * (0.04 + 0.04 * near) + gust + wave;
            let x = Self::around(x, self.w, 24.0);
            let r = self.h * (0.006 + 0.009 * near);
            // Seen from the side, a turning petal gets narrow.
            let flat = 0.35 + 0.65 * (self.t * (0.9 + chance(i, 6)) + i as f32).sin().abs();
            let petal = Path::start(x, y - r)
                .curve((x + r * flat, y - r * 0.8), (x + r * 0.9 * flat, y + r * 0.6), (x, y + r))
                .curve((x - r * 0.9 * flat, y + r * 0.6), (x - r * flat, y - r * 0.8), (x, y - r))
                .close();
            let color = [rgb(0xF79DBD), rgb(0xFFC1D5), rgb(0xF4B3D9)][i % 3].fade(0.60 + 0.40 * near);
            let angle = self.t * (0.4 + chance(i, 7)) + chance(i, 8) * TAU;
            self.canvas.turned(x, y, angle, || self.canvas.fill_shape(&Shape::Path(petal), color));
        }
    }

    fn fireflies(&self) {
        self.sky(&[rgb(0x0A1B24), rgb(0x12343A), rgb(0x1E4B43), rgb(0x0C211F)]);
        self.night(60, 0.4);
        self.canvas.light(self.w * 0.5, self.h * 0.58, self.h * 0.60, rgb(0x8FD6A0).fade(0.16));
        self.trees(16, 0.82, rgb(0x0E2B2D), 0.62);
        self.trees(13, 0.93, rgb(0x071A1C), 0.85);
        self.hills(&[(0.955, 0.010, 1.2, rgb(0x04100F))]);
        // Grass.
        for i in 0..130 {
            let x = (i as f32 + chance(i, 31)) / 130.0 * self.w;
            let high = self.h * (0.04 + 0.07 * chance(i, 32));
            let bend = ((self.t * 0.7 + x * 0.006).sin() * 0.16 + chance(i, 33) * 0.4 - 0.2) * high;
            let wide = self.h * 0.0035;
            let blade = Path::start(x - wide, self.h)
                .curve(
                    (x - wide, self.h - high * 0.5),
                    (x + bend * 0.4, self.h - high * 0.8),
                    (x + bend, self.h - high),
                )
                .curve(
                    (x + bend * 0.5, self.h - high * 0.6),
                    (x + wide, self.h - high * 0.4),
                    (x + wide, self.h),
                )
                .close();
            self.canvas.fill_shape(&Shape::Path(blade), rgb(0x04100F));
        }
        for i in 0..34 {
            let (a, b) = (self.t * (0.10 + 0.14 * chance(i, 4)), self.t * (0.13 + 0.12 * chance(i, 5)));
            let x = self.w * (chance(i, 1) + 0.05 * (a + chance(i, 6) * TAU).sin() + 0.02 * (b * 2.3).cos());
            let y = self.h * (0.38 + 0.52 * chance(i, 2) + 0.05 * (b + chance(i, 7) * TAU).cos());
            let glow = (self.t * (0.5 + 0.6 * chance(i, 8)) + chance(i, 9) * TAU).sin().max(0.0).powf(0.7);
            let r = self.h * (0.012 + 0.022 * chance(i, 3));
            self.canvas.light(x, y, r * (0.7 + 0.5 * glow), rgb(0xE4FF9A).fade(0.75 * glow));
            self.canvas.circle(x, y, r * 0.11, rgb(0xFFFFE0).fade(0.25 + 0.75 * glow));
        }
    }

    fn waves(&self) {
        self.sky(&[rgb(0x4C4A86), rgb(0xB56A98), rgb(0xFF9F86), rgb(0xFFD3A1)]);
        let (x, y, r) = (self.w * 0.62, self.h * 0.55, self.h * 0.095);
        self.canvas.light(x, y, r * 5.0, rgb(0xFFE2A8).fade(0.55));
        self.canvas.circle(x, y, r, rgb(0xFFF0CC));
        for (cx, cy, w) in [(0.10, 0.20, 0.34), (0.44, 0.12, 0.24), (0.78, 0.30, 0.30)] {
            let x = Self::around(self.w * cx + self.t * self.h * 0.005, self.w, self.h * w);
            self.canvas.cloud(x, self.h * cy, self.h * w, rgb(0xFFE4DC).fade(0.22));
        }
        let colors = [rgb(0xD98A9B), rgb(0xA96C9A), rgb(0x76558F), rgb(0x4B4179), rgb(0x2C2C5A)];
        for (index, color) in colors.into_iter().enumerate() {
            let near = index as f32;
            let level = 0.60 + 0.085 * near;
            let shape = self.ground(|x| {
                let at = x / self.h * (5.2 - near * 0.65);
                let way = if index % 2 == 0 { 1.0 } else { -1.0 };
                let go = self.t * (0.35 + 0.07 * near) * way;
                self.h
                    * (level + 0.006 * (1.0 + near) * ((at + go).sin() + 0.5 * (at * 2.1 - go * 1.4).sin()))
            });
            self.canvas.fill_shape(&shape, color.fade(0.92));
        }
        // The sun on the water.
        for i in 0..15 {
            let down = i as f32 / 14.0;
            let y = self.h * (0.615 + 0.30 * down);
            let wide = r * (0.35 + 0.9 * down) * (0.6 + 0.4 * (self.t * 1.3 + i as f32 * 2.1).sin());
            let shift = (self.t * 0.8 + i as f32).sin() * r * 0.16;
            let color = rgb(0xFFE9C0).fade(0.42 * (1.0 - down * 0.8));
            self.canvas.line((x + shift - wide, y), (x + shift + wide, y), 2.6 * self.s, color);
        }
    }

    fn code(&self, res: &Resources, signs: &RefCell<Vec<Block>>) {
        self.sky(&[rgb(0x04100C), rgb(0x061811), rgb(0x03090A)]);
        let size = 19.0;
        if signs.borrow().is_empty() {
            let all = "0123456789ABCDEFXYZ<>=+*{}[]#/:;?!&%$";
            let made = all.chars().filter_map(|sign| {
                let text = sign.to_string();
                self.canvas.try_make(|| res.block(&text, size, 100.0, "Cascadia Mono", Align::Left))
            });
            *signs.borrow_mut() = made.collect();
        }
        let signs = signs.borrow();
        if signs.is_empty() {
            return;
        }
        let scale = self.s.max(0.22);
        let (column, row) = (30.0 * scale, 24.0 * scale);
        let rows = (self.h / row) as i32 + 1;
        for i in 0..(self.w / column) as usize + 1 {
            let tail = 8 + (chance(i, 2) * 10.0) as i32;
            let speed = 4.0 + 8.0 * chance(i, 3);
            let whole = (rows + tail) as f32 * (1.0 + chance(i, 4) * 0.6);
            let head = (self.t * speed + chance(i, 1) * whole).rem_euclid(whole) as i32;
            let far = 0.35 + 0.65 * chance(i, 5);
            for step in 0..tail {
                let line = head - step;
                if !(0..rows).contains(&line) {
                    continue;
                }
                // A sign changes now and then, the first one all the time.
                let beat = if step == 0 { self.t * 9.0 } else { self.t * 0.5 + chance(i, line as u32) * 7.0 };
                let pick = chance(i * 131 + line as usize, 40 + beat as u32);
                let block = &signs[(pick * signs.len() as f32) as usize % signs.len()];
                let fade = (1.0 - step as f32 / tail as f32).powf(1.4) * far;
                let color = if step == 0 { rgb(0xE6FFF1).fade(far) } else { rgb(0x4DE39A).fade(fade * 0.85) };
                let (x, y) = (i as f32 * column, line as f32 * row);
                self.canvas.posed(0.0, 0.0, scale, (x, y), || self.canvas.block(block, 0.0, 0.0, color));
            }
        }
    }

    fn sound(&self, design: &Design, bands: &Bands) {
        self.sky(&[rgb(0x12122B), rgb(0x26204F), rgb(0x3B2A5E), rgb(0x191735)]);
        self.night(80, 1.0);
        let (x, y) = (self.w / 2.0, self.h * 0.50);
        let bass = bands[..6].iter().sum::<f32>() / 6.0;
        let loud = bands.iter().sum::<f32>() / BANDS as f32;
        let r = self.h * (0.165 + 0.018 * bass);
        self.canvas.light(x, y, r * (2.3 + bass), rgb(0x8E7BFF).fade(0.28 + 0.35 * bass));
        // The ring is mirrored, so the bass is at the bottom on both sides.
        let bars = BANDS * 2;
        for i in 0..bars {
            let band = if i < BANDS { i } else { bars - 1 - i };
            let rest = 0.035 + 0.025 * (self.t * 1.2 + i as f32 * 0.4).sin();
            let long = self.h * (0.012 + 0.20 * bands[band].max(rest));
            let angle = (i as f32 + 0.5) / bars as f32 * TAU;
            let (dx, dy) = (-angle.sin(), angle.cos());
            let color = rgb(0x7FE7FF).mix(rgb(0xFF8FC8), band as f32 / BANDS as f32);
            let from = (x + dx * r, y + dy * r);
            let to = (x + dx * (r + long), y + dy * (r + long));
            self.canvas.line(from, to, r * 0.030, color);
        }
        let width = r * 1.30;
        let hop = (bass * 0.10) * r;
        let face = if loud > 0.02 { Expression::Delighted } else { Expression::Sleepy };
        let place = (x - width / 2.0, y - width * 0.36 - hop);
        self.canvas.mascot(place.0, place.1, width, face, 0.0, &design.theme.mascot);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_lead_back_to_their_scene() {
        for scene in Scene::ALL {
            assert_eq!(Scene::from_slug(scene.slug()), Some(scene));
        }
        assert_eq!(Scene::from_slug("C:\\film.mp4"), None);
    }

    #[test]
    fn chance_is_even_and_always_the_same() {
        let all: Vec<f32> = (0..4000).map(|i| chance(i, 7)).collect();
        assert!(all.iter().all(|v| (0.0..1.0).contains(v)));
        let middle = all.iter().sum::<f32>() / 4000.0;
        assert!((middle - 0.5).abs() < 0.03, "{middle}");
        assert_eq!(chance(12, 3), chance(12, 3));
        assert_ne!(chance(12, 3), chance(13, 3));
    }
}
