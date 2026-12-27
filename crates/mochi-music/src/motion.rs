//! How lyrics move. Each style turns "when is this word sung" into a pose.

use crate::lrc::Line;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Style {
    /// A scrolling list, with the current line large and bright.
    #[default]
    Flow,
    /// Colour runs through the words as they are sung.
    Glow,
    /// Each word jumps in as it is sung.
    Pop,
    /// Letters hop one after another.
    Wave,
    /// Letters are typed, with a caret.
    Type,
    /// Words drift up, then float away.
    Float,
}

/// The pieces a style moves separately.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    Word,
    Letter,
}

/// Where a piece is drawn, relative to its resting place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    /// In units of the font size, so every style scales with the text.
    pub dx: f32,
    pub dy: f32,
    pub scale: f32,
    pub alpha: f32,
    /// 0 is the quiet colour, 1 the bright one.
    pub light: f32,
}

impl Pose {
    pub const REST: Self = Self { dx: 0.0, dy: 0.0, scale: 1.0, alpha: 1.0, light: 1.0 };
}

/// How long a piece takes to arrive, and a line to leave, in seconds.
const ARRIVE: f64 = 0.42;
/// A line that is only known as a whole runs through its pieces this quickly. That is
/// how it enters, and says nothing about when a word is sung.
const ENTER: f64 = 0.22;
const LEAVE: f64 = 0.28;

impl Style {
    pub const ALL: [Self; 6] = [Self::Flow, Self::Glow, Self::Pop, Self::Wave, Self::Type, Self::Float];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Flow => "Flow",
            Self::Glow => "Glow",
            Self::Pop => "Pop",
            Self::Wave => "Wave",
            Self::Type => "Type",
            Self::Float => "Float",
        }
    }

    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|style| style.name().eq_ignore_ascii_case(name))
    }

    pub fn next(self) -> Self {
        let at = Self::ALL.iter().position(|s| *s == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }

    pub const fn unit(self) -> Unit {
        match self {
            Self::Wave | Self::Type => Unit::Letter,
            _ => Unit::Word,
        }
    }

    /// The pose at `now` of a piece sung from `start`, in a line that ends at `line_end`.
    pub fn pose(self, now: f64, start: f64, line_end: f64) -> Pose {
        let age = now - start;
        let t = (age / ARRIVE).clamp(0.0, 1.0) as f32;
        let soft = 1.0 - (1.0 - t).powi(3);
        let mut pose = match self {
            Self::Flow | Self::Glow => Pose::REST,
            Self::Pop => Pose { scale: 0.35 + 0.65 * overshoot(t), alpha: (t * 4.0).min(1.0), ..Pose::REST },
            Self::Wave => Pose {
                dy: -0.34 * (t * std::f32::consts::PI).sin() * (1.0 - 0.3 * t),
                light: soft,
                ..Pose::REST
            },
            Self::Type => Pose { alpha: if age >= 0.0 { 1.0 } else { 0.0 }, ..Pose::REST },
            Self::Float => Pose { dy: 0.7 * (1.0 - soft), alpha: soft, ..Pose::REST },
        };
        if self != Self::Flow {
            let gone = ((now - (line_end - LEAVE)) / LEAVE).clamp(0.0, 1.0) as f32;
            pose.alpha *= 1.0 - gone;
            if self == Self::Float {
                pose.dy -= 0.9 * gone * gone;
            }
        }
        pose
    }

    /// When a piece starts to move: with its word if that is known, and otherwise with
    /// its line. `part` is its place in the line, from 0 to 1.
    pub fn starts(self, line: &Line, word: f64, part: f64) -> f64 {
        match self {
            _ if line.timed => word,
            Self::Flow | Self::Glow | Self::Pop => line.start,
            Self::Wave | Self::Type | Self::Float => line.start + ENTER * part,
        }
    }

    /// True while something in `line` moves, so the player can sleep otherwise.
    pub fn busy(self, line: &Line, now: f64) -> bool {
        let sung =
            if line.timed { line.words.last().map_or(line.start, |w| w.end) } else { line.start + ENTER };
        now < sung + ARRIVE
            || (self != Self::Flow && now >= line.leave() - LEAVE && now <= line.leave() + 0.05)
    }
}

/// 0 to 1 with a small bounce past 1.
fn overshoot(t: f32) -> f32 {
    let back = 1.9;
    let u = t - 1.0;
    1.0 + (back + 1.0) * u.powi(3) + back * u.powi(2)
}

/// Whether single letters can be moved without breaking the writing.
///
/// Arabic joins its letters, and Indic scripts stack them, so those move word
/// by word instead.
pub fn letters_stand_alone(text: &str) -> bool {
    text.chars().all(|c| {
        matches!(u32::from(c),
            0..=0x058F | 0x10A0..=0x10FF | 0x1E00..=0x1FFF | 0x2000..=0x206F | 0x20A0..=0x20CF
            | 0x2100..=0x27BF | 0x3000..=0x30FF | 0x3400..=0x9FFF | 0xAC00..=0xD7AF | 0xFF00..=0xFFEF)
            && !matches!(u32::from(c), 0x0300..=0x036F | 0x200D)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lrc::Lyrics;

    #[test]
    fn every_style_arrives_at_rest_and_is_gone_at_the_end() {
        for style in Style::ALL {
            let settled = style.pose(5.0, 1.0, 10.0);
            assert!((settled.scale - 1.0).abs() < 1e-3 && settled.dy.abs() < 1e-3, "{style:?} {settled:?}");
            assert_eq!((settled.alpha, settled.light), (1.0, 1.0), "{style:?}");
            if style != Style::Flow {
                assert_eq!(style.pose(10.0, 1.0, 10.0).alpha, 0.0, "{style:?}");
            }
        }
    }

    #[test]
    fn poses_have_no_jumps_except_typing() {
        for style in Style::ALL.into_iter().filter(|s| *s != Style::Type) {
            let mut before = style.pose(0.9, 1.0, 4.0);
            for step in 0..4000 {
                let pose = style.pose(0.9 + f64::from(step) / 1000.0, 1.0, 4.0);
                let moved = (pose.dy - before.dy).abs() + (pose.scale - before.scale).abs();
                assert!(moved < 0.03, "{style:?} at {step}: {moved}");
                before = pose;
            }
        }
    }

    #[test]
    fn busy_covers_all_movement() {
        for text in ["one two three", "<00:01.00>one <00:01.80>two <00:02.50>three<00:03.00>"] {
            let line = Lyrics::parse(&format!("[00:01.00]{text}\n[00:09.00]next"), 20.0).lines.remove(0);
            for style in Style::ALL {
                let starts: Vec<_> =
                    (0..3).map(|i| style.starts(&line, line.words[i].start, i as f64 / 2.0)).collect();
                let mut now = line.start;
                while now < line.end {
                    let pose = |now, start: &f64| style.pose(now, *start, line.leave());
                    let moving = starts.iter().any(|start| pose(now, start) != pose(now + 0.016, start));
                    let busy = style.busy(&line, now) || style.busy(&line, now + 0.016);
                    assert!(!moving || busy, "{style:?} {now}");
                    now += 0.016;
                }
                assert!(!style.busy(&line, 4.8), "{style:?} should rest");
            }
        }
    }

    #[test]
    fn a_line_without_word_times_moves_as_one() {
        let line = Lyrics::parse("[00:10.00]one two three four\n[00:20.00]next", 30.0).lines.remove(0);
        for style in Style::ALL {
            // Everything is on its way at once, however long the line is sung.
            let last = style.starts(&line, line.words[3].start, 1.0);
            assert!((10.0..=10.0 + ENTER).contains(&last), "{style:?}");
        }
    }

    #[test]
    fn names_round_trip_and_next_visits_all() {
        let mut style = Style::default();
        for _ in Style::ALL {
            assert_eq!(Style::from_name(&style.name().to_lowercase()), Some(style));
            style = style.next();
        }
        assert_eq!(style, Style::default());
    }

    #[test]
    fn joined_scripts_are_not_split_into_letters() {
        assert!(letters_stand_alone("Hello, élan – 안녕 こんにちは"));
        for text in ["नमस्ते", "বৃষ্টি", "مرحبا", "👩\u{200D}🚀"] {
            assert!(!letters_stand_alone(text), "{text}");
        }
    }
}
