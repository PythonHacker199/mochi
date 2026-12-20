//! Component styles: pure functions from state to appearance.
//!
//! `hover` and `press` are 0.0 to 1.0 so the same functions serve both resting
//! states and every frame of an animation.

use crate::color::Color;
use crate::prefs::Design;
use crate::theme::{GRAPHIC_RATIO, Status, TEXT_RATIO};
use crate::tokens::{Elevation, Radius, Text, size, space};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct State {
    pub hover: f32,
    pub press: f32,
    pub disabled: bool,
}

impl State {
    /// Moves a fill towards the ink: 6% on hover, 12% more when pressed.
    fn tint(self, fill: Color, ink: Color) -> Color {
        fill.mix(Color { a: 255, ..ink }, self.hover * 0.06 + self.press * 0.12)
    }
}

/// A filled, outlined box with content.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoxStyle {
    pub fill: Color,
    pub border: Color,
    pub border_width: f32,
    pub ink: Color,
    pub radius: f32,
    pub elevation: Elevation,
}

const CLEAR: Color = Color { a: 0, ..Color::WHITE };

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonKind {
    /// The one main action in a view.
    Primary,
    /// Everything else that matters.
    Secondary,
    /// Low emphasis, such as "Skip" or toolbar icons.
    Quiet,
    /// Removes something.
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonSize {
    Small,
    Medium,
    Large,
}

impl ButtonSize {
    pub const fn height(self) -> f32 {
        match self {
            Self::Small => 28.0,
            Self::Medium => 36.0,
            Self::Large => 44.0,
        }
    }

    pub const fn padding(self) -> f32 {
        match self {
            Self::Small => space::MD,
            Self::Medium => space::LG,
            Self::Large => space::XL,
        }
    }
}

pub fn button(design: &Design, kind: ButtonKind, button_size: ButtonSize, state: State) -> BoxStyle {
    let c = &design.theme.color;
    let (fill, border, ink) = match kind {
        ButtonKind::Primary => (c.accent, c.accent, design.on_accent),
        ButtonKind::Secondary => (c.surface, c.border, c.text),
        ButtonKind::Quiet => (CLEAR, CLEAR, c.text),
        ButtonKind::Danger => {
            let Status { fill, ink } = design.theme.danger;
            (fill, fill, ink)
        }
    };
    let radius = design.radius(Radius::Medium).min(button_size.height() / 2.0);
    if state.disabled {
        return BoxStyle {
            fill: if kind == ButtonKind::Quiet { CLEAR } else { c.surface_sunken },
            border: CLEAR,
            border_width: 0.0,
            ink: c.text_tertiary.fade(0.6),
            radius,
            elevation: Elevation::Flat,
        };
    }
    let fill = if kind == ButtonKind::Quiet {
        c.text.fade(state.hover * 0.06 + state.press * 0.06)
    } else {
        state.tint(fill, ink)
    };
    // Pressing moves the fill towards the ink, so the ink moves away to match.
    let ink = if kind == ButtonKind::Quiet { ink } else { ink.readable_on(&[fill], TEXT_RATIO) };
    BoxStyle {
        fill,
        border: if kind == ButtonKind::Secondary { border } else { CLEAR },
        border_width: size::BORDER,
        ink,
        radius,
        elevation: match kind {
            ButtonKind::Secondary if state.press < 0.5 => Elevation::Resting,
            _ => Elevation::Flat,
        },
    }
}

/// An on/off control. Both ends have a meaningful outline, because a pastel
/// fill alone is too pale to see on white.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwitchStyle {
    pub track: Color,
    pub outline: Color,
    pub outline_width: f32,
    pub knob: Color,
}

/// `on` runs from 0.0 to 1.0.
pub fn toggle(design: &Design, on: f32, state: State) -> SwitchStyle {
    let c = &design.theme.color;
    let outline = c.border_strong.mix(design.accent_ink, on);
    let track = state.tint(c.surface_sunken.mix(c.accent, on), c.text);
    let style = SwitchStyle {
        track,
        outline,
        outline_width: size::BORDER_STATE,
        knob: outline.readable_on(&[track], GRAPHIC_RATIO),
    };
    if state.disabled { dim(style) } else { style }
}

pub fn checkbox(design: &Design, on: f32, state: State) -> SwitchStyle {
    let c = &design.theme.color;
    let style = SwitchStyle {
        track: state.tint(c.surface.mix(c.accent, on), c.text),
        outline: c.border_strong.mix(design.accent_ink, on),
        outline_width: size::BORDER_STATE,
        knob: design.on_accent.fade(on),
    };
    if state.disabled { dim(style) } else { style }
}

fn dim(style: SwitchStyle) -> SwitchStyle {
    SwitchStyle {
        track: style.track.fade(0.5),
        outline: style.outline.fade(0.4),
        knob: style.knob.fade(0.4),
        ..style
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SliderStyle {
    pub track: Color,
    pub filled: Color,
    pub thumb: Color,
    pub thumb_outline: Color,
    /// Multiplies the thumb size.
    pub thumb_scale: f32,
}

pub fn slider(design: &Design, state: State) -> SliderStyle {
    let c = &design.theme.color;
    SliderStyle {
        track: c.surface_sunken.mix(c.border_strong, 0.25),
        filled: design.accent_ink,
        thumb: state.tint(c.accent, c.text),
        thumb_outline: design.accent_ink,
        thumb_scale: 1.0 + 0.1 * state.hover.max(state.press),
    }
}

/// An item in a sidebar or segmented control.
pub fn choice(design: &Design, selected: f32, state: State) -> BoxStyle {
    let c = &design.theme.color;
    let resting = c.text.fade(state.hover * 0.05 + state.press * 0.05);
    // Light themes fill with the pastel. On dark surfaces that would glare, so
    // the surface is only tinted and the label carries the colour instead.
    let (chosen, ink) = if design.theme.is_dark() {
        let tinted = c.surface.mix(c.accent, 0.2);
        (tinted, design.accent_ink.readable_on(&[tinted], TEXT_RATIO))
    } else {
        let soft = c.accent.mix(c.surface, 0.35);
        (soft, design.on_accent.readable_on(&[soft], TEXT_RATIO))
    };
    BoxStyle {
        fill: resting.mix(chosen, selected),
        border: CLEAR.mix(design.accent_ink, selected),
        border_width: size::BORDER_STATE,
        ink: c.text_secondary.mix(ink, selected),
        radius: design.radius(Radius::Medium),
        elevation: Elevation::Flat,
    }
}

pub fn card(design: &Design) -> BoxStyle {
    let c = &design.theme.color;
    BoxStyle {
        fill: c.surface,
        border: c.border,
        border_width: size::BORDER,
        ink: c.text,
        radius: design.radius(Radius::Large),
        elevation: Elevation::Resting,
    }
}

/// The bar, the dock and widgets. Only `ink` is guaranteed readable on it.
pub fn panel(design: &Design) -> BoxStyle {
    let c = &design.theme.color;
    BoxStyle {
        fill: design.panel_fill(),
        border: c.surface_raised.mix(c.text, 0.08).fade(0.7),
        border_width: size::BORDER,
        ink: c.text,
        radius: design.radius(Radius::Panel),
        elevation: Elevation::Floating,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
    Info,
}

/// A small status label. Always has words; colour only supports them.
pub fn badge(design: &Design, tone: Tone) -> Status {
    let theme = &design.theme;
    match tone {
        Tone::Neutral => Status { fill: theme.color.surface_sunken, ink: theme.color.text_secondary },
        Tone::Accent => Status { fill: theme.color.accent, ink: design.on_accent },
        Tone::Success => theme.success,
        Tone::Warning => theme.warning,
        Tone::Danger => theme.danger,
        Tone::Info => theme.info,
    }
}

/// Meter colour for a load between 0.0 and 1.0.
pub fn load_tone(load: f32) -> Tone {
    match load {
        l if l >= 0.9 => Tone::Danger,
        l if l >= 0.75 => Tone::Warning,
        _ => Tone::Accent,
    }
}

/// Meter fill; always at least 4.5:1 against the surface.
pub fn meter_fill(design: &Design, load: f32) -> Color {
    match load_tone(load) {
        Tone::Danger => design.theme.danger.ink,
        Tone::Warning => design.theme.warning.ink,
        _ => design.accent_ink,
    }
}

/// How a dock tile moves: `(lift in pixels, scale)`.
pub fn dock_tile(state: State) -> (f32, f32) {
    (6.0 * state.hover - 3.0 * state.press, 1.0 + 0.12 * state.hover - 0.06 * state.press)
}

/// Text style for a button label.
pub const fn button_text(button_size: ButtonSize) -> Text {
    match button_size {
        ButtonSize::Small => Text::Caption,
        ButtonSize::Medium | ButtonSize::Large => Text::Label,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::prefs::Preferences;
    use crate::theme::ThemeId;

    fn designs() -> impl Iterator<Item = Design> {
        ThemeId::ALL.into_iter().map(|theme| Preferences { theme, ..Default::default() }.resolve(true))
    }

    const STATES: [State; 3] = [
        State { hover: 0.0, press: 0.0, disabled: false },
        State { hover: 1.0, press: 0.0, disabled: false },
        State { hover: 1.0, press: 1.0, disabled: false },
    ];

    #[test]
    fn button_labels_are_readable_in_every_state_and_theme() {
        for design in designs() {
            for kind in [ButtonKind::Primary, ButtonKind::Secondary, ButtonKind::Quiet, ButtonKind::Danger] {
                for state in STATES {
                    let style = button(&design, kind, ButtonSize::Medium, state);
                    let seen = style.fill.over(design.theme.color.surface);
                    let ratio = style.ink.contrast(seen);
                    assert!(ratio >= TEXT_RATIO, "{} {kind:?} {state:?}: {ratio}", design.theme.name);
                }
            }
        }
    }

    #[test]
    fn selected_and_idle_choices_are_readable() {
        for design in designs() {
            for selected in [0.0, 1.0] {
                for state in STATES {
                    let style = choice(&design, selected, state);
                    for (name, backdrop) in design.theme.backdrops() {
                        let ratio = style.ink.contrast(style.fill.over(backdrop));
                        assert!(ratio >= TEXT_RATIO, "{} {name} {selected}: {ratio}", design.theme.name);
                    }
                }
            }
        }
    }

    #[test]
    fn controls_are_visible_on_every_surface() {
        for design in designs() {
            for (name, backdrop) in design.theme.backdrops() {
                for on in [0.0, 1.0] {
                    for style in [toggle(&design, on, STATES[0]), checkbox(&design, on, STATES[0])] {
                        let ratio = style.outline.contrast(backdrop);
                        assert!(ratio >= GRAPHIC_RATIO, "{} {name} {on}: {ratio}", design.theme.name);
                    }
                }
                let ratio = slider(&design, STATES[0]).filled.contrast(backdrop);
                assert!(ratio >= GRAPHIC_RATIO);
            }
        }
    }

    #[test]
    fn toggle_knob_stands_out_from_its_track() {
        for design in designs() {
            for on in [0.0, 1.0] {
                for state in STATES {
                    let style = toggle(&design, on, state);
                    let ratio = style.knob.contrast(style.track);
                    assert!(ratio >= GRAPHIC_RATIO, "{} {on} {state:?}: {ratio}", design.theme.name);
                }
            }
        }
    }

    #[test]
    fn load_thresholds() {
        assert_eq!(load_tone(0.74), Tone::Accent);
        assert_eq!(load_tone(0.75), Tone::Warning);
        assert_eq!(load_tone(0.9), Tone::Danger);
    }
}
