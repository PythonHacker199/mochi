//! Looks for the widgets. Each one is a set of colours, a font and a panel, so
//! every widget works in every look.

use mochi_design::components;
use mochi_design::prefs::Design;
use mochi_design::tokens::Elevation;
use mochi_design::{Color, ThemeId};
use mochi_paint::{Canvas, Rect};
use serde::{Deserialize, Serialize};

use crate::backdrop::Behind;
use crate::effects::Effect;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Skin {
    /// A soft card in the colours of the theme.
    #[default]
    Card,
    /// A flat field with a heavy rule on top, like a part of a printed page.
    Page,
    /// Dark glass with a bright edge.
    Glass,
    /// No panel at all, only white content with a shadow.
    Bare,
    /// Glowing lines on near black.
    Neon,
    /// A cream-coloured note with a strip of tape.
    Paper,
    /// Green letters on an old screen.
    Terminal,
}

const fn rgb(hex: u32) -> Color {
    Color::rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

impl Skin {
    pub const ALL: [Self; 7] =
        [Self::Card, Self::Page, Self::Glass, Self::Bare, Self::Neon, Self::Paper, Self::Terminal];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Card => "Plain",
            Self::Page => "Editorial",
            Self::Glass => "Glass",
            Self::Bare => "Borderless",
            Self::Neon => "Sign",
            Self::Paper => "Paper",
            Self::Terminal => "Instrument",
        }
    }

    /// The colours and font for this look, on top of the chosen theme.
    pub fn design(self, base: &Design) -> Design {
        if matches!(self, Self::Card | Self::Page) {
            let mut design = base.clone();
            if self == Self::Page {
                design.corners = 0.0;
            }
            return design;
        }
        let mut design = base.clone();
        // The other looks do not change between light and dark themes.
        let start = if self == Self::Paper { ThemeId::CloudLight } else { ThemeId::CloudDark };
        let mascot = design.theme.mascot.clone();
        design.theme = start.load();
        design.theme.mascot = mascot;
        let (panel, ink, accent, companion, transparency) = match self {
            Self::Glass => {
                (rgb(0x141A2B), Color::WHITE, base.theme.color.accent, base.theme.color.companion, 0.62)
            }
            Self::Bare => {
                (rgb(0x202638), Color::WHITE, base.theme.color.accent, base.theme.color.companion, 1.0)
            }
            Self::Neon => {
                let (one, two) = match base.theme.name.as_str() {
                    "Cotton Candy" => (rgb(0xFF7AC6), rgb(0x7AD7FF)),
                    "Cloud Dark" => (rgb(0xB79CFF), rgb(0x5CF2D6)),
                    "Noir" => (rgb(0x6BFFC4), rgb(0xFFD166)),
                    _ => (rgb(0x5CE1FF), rgb(0xFF7AC6)),
                };
                (rgb(0x080A18), rgb(0xF1F5FF), one, two, 0.30)
            }
            Self::Paper => (rgb(0xFBF4E4), rgb(0x3A3027), rgb(0xD9785F), rgb(0x7FA68A), 0.0),
            _ => (rgb(0x07100B), rgb(0x8CFFB8), rgb(0x3DDC84), rgb(0xFFC857), 0.10),
        };
        let color = &mut design.theme.color;
        (color.surface, color.surface_raised, color.background) = (panel, panel, panel);
        (color.text, color.text_secondary) = (ink, ink);
        (color.accent, color.companion) = (accent, companion);
        color.surface_sunken = panel.mix(ink, 0.12);
        design.transparency = transparency;
        design.on_accent = design.theme.on_accent();
        design.accent_ink = design.theme.accent_ink();
        match self {
            Self::Paper => design.font = "Georgia".into(),
            Self::Terminal => design.font = "Cascadia Mono".into(),
            _ => {}
        }
        design.corners = match self {
            Self::Neon => 0.6,
            Self::Paper => 0.15,
            Self::Terminal => 0.1,
            _ => design.corners,
        };
        design
    }

    /// The material that suits this look, unless the person chose one.
    pub const fn material(self, effect: Effect) -> Effect {
        match (effect, self) {
            (Effect::Auto, Self::Card | Self::Neon) => Effect::Acrylic,
            (Effect::Auto, Self::Glass) => Effect::Glass,
            (Effect::Auto, Self::Bare) => Effect::Clear,
            (Effect::Auto, Self::Page | Self::Paper | Self::Terminal) => Effect::Opaque,
            (chosen, _) => chosen,
        }
    }

    /// The shadow or glow behind the content: its colour and softness.
    pub fn halo(self, effect: Effect, design: &Design) -> Option<(Color, f32)> {
        let accent = design.theme.color.accent;
        match self {
            // Like the tube of a sign: light close around the line, and not a fog.
            Self::Neon => Some((accent.fade(0.45), 3.0)),
            // Without a panel the text brings its own contrast.
            _ if self.material(effect) == Effect::Clear => {
                let white = design.theme.color.text.luminance() > 0.5;
                Some(if white { (Color::BLACK.fade(0.75), 3.0) } else { (Color::WHITE.fade(0.85), 3.0) })
            }
            _ => None,
        }
    }

    /// Draws what is behind the content and returns the radius of its corners.
    /// `design` comes from [`Skin::design`].
    pub fn panel(
        self,
        canvas: &Canvas,
        design: &Design,
        card: Rect,
        effect: Effect,
        behind: Option<&Behind>,
    ) -> f32 {
        let style = components::panel(design);
        let radius = style.radius.min(26.0);
        let color = &design.theme.color;
        if self == Self::Bare && effect == Effect::Auto {
            return radius;
        }
        let material = self.material(effect);
        if material != Effect::Clear && !matches!(self, Self::Neon | Self::Terminal) {
            canvas.shadow(card, radius, Elevation::Resting, color.shadow);
        }
        // Opaque means opaque, whatever the look would do by itself.
        let alpha = if effect == Effect::Opaque || self == Self::Page { 1.0 } else { style.fill.opacity() };
        material.panel(canvas, behind, card, radius, color.surface_raised, color.text, alpha);
        match self {
            Self::Card | Self::Bare | Self::Glass if material == Effect::Opaque => {
                canvas.outline(card, radius, style.border_width, style.border);
            }
            Self::Card | Self::Bare | Self::Glass => {}
            Self::Page => canvas.fill(Rect { h: 5.0, ..card }, 0.0, color.text),
            // The margin line of a notebook.
            Self::Paper => {
                let line = Rect::new(card.x + 9.0, card.y, 1.0, card.h);
                canvas.fill(line, 0.0, color.accent.fade(0.55));
            }
            Self::Neon => {
                canvas.outline(card, radius, 1.6, color.accent);
            }
            Self::Terminal => canvas.outline(card, radius, 1.0, color.accent.fade(0.55)),
        }
        radius
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mochi_design::Preferences;
    use mochi_design::theme::{GRAPHIC_RATIO, TEXT_RATIO};

    #[test]
    fn text_is_readable_on_its_own_panel_in_every_look_and_theme() {
        for theme in ThemeId::ALL {
            let base = Preferences { theme, ..Default::default() }.resolve(true);
            for skin in Skin::ALL {
                let design = skin.design(&base);
                let c = &design.theme.color;
                assert!(c.text.contrast(c.surface_raised) >= TEXT_RATIO, "{theme:?} {skin:?}");
                assert!(c.text.contrast(c.accent) > 0.0 && design.on_accent.contrast(c.accent) >= TEXT_RATIO);
                if !matches!(skin, Skin::Card | Skin::Page) {
                    assert!(c.accent.contrast(c.surface_raised) >= GRAPHIC_RATIO - 0.3, "{theme:?} {skin:?}");
                }
            }
        }
    }
}
