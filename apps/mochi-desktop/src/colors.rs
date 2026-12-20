//! Gradients for the notch, and the colours of a cover.

use mochi_design::Color;
use mochi_design::prefs::Design;
use serde::{Deserialize, Serialize};

use crate::apps::Pixels;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Gradient {
    /// The cover of the song, or else the theme.
    #[default]
    Cover,
    Theme,
    Sunset,
    Ocean,
    Candy,
    Aurora,
    Ember,
    /// White and grey.
    Moonlight,
}

/// Three colours, from left to right.
pub type Trio = [Color; 3];

const fn rgb(hex: u32) -> Color {
    Color::rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Gradient {
    pub const ALL: [Self; 8] = [
        Self::Cover,
        Self::Theme,
        Self::Sunset,
        Self::Ocean,
        Self::Candy,
        Self::Aurora,
        Self::Ember,
        Self::Moonlight,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Cover => "From the cover",
            Self::Theme => "From the theme",
            Self::Sunset => "Sunset",
            Self::Ocean => "Ocean",
            Self::Candy => "Candy",
            Self::Aurora => "Aurora",
            Self::Ember => "Ember",
            Self::Moonlight => "Moonlight",
        }
    }

    /// Bright enough to be seen on black.
    pub fn trio(self, design: &Design, cover: Option<Trio>) -> Trio {
        let theme = || {
            let color = &design.theme.color;
            [color.accent, color.companion, color.accent.mix(Color::WHITE, 0.35)]
        };
        let trio = match self {
            Self::Cover => cover.unwrap_or_else(theme),
            Self::Theme => theme(),
            Self::Sunset => [rgb(0xFF8A5C), rgb(0xFF5E9C), rgb(0x9B6BFF)],
            Self::Ocean => [rgb(0x3FE0D0), rgb(0x3D9BFF), rgb(0x7A7BFF)],
            Self::Candy => [rgb(0xFF9AD5), rgb(0xB9A2FF), rgb(0x8FD6FF)],
            Self::Aurora => [rgb(0x62F5A5), rgb(0x3DC9E8), rgb(0xA77BFF)],
            Self::Ember => [rgb(0xFFD166), rgb(0xFF7B3D), rgb(0xF0436B)],
            Self::Moonlight => [rgb(0xFFFFFF), rgb(0xA9B4CC), rgb(0xE6ECFA)],
        };
        trio.map(|color| color.readable_on(&[rgb(0x08080B)], 4.5))
    }
}

/// The trio as stops that can run around without a seam. `turn` moves them, from 0 to 1.
pub fn stops(trio: Trio, turn: f32, alpha: f32) -> [(f32, Color); 7] {
    std::array::from_fn(|i| {
        let place = i as f32 / 6.0;
        let at = (place + turn).rem_euclid(1.0) * 3.0;
        let from = at as usize % 3;
        (place, trio[from].mix(trio[(from + 1) % 3], at.fract()).fade(alpha))
    })
}

/// The three strongest colours of a cover that differ from each other.
/// `None` for a cover without colours.
pub fn of_cover(cover: &Pixels) -> Option<Trio> {
    const HUES: usize = 18;
    let mut sums = [[0.0f32; 4]; HUES];
    let mut grey = 0.0;
    // Every seventh pixel is enough for this.
    for pixel in cover.data.as_chunks::<4>().0.iter().step_by(7) {
        let [b, g, r] = [pixel[0], pixel[1], pixel[2]].map(|v| f32::from(v) / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let vivid = max - min;
        grey += 0.02;
        if vivid < 0.08 {
            continue;
        }
        let hue = if max == r {
            ((g - b) / vivid).rem_euclid(6.0)
        } else if max == g {
            (b - r) / vivid + 2.0
        } else {
            (r - g) / vivid + 4.0
        };
        let sum = &mut sums[((hue / 6.0 * HUES as f32) as usize).min(HUES - 1)];
        let weight = vivid * vivid;
        for (total, value) in sum.iter_mut().zip([r, g, b, 1.0]) {
            *total += value * weight;
        }
    }
    let mut found: Vec<usize> = Vec::new();
    for _ in 0..3 {
        let far = |hue: usize| {
            found.iter().all(|other| {
                let apart = hue.abs_diff(*other);
                apart.min(HUES - apart) >= 2
            })
        };
        let best = (0..HUES).filter(|hue| far(*hue)).max_by(|a, b| sums[*a][3].total_cmp(&sums[*b][3]));
        found.extend(best.filter(|hue| sums[*hue][3] > grey * 0.03));
    }
    let color = |hue: usize| {
        let [r, g, b, weight] = sums[hue];
        let top = (r.max(g).max(b) / weight).max(0.01);
        // As bright as it can be: it has to glow on black.
        let [r, g, b] = [r, g, b].map(|v| (v / weight / top * 245.0) as u8);
        Color::rgb(r, g, b)
    };
    let main = color(*found.first()?);
    let second = found.get(1).map_or(main.mix(Color::WHITE, 0.45), |hue| color(*hue));
    let third = found.get(2).map_or(main.mix(second, 0.5), |hue| color(*hue));
    Some([main, second, third])
}

#[cfg(test)]
mod tests {
    use super::*;
    use mochi_design::Preferences;

    fn cover(colors: &[[u8; 3]]) -> Pixels {
        let data = (0..70 * 70)
            .flat_map(|i| {
                let [r, g, b] = colors[i * colors.len() / (70 * 70)];
                [b, g, r, 255]
            })
            .collect();
        Pixels { width: 70, height: 70, data }
    }

    #[test]
    fn a_cover_gives_its_own_colours_and_grey_gives_none() {
        let [one, two, _] =
            of_cover(&cover(&[[200, 30, 30], [200, 30, 30], [20, 40, 160]])).expect("colours");
        assert!(one.r > 200 && one.b < 80, "{one:?}");
        assert!(two.b > 200 && two.r < 80, "{two:?}");
        assert!(of_cover(&cover(&[[90, 90, 90], [240, 240, 240]])).is_none());
        assert!(of_cover(&cover(&[[0, 0, 0]])).is_none());
    }

    #[test]
    fn every_gradient_can_be_seen_on_black_and_has_no_seam() {
        let design = Preferences::default().resolve(true);
        for gradient in Gradient::ALL {
            let trio = gradient.trio(&design, Some([Color::rgb(10, 0, 60); 3]));
            assert!(trio.iter().all(|c| c.contrast(Color::rgb(8, 8, 11)) >= 4.4), "{gradient:?}");
            for turn in [0.0, 0.37, 0.99] {
                let stops = stops(trio, turn, 1.0);
                assert_eq!(stops[0].1, stops[6].1);
            }
        }
    }
}
