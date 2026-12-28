//! Mochi, the cloud. One description drives both the app and the exported SVGs.
//!
//! Mochi sits in a 120 x 100 box: a squashed, flat-bottomed cloud (the mochi)
//! with a small puff on top that leans to one side (the signature).

use std::fmt::Write as _;

use crate::color::Color;
use crate::shape::{Path, Point, Shape};
use crate::theme::MascotPalette;

pub const WIDTH: f32 = 120.0;
pub const HEIGHT: f32 = 100.0;

/// The body gradient runs between these heights.
pub const BODY_TOP: f32 = 12.0;
pub const BODY_BOTTOM: f32 = 90.0;

const OUTLINE: f32 = 1.7;

/// Where each face belongs is documented in `docs/DESIGN_SYSTEM.md`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Expression {
    /// Resting face. Branding and welcome screens.
    #[default]
    Calm,
    /// Looking up and aside. Onboarding and search.
    Curious,
    /// Closed, smiling eyes. Something worked.
    Delighted,
    /// Asleep. Idle, paused or suspended.
    Sleepy,
    /// Something needs attention. Gentle, never alarming.
    Concerned,
}

impl Expression {
    pub const ALL: [Self; 5] = [Self::Calm, Self::Curious, Self::Delighted, Self::Sleepy, Self::Concerned];

    pub const fn name(self) -> &'static str {
        match self {
            Self::Calm => "Calm",
            Self::Curious => "Curious",
            Self::Delighted => "Delighted",
            Self::Sleepy => "Sleepy",
            Self::Concerned => "Concerned",
        }
    }
}

/// What to paint a part with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    /// Vertical gradient from `body_top` at [`BODY_TOP`] to `body_bottom` at [`BODY_BOTTOM`].
    Body,
    Outline,
    Face,
    Cheek,
    Shine,
}

impl Ink {
    /// The flat colour, or `None` for the body gradient.
    pub fn color(self, palette: &MascotPalette) -> Option<Color> {
        match self {
            Self::Body => None,
            Self::Outline => Some(palette.outline),
            Self::Face => Some(palette.face),
            Self::Cheek => Some(palette.cheek.fade(0.75)),
            Self::Shine => Some(Color::WHITE),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Part {
    pub shape: Shape,
    pub ink: Ink,
    /// `None` fills the shape; `Some(width)` strokes it with round ends.
    pub stroke: Option<f32>,
}

fn fill(shape: Shape, ink: Ink) -> Part {
    Part { shape, ink, stroke: None }
}

fn line(path: Path, width: f32) -> Part {
    Part { shape: Shape::Path(path), ink: Ink::Face, stroke: Some(width) }
}

/// The body as overlapping blobs. `grow` inflates them all, which gives an
/// outline around the whole cloud without any geometry boolean operations.
fn body(grow: f32) -> [Shape; 6] {
    let blob = |x, y, r: f32| Shape::circle(x, y, r + grow);
    [
        blob(72.0, 20.5, 8.0),
        blob(31.0, 66.0, 22.0),
        blob(45.0, 44.0, 21.0),
        blob(73.0, 43.0, 22.5),
        blob(90.0, 67.0, 21.0),
        // Spans the two side blobs at their lowest points, so the flat base runs
        // into their curves without a corner. It must not grow sideways.
        Shape::RoundRect { x: 31.0, y: 50.0, w: 59.0, h: 38.0 + grow, r: 0.0 },
    ]
}

/// Only the shape of Mochi, for one flat colour.
pub fn silhouette() -> [Shape; 6] {
    body(0.0)
}

/// Mochi's parts in paint order.
///
/// `blink` closes the eyes from 0.0 (open) to 1.0 (shut).
pub fn figure(expression: Expression, blink: f32) -> Vec<Part> {
    let mut parts = Vec::with_capacity(24);
    parts.extend(body(OUTLINE).map(|s| fill(s, Ink::Outline)));
    parts.extend(body(0.0).map(|s| fill(s, Ink::Body)));

    let (left, right, eye_y) = (46.0, 74.0, 61.0);
    let cheek_y = 70.0;
    for x in [left - 10.5, right + 10.5] {
        parts.push(fill(Shape::Ellipse { c: Point(x, cheek_y), rx: 5.6, ry: 3.6 }, Ink::Cheek));
    }

    let open_eye = |parts: &mut Vec<Part>, x: f32, y: f32, r: f32| {
        let ry = (r * 1.12 * (1.0 - blink.clamp(0.0, 1.0))).max(0.9);
        parts.push(fill(Shape::Ellipse { c: Point(x, y), rx: r, ry }, Ink::Face));
        if blink < 0.4 {
            parts.push(fill(Shape::circle(x + r * 0.34, y - r * 0.42, r * 0.34), Ink::Shine));
        }
    };

    let mouth_y = 67.0;
    match expression {
        Expression::Calm => {
            open_eye(&mut parts, left, eye_y, 4.3);
            open_eye(&mut parts, right, eye_y, 4.3);
            parts.push(line(Path::arc(Point(60.0, mouth_y - 1.5), 4.6, 4.0, 20.0, 140.0), 2.2));
        }
        Expression::Curious => {
            open_eye(&mut parts, left + 2.0, eye_y - 3.0, 4.3);
            open_eye(&mut parts, right + 2.0, eye_y - 3.0, 5.0);
            parts.push(fill(Shape::Ellipse { c: Point(62.0, mouth_y + 1.0), rx: 2.5, ry: 3.0 }, Ink::Face));
        }
        Expression::Delighted => {
            for x in [left, right] {
                parts.push(line(Path::arc(Point(x, eye_y + 2.0), 5.0, 5.0, 200.0, 140.0), 2.6));
            }
            let smile = Path::start(54.0, mouth_y - 1.0)
                .curve((55.0, mouth_y + 8.5), (65.0, mouth_y + 8.5), (66.0, mouth_y - 1.0))
                .close();
            parts.push(fill(Shape::Path(smile), Ink::Face));
        }
        Expression::Sleepy => {
            for x in [left, right] {
                parts.push(line(Path::arc(Point(x, eye_y - 1.0), 4.8, 3.6, 15.0, 150.0), 2.4));
            }
            parts.push(fill(Shape::Ellipse { c: Point(60.0, mouth_y + 1.0), rx: 2.2, ry: 1.7 }, Ink::Face));
        }
        Expression::Concerned => {
            open_eye(&mut parts, left, eye_y, 4.0);
            open_eye(&mut parts, right, eye_y, 4.0);
            parts.push(line(Path::start(left - 4.0, 53.5).to(left + 3.5, 51.0), 2.0));
            parts.push(line(Path::start(right + 4.0, 53.5).to(right - 3.5, 51.0), 2.0));
            parts.push(line(Path::arc(Point(60.0, mouth_y + 4.0), 4.0, 3.4, 205.0, 130.0), 2.2));
        }
    }
    parts
}

/// Mochi as a standalone SVG.
pub fn to_svg(expression: Expression, palette: &MascotPalette) -> String {
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {WIDTH} {HEIGHT}\" role=\"img\">\n\
         <title>Mochi the cloud, {}</title>\n\
         <defs><linearGradient id=\"body\" gradientUnits=\"userSpaceOnUse\" \
         x1=\"0\" y1=\"{BODY_TOP}\" x2=\"0\" y2=\"{BODY_BOTTOM}\">\
         <stop stop-color=\"{}\"/><stop offset=\"1\" stop-color=\"{}\"/></linearGradient></defs>\n",
        expression.name().to_lowercase(),
        palette.body_top.to_hex(),
        palette.body_bottom.to_hex(),
    );
    for part in figure(expression, 0.0) {
        let (paint, opacity) = match part.ink.color(palette) {
            None => ("url(#body)".to_owned(), 1.0),
            Some(color) => (color.to_hex(), color.opacity()),
        };
        let style = match part.stroke {
            None => format!("fill=\"{paint}\" fill-opacity=\"{opacity:.2}\""),
            Some(width) => format!(
                "fill=\"none\" stroke=\"{paint}\" stroke-width=\"{width}\" stroke-linecap=\"round\" stroke-linejoin=\"round\""
            ),
        };
        // Writing to a String cannot fail.
        let _ = writeln!(svg, "{}", part.shape.to_svg(&style));
    }
    svg.push_str("</svg>\n");
    svg
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::ThemeId;

    #[test]
    fn every_expression_stays_inside_the_box() {
        for expression in Expression::ALL {
            for part in figure(expression, 0.0) {
                let (min, max) = part.shape.bounds();
                assert!(min.0 >= 0.0 && min.1 >= 0.0, "{expression:?} {part:?}");
                assert!(max.0 <= WIDTH && max.1 <= HEIGHT, "{expression:?} {part:?}");
            }
        }
    }

    #[test]
    fn expressions_are_distinct() {
        for (i, a) in Expression::ALL.iter().enumerate() {
            for b in &Expression::ALL[i + 1..] {
                assert_ne!(figure(*a, 0.0), figure(*b, 0.0));
            }
        }
    }

    #[test]
    fn svg_has_one_element_per_part() {
        let svg = to_svg(Expression::Calm, &ThemeId::CloudLight.load().mascot);
        let drawn = ["<ellipse", "<rect", "<path"].iter().map(|t| svg.matches(t).count()).sum::<usize>();
        assert_eq!(drawn, figure(Expression::Calm, 0.0).len());
        assert!(!svg.contains("NaN"));
    }
}
