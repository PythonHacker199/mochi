//! Tokens that do not change with the theme. All lengths are in
//! device-independent pixels (1/96 inch); the renderer applies DPI scaling.

/// Spacing. Pick by relationship: the closer two things belong, the smaller the gap.
pub mod space {
    pub const HAIR: f32 = 2.0;
    pub const XS: f32 = 4.0;
    pub const SM: f32 = 8.0;
    pub const MD: f32 = 12.0;
    pub const LG: f32 = 16.0;
    pub const XL: f32 = 24.0;
    pub const XXL: f32 = 32.0;
    pub const HUGE: f32 = 48.0;
    pub const SCALE: [(&str, f32); 8] = [
        ("hair", HAIR),
        ("xs", XS),
        ("sm", SM),
        ("md", MD),
        ("lg", LG),
        ("xl", XL),
        ("xxl", XXL),
        ("huge", HUGE),
    ];
}

/// Control sizes.
pub mod size {
    /// Smallest allowed pointer target (WCAG 2.2, 2.5.8).
    pub const MIN_TARGET: f32 = 24.0;
    pub const ICON: f32 = 20.0;
    pub const ICON_STROKE: f32 = 1.75;
    pub const TOGGLE: (f32, f32) = (44.0, 26.0);
    pub const CHECKBOX: f32 = 22.0;
    pub const SLIDER_THUMB: f32 = 20.0;
    pub const SLIDER_TRACK: f32 = 6.0;
    pub const BORDER: f32 = 1.0;
    pub const BORDER_STATE: f32 = 1.5;
    pub const FOCUS_RING: f32 = 2.0;
    pub const FOCUS_GAP: f32 = 2.0;
    pub const DOCK_TILE: f32 = 48.0;
    pub const BAR_HEIGHT: f32 = 44.0;
}

/// Corner radii before the user's corner setting is applied. Things have edges; the only
/// soft shape is Mochi.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Radius {
    /// Checkboxes and small chips.
    Small,
    /// Buttons and fields.
    Medium,
    /// Cards and dock tiles.
    Large,
    /// Floating panels: bar, dock, widgets.
    Panel,
}

impl Radius {
    pub const ALL: [Self; 4] = [Self::Small, Self::Medium, Self::Large, Self::Panel];

    pub const fn base(self) -> f32 {
        match self {
            Self::Small => 2.0,
            Self::Medium => 4.0,
            Self::Large => 6.0,
            Self::Panel => 10.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Semibold,
}

/// The type scale.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Text {
    Display,
    Title,
    Heading,
    Body,
    Label,
    Caption,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextSpec {
    pub size: f32,
    pub line: f32,
    pub weight: Weight,
}

impl Text {
    pub const ALL: [Self; 6] =
        [Self::Display, Self::Title, Self::Heading, Self::Body, Self::Label, Self::Caption];

    pub const fn spec(self) -> TextSpec {
        let (size, line, weight) = match self {
            Self::Display => (34.0, 42.0, Weight::Semibold),
            Self::Title => (22.0, 30.0, Weight::Semibold),
            Self::Heading => (16.0, 22.0, Weight::Semibold),
            Self::Body => (14.0, 20.0, Weight::Regular),
            Self::Label => (14.0, 20.0, Weight::Semibold),
            Self::Caption => (12.0, 16.0, Weight::Regular),
        };
        TextSpec { size, line, weight }
    }
}

/// Large type. It carries a page the way a picture would, so there is at most one [`Sign`]
/// of the two largest sizes in view.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sign {
    /// A page of its own.
    Poster,
    /// The name of a page.
    Page,
    /// The name of a part.
    Section,
    /// A large number.
    Figure,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SignSpec {
    pub size: f32,
    /// From 100, thin, to 900, black.
    pub weight: i32,
    /// Between letters. Large type is set tight.
    pub spacing: f32,
    /// Height of a line, in sizes.
    pub leading: f32,
}

impl Sign {
    pub const ALL: [Self; 4] = [Self::Poster, Self::Page, Self::Section, Self::Figure];

    pub const fn spec(self) -> SignSpec {
        let (size, weight, spacing, leading) = match self {
            Self::Poster => (96.0, 700, -3.4, 0.94),
            Self::Page => (54.0, 700, -1.7, 1.0),
            Self::Section => (32.0, 650, -0.7, 1.1),
            Self::Figure => (76.0, 300, -3.0, 1.0),
        };
        SignSpec { size, weight, spacing, leading }
    }
}

/// How far a surface floats above the one behind it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Elevation {
    Flat,
    Resting,
    Raised,
    Floating,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shadow {
    pub offset_y: f32,
    pub blur: f32,
    /// Multiplied by the theme's shadow colour alpha.
    pub strength: f32,
}

impl Elevation {
    pub const ALL: [Self; 4] = [Self::Flat, Self::Resting, Self::Raised, Self::Floating];

    pub const fn shadow(self) -> Shadow {
        let (offset_y, blur, strength) = match self {
            Self::Flat => (0.0, 0.0, 0.0),
            Self::Resting => (1.0, 4.0, 0.35),
            Self::Raised => (3.0, 14.0, 0.6),
            Self::Floating => (10.0, 36.0, 0.95),
        };
        Shadow { offset_y, blur, strength }
    }
}

/// Animation lengths before the user's animation setting is applied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motion {
    /// Hover and press feedback.
    Quick,
    /// Toggles, selection, small moves.
    Gentle,
    /// Panels arriving and leaving.
    Settle,
}

impl Motion {
    pub const fn base_ms(self) -> f32 {
        match self {
            Self::Quick => 120.0,
            Self::Gentle => 200.0,
            Self::Settle => 320.0,
        }
    }
}

/// Moves `current` towards `target`: fast start, soft landing.
///
/// Call it once per frame. Because it only looks at where the value is now, an
/// animation can be reversed half way (pointer leaves early) without a jump.
/// It arrives within `duration_ms`, and a duration of 0 arrives at once.
pub fn approach(current: f32, target: f32, elapsed_ms: f32, duration_ms: f32) -> f32 {
    if duration_ms <= 0.0 {
        return target;
    }
    let next = target + (current - target) * (-5.0 * elapsed_ms / duration_ms).exp();
    if (next - target).abs() < 0.01 { target } else { next }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approach_arrives_on_time_at_any_frame_rate_without_overshoot() {
        for frame_ms in [4.0, 8.0, 16.7, 33.0] {
            let (mut value, mut clock) = (0.0, 0.0);
            while value < 1.0 {
                let next = approach(value, 1.0, frame_ms, 200.0);
                assert!(next > value && next <= 1.0);
                value = next;
                clock += frame_ms;
            }
            assert!(clock <= 200.0 + frame_ms, "{frame_ms}: took {clock} ms");
        }
        assert_eq!(approach(0.3, 1.0, 1.0, 0.0), 1.0);
    }

    #[test]
    fn large_type_is_tighter_the_larger_it_is() {
        let [poster, page, section, _] = Sign::ALL.map(Sign::spec);
        for (large, small) in [(poster, page), (page, section)] {
            assert!(large.size / small.size > 1.6 && large.leading < small.leading);
            assert!(large.spacing / large.size < small.spacing / small.size);
        }
        assert!(section.size > Text::Title.spec().size * 1.4);
    }

    #[test]
    fn spacing_scale_is_ascending() {
        assert!(space::SCALE.is_sorted_by(|a, b| a.1 < b.1));
    }

    // Checked while compiling.
    const _: () = assert!(size::TOGGLE.1 >= size::MIN_TARGET && size::DOCK_TILE >= size::MIN_TARGET);
}
