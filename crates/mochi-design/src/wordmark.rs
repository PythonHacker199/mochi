//! The word MOCHI, drawn and not typed. The letters are one heavy line with round ends,
//! and the O is Mochi. Like the mascot it has one description for every size.

use crate::shape::{Path, Point, Shape};

/// The letters are this high, from the outer edge of the line to the other.
pub const HEIGHT: f32 = 100.0;
/// How thick the line is.
pub const LINE: f32 = 23.0;
/// Of the whole word.
pub const WIDTH: f32 = 478.0;
/// Where Mochi stands: the left edge and the width of its box. The flat base is on the
/// same line as the feet of the letters.
pub const CLOUD: (f32, f32) = (102.0, 154.0);

const TOP: f32 = LINE / 2.0;
const FOOT: f32 = HEIGHT - LINE / 2.0;

/// The strokes of M, C, H and I. The cloud stands between M and C.
pub fn strokes() -> Vec<Shape> {
    let post = |x: f32| Shape::Path(Path::start(x, TOP).to(x, FOOT));
    let m = Path::start(TOP, FOOT).to(TOP, TOP).to(51.0, 58.0).to(102.0 - TOP, TOP).to(102.0 - TOP, FOOT);
    let (c, h, i) = (256.0, 362.0, WIDTH - LINE / 2.0);
    let radius = FOOT - HEIGHT / 2.0;
    vec![
        Shape::Path(m),
        Shape::Path(Path::arc(Point(c + 38.5, HEIGHT / 2.0), radius, radius, 46.0, 268.0)),
        post(h),
        post(h + 62.0),
        Shape::Path(Path::start(h, HEIGHT / 2.0).to(h + 62.0, HEIGHT / 2.0)),
        post(i),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shape::Segment;

    #[test]
    fn letters_stay_in_their_box_and_leave_room_for_the_cloud() {
        let half = LINE / 2.0;
        for (index, stroke) in strokes().iter().enumerate() {
            let Shape::Path(path) = stroke else { panic!("letters are lines") };
            let ends = path.segments.iter().map(|segment| match segment {
                Segment::Line(p) | Segment::Curve(_, _, p) => *p,
            });
            for Point(x, y) in ends.chain([path.start]) {
                assert!(x - half >= -0.1 && x + half <= WIDTH + 0.1, "{index}: {x}");
                assert!(y - half >= -0.1 && y + half <= HEIGHT + 0.1, "{index}: {y}");
                // The body of Mochi is a little narrower than its box.
                let inside = x + half > CLOUD.0 + 12.0 && x - half < CLOUD.0 + CLOUD.1 - 12.0;
                assert!(!inside, "stroke {index} touches the cloud at {x}");
            }
        }
    }
}
