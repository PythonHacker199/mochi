//! sRGB colour with the WCAG contrast maths the themes are checked against.

use serde::Deserialize;

/// An 8-bit sRGB colour with straight (not premultiplied) alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(try_from = "String")]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const BLACK: Self = Self::rgb(0, 0, 0);
    pub const WHITE: Self = Self::rgb(255, 255, 255);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Parses `#RRGGBB` or `#RRGGBBAA`.
    pub fn from_hex(text: &str) -> Option<Self> {
        let digits = text.strip_prefix('#')?;
        if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let value = u32::from_str_radix(digits, 16).ok()?;
        match digits.len() {
            6 => {
                let [_, r, g, b] = value.to_be_bytes();
                Some(Self::rgb(r, g, b))
            }
            8 => {
                let [r, g, b, a] = value.to_be_bytes();
                Some(Self { r, g, b, a })
            }
            _ => None,
        }
    }

    /// `#RRGGBB`. Alpha is dropped; use [`Color::opacity`] for it.
    pub fn to_hex(self) -> String {
        format!("#{:02X}{:02X}{:02X}", self.r, self.g, self.b)
    }

    /// Alpha as 0.0 to 1.0.
    pub fn opacity(self) -> f32 {
        f32::from(self.a) / 255.0
    }

    /// The same colour with its alpha multiplied by `factor`.
    pub fn fade(self, factor: f32) -> Self {
        let a = (f32::from(self.a) * factor.clamp(0.0, 1.0)).round() as u8;
        Self { a, ..self }
    }

    /// Blends towards `other`; 0.0 is `self`, 1.0 is `other`.
    pub fn mix(self, other: Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| (f32::from(a) + (f32::from(b) - f32::from(a)) * t).round() as u8;
        Self {
            r: lerp(self.r, other.r),
            g: lerp(self.g, other.g),
            b: lerp(self.b, other.b),
            a: lerp(self.a, other.a),
        }
    }

    /// What this colour looks like painted on an opaque `backdrop`.
    pub fn over(self, backdrop: Self) -> Self {
        let opaque = Self { a: 255, ..self };
        backdrop.mix(opaque, self.opacity())
    }

    /// WCAG relative luminance, ignoring alpha.
    pub fn luminance(self) -> f32 {
        let linear = |channel: u8| {
            let c = f32::from(channel) / 255.0;
            if c <= 0.040_45 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * linear(self.r) + 0.7152 * linear(self.g) + 0.0722 * linear(self.b)
    }

    /// WCAG contrast ratio, from 1.0 to 21.0.
    pub fn contrast(self, other: Self) -> f32 {
        let (a, b) = (self.luminance(), other.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The closest shade of this colour that reaches `ratio` on every backdrop.
    ///
    /// It keeps the hue and moves HSL lightness in small steps.
    /// Mixing with black instead would turn pastels grey: their colour is a small
    /// difference between large channel values. If no shade satisfies every
    /// backdrop, the best extreme (black or white) is returned.
    pub fn readable_on(self, backdrops: &[Self], ratio: f32) -> Self {
        let worst = |c: Self| backdrops.iter().map(|b| c.contrast(*b)).fold(f32::MAX, f32::min);
        if worst(self) >= ratio {
            return self;
        }
        let (pole, end) =
            if worst(Self::BLACK) >= worst(Self::WHITE) { (Self::BLACK, 0.0) } else { (Self::WHITE, 1.0) };
        let (h, s, l) = self.hsl();
        (1..=100)
            .map(|step| step as f32 / 100.0)
            // Deep colours look stronger than pale ones at equal saturation, so it eases off.
            .map(|t| Self::from_hsl(h, s * (1.0 - 0.45 * t), l + (end - l) * t))
            .find(|c| worst(*c) >= ratio)
            .unwrap_or(pole)
    }

    /// Hue in sixths of a turn, then saturation and lightness from 0.0 to 1.0.
    fn hsl(self) -> (f32, f32, f32) {
        let [r, g, b] = [self.r, self.g, self.b].map(|v| f32::from(v) / 255.0);
        let (max, min) = (r.max(g).max(b), r.min(g).min(b));
        let (chroma, l) = (max - min, (max + min) / 2.0);
        if chroma == 0.0 {
            return (0.0, 0.0, l);
        }
        let h = if max == r {
            ((g - b) / chroma).rem_euclid(6.0)
        } else if max == g {
            (b - r) / chroma + 2.0
        } else {
            (r - g) / chroma + 4.0
        };
        (h, chroma / (1.0 - (2.0 * l - 1.0).abs()), l)
    }

    fn from_hsl(h: f32, s: f32, l: f32) -> Self {
        let chroma = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let channel = |offset: f32| {
            // Distance around the wheel from this channel's own hue, 0.0 to 3.0.
            let away = ((h - offset + 3.0).rem_euclid(6.0) - 3.0).abs();
            let level = l - chroma / 2.0 + chroma * (2.0 - away).clamp(0.0, 1.0);
            (level * 255.0).round().clamp(0.0, 255.0) as u8
        };
        Self::rgb(channel(0.0), channel(2.0), channel(4.0))
    }
}

impl TryFrom<String> for Color {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::from_hex(&text).ok_or_else(|| format!("`{text}` is not a #RRGGBB colour"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hex_round_trips_and_rejects_bad_input() {
        assert_eq!(Color::from_hex("#A8D8F0").map(Color::to_hex).as_deref(), Some("#A8D8F0"));
        assert_eq!(Color::from_hex("#A8D8F080").map(|c| c.a), Some(0x80));
        for bad in ["", "#", "A8D8F0", "#12345", "#GGGGGG", "#+12345", "#é1234"] {
            assert_eq!(Color::from_hex(bad), None, "{bad}");
        }
    }

    #[test]
    fn contrast_matches_wcag_reference_values() {
        assert!((Color::BLACK.contrast(Color::WHITE) - 21.0).abs() < 0.01);
        // #767676 is the well-known lightest grey that passes 4.5:1 on white.
        let grey = Color::rgb(0x76, 0x76, 0x76);
        assert!((grey.contrast(Color::WHITE) - 4.54).abs() < 0.01);
    }

    #[test]
    fn hsl_round_trips() {
        for hex in [
            "#A8D8F0", "#F3C6D8", "#C8C0F2", "#202638", "#FF0000", "#00FF00", "#0000FF", "#808080",
            "#000000", "#FFFFFF",
        ] {
            let color = Color::from_hex(hex).expect(hex);
            let (h, s, l) = color.hsl();
            assert_eq!(Color::from_hsl(h, s, l), color, "{hex}");
        }
    }

    #[test]
    fn deep_partner_of_a_pastel_stays_colourful() {
        let pink = Color::rgb(0xF3, 0xC6, 0xD8).readable_on(&[Color::WHITE], 4.5);
        assert!(pink.r > pink.g + 60, "{} looks grey", pink.to_hex());
    }

    #[test]
    fn readable_on_fixes_every_accent_without_touching_good_ones() {
        let light = [Color::WHITE, Color::rgb(0xF7, 0xF8, 0xFC)];
        for r in (0..=255).step_by(51) {
            for g in (0..=255).step_by(51) {
                for b in (0..=255).step_by(51) {
                    let fixed = Color::rgb(r, g, b).readable_on(&light, 4.5);
                    assert!(light.iter().all(|bg| fixed.contrast(*bg) >= 4.5));
                }
            }
        }
        let navy = Color::rgb(0x20, 0x26, 0x38);
        assert_eq!(navy.readable_on(&light, 4.5), navy);
    }
}
