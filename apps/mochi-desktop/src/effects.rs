//! What panels are made of: clear, glass, acrylic or opaque.
//!
//! Each material first asks how light or dark the wallpaper behind it is, and
//! takes as much of its own colour as the text needs. So it is as see-through as
//! possible, and never more than that.

use std::borrow::Cow;

use mochi_design::Color;
use mochi_design::prefs::Design;
use mochi_design::shape::Shape;
use mochi_paint::{Canvas, Rect};
use serde::{Deserialize, Serialize};

use crate::backdrop::Behind;

/// What text needs on a panel.
const TEXT: f32 = 4.5;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Effect {
    /// The one that belongs to the look.
    #[default]
    Auto,
    /// Only a thin edge.
    Clear,
    /// A bright rim, and the wallpaper slightly blurred.
    Glass,
    /// Strongly blurred, with more colour.
    Acrylic,
    Opaque,
}

impl Effect {
    pub const ALL: [Self; 5] = [Self::Auto, Self::Clear, Self::Glass, Self::Acrylic, Self::Opaque];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Auto => "As the look",
            Self::Clear => "Clear",
            Self::Glass => "Glass",
            Self::Acrylic => "Acrylic",
            Self::Opaque => "Opaque",
        }
    }

    /// Whether it has to know the wallpaper.
    pub const fn looks_through(self) -> bool {
        matches!(self, Self::Clear | Self::Glass | Self::Acrylic)
    }

    /// The colours for this material. Without a panel, text has to suit the wallpaper.
    pub fn design<'a>(self, design: &'a Design, behind: Option<&Behind>, card: Rect) -> Cow<'a, Design> {
        if self != Self::Clear {
            return Cow::Borrowed(design);
        }
        let (dark, light) = behind.map_or((Color::BLACK, Color::BLACK), |b| b.range(card, true));
        let wallpaper = dark.mix(light, 0.5);
        // White with a shadow is readable on more pictures than black, so it goes first.
        let white = Color::WHITE.contrast(wallpaper) >= 2.4;
        let (ink, panel) = if white {
            (Color::WHITE, Color::rgb(32, 38, 56))
        } else {
            (Color::rgb(24, 28, 42), Color::WHITE)
        };
        let mut design = design.clone();
        let color = &mut design.theme.color;
        (color.text, color.text_secondary) = (ink, ink);
        (color.surface, color.surface_raised, color.background) = (panel, panel, panel);
        color.surface_sunken = panel.mix(ink, 0.12);
        color.accent = color.accent.readable_on(&[panel], 3.0);
        color.companion = color.companion.readable_on(&[panel], 3.0);
        design.on_accent = design.theme.on_accent();
        design.accent_ink = design.theme.accent_ink();
        Cow::Owned(design)
    }

    /// Draws the panel itself. `alpha` is how solid an opaque panel is.
    #[allow(clippy::too_many_arguments)]
    pub fn panel(
        self,
        canvas: &Canvas,
        behind: Option<&Behind>,
        rect: Rect,
        radius: f32,
        panel: Color,
        ink: Color,
        alpha: f32,
    ) {
        match (self, behind) {
            (Self::Clear, behind) => {
                // Only where the wallpaper has both very light and very dark places does
                // it need a breath of colour. The shadow of the text does the rest.
                let needed = behind.map_or(0.0, |b| tint(panel, ink, b.range(rect, false), 0.0, 3.0));
                canvas.fill(rect, radius, panel.fade(needed.min(0.34)));
                canvas.outline(rect, radius, 1.0, ink.fade(0.22));
            }
            (Self::Glass, Some(behind)) => {
                // Glass bends what lies behind its edge, so the rim shows it larger.
                let (x, y) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
                let whole = behind.whole;
                let bent = Rect::new(
                    x + (whole.x - x) * 1.25,
                    y + (whole.y - y) * 1.25,
                    whole.w * 1.25,
                    whole.h * 1.25,
                );
                canvas.part(behind.light, bent, rect, radius, 1.0);
                let inner = rect.inset(6.0);
                canvas.part(behind.light, whole, inner, (radius - 6.0).max(2.0), 1.0);
                let tint = tint(panel, ink, behind.range(rect, false), 0.14, TEXT);
                canvas.fill(rect, radius, panel.fade(tint));
                shine(canvas, rect, radius);
            }
            (Self::Acrylic, Some(behind)) => {
                canvas.part(behind.deep, behind.whole, rect, radius, 1.0);
                let tint = tint(panel, ink, behind.range(rect, true), 0.46, TEXT);
                canvas.fill(rect, radius, panel.fade(tint));
                canvas.outline(rect, radius, 1.0, Color::WHITE.fade(0.22));
            }
            // The wallpaper is not known yet, so the panel carries the text alone.
            (Self::Glass | Self::Acrylic, None) => {
                let tint = tint(panel, ink, (Color::BLACK, Color::WHITE), 0.60, TEXT);
                canvas.fill(rect, radius, panel.fade(tint));
                if self == Self::Glass {
                    shine(canvas, rect, radius);
                } else {
                    canvas.outline(rect, radius, 1.0, Color::WHITE.fade(0.22));
                }
            }
            (Self::Opaque | Self::Auto, _) => canvas.fill(rect, radius, panel.fade(alpha)),
        }
    }
}

/// Light from the upper left: a soft sheen and a rim that is bright at two corners.
fn shine(canvas: &Canvas, rect: Rect, radius: f32) {
    let white = |part| Color::WHITE.fade(part);
    let (from, to) = ((rect.x, rect.y), (rect.right(), rect.bottom()));
    let sheen = [(0.0, white(0.20)), (0.42, white(0.04)), (1.0, white(0.0))];
    canvas.gradient(rect, radius, &sheen, from, (rect.x + rect.w * 0.6, rect.bottom()));
    let edge = rect.inset(0.7);
    let edge = Shape::RoundRect { x: edge.x, y: edge.y, w: edge.w, h: edge.h, r: radius - 0.7 };
    let rim = [(0.0, white(0.75)), (0.35, white(0.16)), (0.65, white(0.12)), (1.0, white(0.50))];
    canvas.gradient_stroke(&edge, 1.4, &rim, from, to);
}

/// How much of its own colour a panel needs so that `ink` is readable over
/// everything between the two colours behind it. At least `least`.
pub fn tint(panel: Color, ink: Color, (dark, light): (Color, Color), least: f32, ratio: f32) -> f32 {
    let readable = |part: f32| [dark, light].iter().all(|c| c.mix(panel, part).contrast(ink) >= ratio);
    (0..=40)
        .map(|step| least + (1.0 - least) * step as f32 / 40.0)
        .find(|part| readable(*part))
        .unwrap_or(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::skins::Skin;
    use mochi_design::{Preferences, ThemeId};

    #[test]
    fn text_is_readable_over_any_wallpaper_in_every_look() {
        let skies = [
            (Color::BLACK, Color::WHITE),
            (Color::BLACK, Color::BLACK),
            (Color::WHITE, Color::WHITE),
            (Color::rgb(90, 120, 130), Color::rgb(160, 150, 120)),
        ];
        for theme in ThemeId::ALL {
            let base = Preferences { theme, ..Default::default() }.resolve(true);
            for skin in Skin::ALL {
                let color = skin.design(&base).theme.color;
                for sky in skies {
                    for least in [0.14, 0.46] {
                        let part = tint(color.surface_raised, color.text, sky, least, TEXT);
                        assert!(part >= least && part <= 1.0);
                        for c in [sky.0, sky.1] {
                            let seen = c.mix(color.surface_raised, part);
                            assert!(seen.contrast(color.text) >= TEXT - 0.1, "{theme:?} {skin:?} {sky:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_fitting_wallpaper_leaves_glass_clear() {
        let night = (Color::rgb(10, 14, 30), Color::rgb(40, 60, 90));
        assert_eq!(tint(Color::rgb(20, 26, 43), Color::WHITE, night, 0.14, TEXT), 0.14);
    }
}
