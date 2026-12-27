//! What all of MusicVerse has in common: type, room, colour and movement.
//!
//! The rules are few. One accent colour at a time. Text stands on a grid of 8. Large
//! type is set tight, type for reading has air. Things move once, when something
//! happens, and then stand still.
//!
//! Movement never decides *when* a line comes. That is the song's clock alone; here is
//! only how a line looks shortly before and after its time.

use mochi_design::Color;
use mochi_design::prefs::DEFAULT_FONT;
use mochi_paint::Lettering;

use super::{Face, Motion};
use crate::colors::Trio;

/// All distances are multiples of this, in DIPs.
pub const GRID: f32 = 8.0;
/// Between the edge of a composition and what is in it.
pub const MARGIN: f32 = GRID * 4.0;

/// What a piece of text is for. The size, weight and air follow from that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Voice {
    /// The line that is sung, in a look for watching from afar.
    Subtitle,
    /// The same as printed verse, for reading.
    Verse,
    /// Large serif, for a page of a magazine.
    Headline,
    /// As large as there is room.
    Poster,
    /// Quiet and airy.
    Whisper,
    Typewriter,
    Console,
    /// The lines around the one that is sung.
    Around,
    /// Names, notes and numbers.
    Note,
}

/// Sizes grow by about a third each: 13, 17, 22, 30, 40, 54, 72.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Type {
    pub font: &'static str,
    pub size: f32,
    pub weight: i32,
    pub spacing: f32,
    /// Height of a row, in sizes.
    pub leading: f32,
}

impl Voice {
    pub const fn spec(self) -> Type {
        let sans = DEFAULT_FONT;
        let (font, size, weight, spacing, leading) = match self {
            Self::Subtitle => (sans, 40.0, 600, 0.0, 1.22),
            Self::Verse => ("Sitka Text", 26.0, 400, 0.0, 1.44),
            Self::Headline => ("Sitka Banner", 72.0, 600, -0.8, 1.02),
            Self::Poster => (sans, 84.0, 800, -1.6, 1.0),
            Self::Whisper => ("Sitka Display", 44.0, 400, 0.4, 1.3),
            Self::Typewriter => ("Courier New", 24.0, 700, 0.0, 1.4),
            Self::Console => ("Cascadia Mono", 17.0, 400, 0.0, 1.5),
            Self::Around => (sans, 22.0, 500, 0.0, 1.3),
            Self::Note => (sans, 13.0, 600, 0.2, 1.4),
        };
        Type { font, size, weight, spacing, leading }
    }

    /// With the font that the person wants, if they want another one.
    pub fn lettering<'a>(self, face: Face, theme: &'a str) -> Lettering<'a> {
        let spec = self.spec();
        let own = if self == Self::Note { None } else { face.font() };
        let font = own.unwrap_or(spec.font);
        let font = if font == DEFAULT_FONT { theme } else { font };
        Lettering { font, size: spec.size, weight: spec.weight, narrow: false, spacing: spec.spacing }
    }
}

/// The colours of a composition: one ink in three strengths, and one accent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub ink: Color,
    /// Still to come, or already over.
    pub soft: Color,
    /// Rules, and what is only there for order.
    pub faint: Color,
    pub accent: Color,
    /// Around the letters, so that they can be read on any picture.
    pub shade: Color,
}

impl Palette {
    /// The accent keeps its hue but not its loudness: colours for a gradient are too
    /// bright for words.
    fn accent(trio: Trio, ink: Color, ground: Color) -> Color {
        let [main, other, _] = trio;
        // White and grey themes have no accent, so the words stay in ink.
        let vivid = |c: Color| c.r.max(c.g).max(c.b) - c.r.min(c.g).min(c.b);
        let from = if vivid(main) >= vivid(other) { main } else { other };
        from.mix(ink, 0.22).readable_on(&[ground], 4.5)
    }

    pub fn on_dark(trio: Trio) -> Self {
        let ink = Color::rgb(250, 249, 246);
        let ground = Color::rgb(28, 28, 32);
        Self {
            ink,
            soft: ink.fade(0.72),
            faint: ink.fade(0.24),
            accent: Self::accent(trio, ink, ground),
            shade: Color::BLACK.fade(0.62),
        }
    }

    pub fn on_light(trio: Trio) -> Self {
        let ink = Color::rgb(26, 26, 30);
        let ground = Color::rgb(238, 236, 232);
        Self {
            ink,
            soft: ink.fade(0.74),
            faint: ink.fade(0.26),
            accent: Self::accent(trio, ink, ground),
            shade: Color::WHITE.fade(0.72),
        }
    }

    /// Straight on a wallpaper. That can have any colour, so the accent keeps closer to the
    /// ink than on a surface of our own.
    pub fn on_picture(trio: Trio, light: bool) -> Self {
        let palette = if light { Self::on_light(trio) } else { Self::on_dark(trio) };
        let part = if light { 0.25 } else { 0.42 };
        Self { accent: palette.accent.mix(palette.ink, part), ..palette }
    }

    pub fn fade(&self, by: f32) -> Self {
        Self {
            ink: self.ink.fade(by),
            soft: self.soft.fade(by),
            faint: self.faint.fade(by),
            accent: self.accent.fade(by),
            shade: self.shade.fade(by),
        }
    }
}

/// Quick at first and soft at the end, for what arrives.
pub fn arrive(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// Soft at both ends, for what goes from one place to another.
pub fn glide(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Lengths in seconds, and distances in DIPs.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moves {
    /// A line starts to come so long before its time, so that it can be read when it is
    /// sung and not only when the movement has ended.
    pub lead: f64,
    pub line: f64,
    pub word: f64,
    /// A line goes away when nothing follows.
    pub leave: f64,
    /// How far a line travels.
    pub far: f32,
    /// How much something may grow, as a part of its size.
    pub grow: f32,
    /// Whether backgrounds may move slowly.
    pub drift: bool,
    /// Nothing moves; things only change.
    pub still: bool,
}

impl Moves {
    pub const fn of(motion: Motion, still: bool) -> Self {
        let (lead, line, word, leave, far, grow, drift) = match motion {
            _ if still => (0.0, 0.0, 0.0, 0.0, 0.0, 0.0, false),
            Motion::Subtle => (0.10, 0.24, 0.10, 0.5, 0.0, 0.0, false),
            Motion::Balanced => (0.14, 0.34, 0.13, 0.6, 10.0, 0.02, true),
            Motion::Expressive => (0.18, 0.48, 0.18, 0.7, 26.0, 0.08, true),
        };
        Self { lead, line, word, leave, far, grow, drift, still }
    }

    /// 0 before, 1 when something that belongs to `start` has arrived. It is more than
    /// half there at `start` itself.
    pub fn come(&self, now: f64, start: f64) -> f32 {
        if self.line <= 0.0 {
            return f32::from(u8::from(now >= start));
        }
        arrive(((now - start + self.lead) / self.line) as f32)
    }

    /// The same for a word: it lights up at its time and not before.
    pub fn light(&self, now: f64, start: f64) -> f32 {
        if self.word <= 0.0 {
            return f32::from(u8::from(now >= start));
        }
        arrive(((now - start) / self.word) as f32)
    }

    /// For two lines in the same place: how strong the old one and the new one are. The old
    /// one is gone before the new one can be read, so they are never mixed up.
    pub fn swap(come: f32) -> (f32, f32) {
        ((1.0 - come / 0.34).max(0.0), ((come - 0.22) / 0.66).clamp(0.0, 1.0))
    }

    /// 1, and 0 when it is gone. It has gone at `end`.
    pub fn stay(&self, now: f64, end: f64) -> f32 {
        if self.leave <= 0.0 {
            return f32::from(u8::from(now < end));
        }
        glide(((end - now) / self.leave) as f32)
    }
}

#[cfg(test)]
mod tests {
    use mochi_design::Preferences;

    use super::*;
    use crate::colors::Gradient;

    /// Movement must not make a line late.
    #[test]
    fn a_line_can_be_read_at_its_time_in_every_strength() {
        for motion in Motion::ALL {
            let moves = Moves::of(*motion, false);
            assert!(moves.come(10.0, 10.0) >= 0.6, "{motion:?}: {}", moves.come(10.0, 10.0));
            assert!(moves.come(10.1, 10.0) >= 0.85, "{motion:?}: {}", moves.come(10.1, 10.0));
            // The line before is gone by then, and the new one stands out.
            let (old, new) = Moves::swap(moves.come(10.0, 10.0));
            assert!(old == 0.0 && new >= 0.7, "{motion:?}: {old} {new}");
            assert_eq!((moves.come(9.8, 10.0), moves.come(10.6, 10.0)), (0.0, 1.0), "{motion:?}");
            assert_eq!((moves.light(9.999, 10.0), moves.light(10.2, 10.0)), (0.0, 1.0), "{motion:?}");
            assert_eq!((moves.stay(9.0, 10.0), moves.stay(10.0, 10.0)), (1.0, 0.0), "{motion:?}");
        }
        for step in 0..=100 {
            let (old, new) = Moves::swap(step as f32 / 100.0);
            assert!(old * new < 0.05, "two lines at once at {step}");
        }
        assert_eq!((Moves::swap(0.0), Moves::swap(1.0)), ((1.0, 0.0), (0.0, 1.0)));
        let still = Moves::of(Motion::Expressive, true);
        assert_eq!((still.come(9.999, 10.0), still.come(10.0, 10.0)), (0.0, 1.0));
        assert_eq!((still.stay(9.999, 10.0), still.stay(10.0, 10.0)), (1.0, 0.0));
    }

    #[test]
    fn curves_start_and_end_where_they_should_and_never_go_too_far() {
        for curve in [arrive, glide] {
            assert_eq!((curve(-1.0), curve(0.0), curve(1.0), curve(9.0)), (0.0, 0.0, 1.0, 1.0));
            let mut before = 0.0;
            for step in 0..=100 {
                let here = curve(step as f32 / 100.0);
                assert!(here >= before && here <= 1.0);
                before = here;
            }
        }
    }

    #[test]
    fn accents_can_be_read_with_every_set_of_colours() {
        let design = Preferences::default().resolve(true);
        for colors in Gradient::ALL {
            let trio = colors.trio(&design, None);
            let (dark, light) = (Palette::on_dark(trio), Palette::on_light(trio));
            assert!(dark.accent.contrast(Color::rgb(28, 28, 32)) >= 4.5, "{colors:?}");
            assert!(light.accent.contrast(Color::rgb(238, 236, 232)) >= 4.5, "{colors:?}");
        }
    }

    #[test]
    fn type_grows_in_even_steps_and_large_type_is_tight() {
        let sizes = [Voice::Note, Voice::Around, Voice::Subtitle, Voice::Headline].map(|v| v.spec().size);
        assert!(sizes.windows(2).all(|pair| pair[1] / pair[0] > 1.25));
        assert!(Voice::Headline.spec().leading < Voice::Subtitle.spec().leading);
        assert!(Voice::Subtitle.spec().leading < Voice::Verse.spec().leading);
    }
}
