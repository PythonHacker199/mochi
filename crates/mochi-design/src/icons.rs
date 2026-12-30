//! MOCHI's own icons, drawn on a 24 x 24 grid with round ends.
//!
//! Every icon is a set of strokes. In the duotone style, parts marked `tint`
//! also get a soft fill behind the stroke.

use crate::shape::{Path, Point, Shape};

pub const GRID: f32 = 24.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Cloud,
    Palette,
    Text,
    Controls,
    Brush,
    Smile,
    Wifi,
    Battery,
    Moon,
    Play,
    Music,
    Folder,
    Globe,
    Image,
    Chart,
    Note,
    Bell,
    Check,
    Trash,
    Pause,
    Next,
    Previous,
    Grid,
    Close,
    Minus,
    Plus,
    Speaker,
    Quiet,
    Clock,
    Copy,
    Bolt,
    Taskbar,
    Shuffle,
    Repeat,
    /// Fill the screen.
    Expand,
    Up,
    Down,
    Undo,
    Redo,
    Eye,
    Microphone,
    Camera,
    Pin,
    Search,
    Link,
    Crop,
    Headphones,
    Gear,
    Screen,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stroke {
    pub shape: Shape,
    pub tint: bool,
}

fn line(path: Path) -> Stroke {
    Stroke { shape: Shape::Path(path), tint: false }
}

fn tinted(shape: Shape) -> Stroke {
    Stroke { shape, tint: true }
}

fn dot(x: f32, y: f32) -> Stroke {
    Stroke { shape: Shape::circle(x, y, 0.6), tint: false }
}

fn rect(x: f32, y: f32, w: f32, h: f32, r: f32) -> Shape {
    Shape::RoundRect { x, y, w, h, r }
}

impl Icon {
    pub const ALL: [Self; 49] = [
        Self::Cloud,
        Self::Palette,
        Self::Text,
        Self::Controls,
        Self::Brush,
        Self::Smile,
        Self::Wifi,
        Self::Battery,
        Self::Moon,
        Self::Play,
        Self::Music,
        Self::Folder,
        Self::Globe,
        Self::Image,
        Self::Chart,
        Self::Note,
        Self::Bell,
        Self::Check,
        Self::Trash,
        Self::Pause,
        Self::Next,
        Self::Previous,
        Self::Grid,
        Self::Close,
        Self::Minus,
        Self::Plus,
        Self::Speaker,
        Self::Quiet,
        Self::Clock,
        Self::Copy,
        Self::Bolt,
        Self::Taskbar,
        Self::Shuffle,
        Self::Repeat,
        Self::Expand,
        Self::Up,
        Self::Down,
        Self::Undo,
        Self::Redo,
        Self::Eye,
        Self::Microphone,
        Self::Camera,
        Self::Pin,
        Self::Search,
        Self::Link,
        Self::Crop,
        Self::Headphones,
        Self::Gear,
        Self::Screen,
    ];

    pub fn strokes(self) -> Vec<Stroke> {
        match self {
            Self::Cloud => vec![tinted(Shape::Path(
                Path::start(7.0, 19.0)
                    .curve((4.2, 19.0), (2.5, 17.0), (2.5, 14.7))
                    .curve((2.5, 12.4), (4.2, 10.6), (6.4, 10.4))
                    .curve((7.0, 7.3), (9.5, 5.0), (12.6, 5.0))
                    .curve((15.8, 5.0), (18.2, 7.2), (18.7, 10.2))
                    .curve((20.4, 10.7), (21.5, 12.5), (21.5, 14.4))
                    .curve((21.5, 17.0), (19.6, 19.0), (17.0, 19.0))
                    .close(),
            ))],
            Self::Palette => vec![
                tinted(Shape::Path(
                    Path::start(12.0, 3.0)
                        .curve((6.8, 3.0), (3.0, 7.0), (3.0, 12.0))
                        .curve((3.0, 17.0), (7.0, 21.0), (11.6, 21.0))
                        .curve((13.4, 21.0), (14.0, 19.6), (13.4, 18.2))
                        .curve((12.8, 16.6), (13.6, 15.2), (15.4, 15.2))
                        .to(17.4, 15.2)
                        .curve((19.6, 15.2), (21.0, 13.6), (21.0, 11.4))
                        .curve((21.0, 6.6), (17.0, 3.0), (12.0, 3.0))
                        .close(),
                )),
                dot(7.6, 11.6),
                dot(10.4, 7.6),
                dot(15.2, 8.0),
            ],
            Self::Text => vec![
                line(Path::start(5.0, 7.5).to(5.0, 5.0).to(19.0, 5.0).to(19.0, 7.5)),
                line(Path::start(12.0, 5.0).to(12.0, 19.0)),
                line(Path::start(9.0, 19.0).to(15.0, 19.0)),
            ],
            Self::Controls => vec![
                line(Path::start(3.5, 8.0).to(11.0, 8.0)),
                line(Path::start(17.0, 8.0).to(20.5, 8.0)),
                tinted(Shape::circle(14.0, 8.0, 3.0)),
                line(Path::start(3.5, 16.0).to(7.0, 16.0)),
                line(Path::start(13.0, 16.0).to(20.5, 16.0)),
                tinted(Shape::circle(10.0, 16.0, 3.0)),
            ],
            Self::Brush => vec![
                tinted(Shape::Path(
                    Path::start(9.0, 13.0)
                        .curve((6.4, 13.0), (5.4, 15.0), (5.4, 17.0))
                        .curve((5.4, 18.6), (4.6, 19.4), (3.4, 20.0))
                        .curve((7.6, 21.2), (12.0, 20.0), (12.0, 16.0))
                        .close(),
                )),
                line(
                    Path::start(9.6, 12.6)
                        .curve((12.0, 8.6), (16.0, 4.8), (19.0, 3.4))
                        .curve((20.2, 3.0), (21.0, 3.8), (20.6, 5.0))
                        .curve((19.2, 8.0), (15.4, 12.0), (12.2, 15.0)),
                ),
            ],
            Self::Smile => vec![
                tinted(Shape::circle(12.0, 12.0, 9.0)),
                dot(9.0, 10.2),
                dot(15.0, 10.2),
                line(Path::arc(Point(12.0, 12.6), 3.8, 3.6, 20.0, 140.0)),
            ],
            Self::Wifi => vec![
                line(Path::arc(Point(12.0, 18.0), 12.0, 12.0, 225.0, 90.0)),
                line(Path::arc(Point(12.0, 18.0), 7.6, 7.6, 225.0, 90.0)),
                line(Path::arc(Point(12.0, 18.0), 3.4, 3.4, 225.0, 90.0)),
                dot(12.0, 18.4),
            ],
            Self::Battery => vec![
                line(Path::start(21.5, 10.5).to(21.5, 13.5)),
                Stroke { shape: rect(2.5, 7.0, 16.5, 10.0, 3.0), tint: false },
                tinted(rect(5.5, 10.0, 7.0, 4.0, 1.0)),
            ],
            Self::Moon => vec![tinted(Shape::Path(
                Path::start(20.0, 14.6)
                    .curve((15.0, 16.6), (8.6, 12.6), (9.8, 4.0))
                    .curve((2.6, 6.4), (1.8, 15.6), (8.2, 19.4))
                    .curve((12.6, 22.0), (18.2, 20.0), (20.0, 14.6))
                    .close(),
            ))],
            Self::Play => vec![tinted(Shape::Path(
                Path::start(7.5, 6.2)
                    .curve((7.5, 4.8), (8.8, 4.2), (10.0, 4.9))
                    .to(18.2, 10.4)
                    .curve((19.4, 11.2), (19.4, 12.8), (18.2, 13.6))
                    .to(10.0, 19.1)
                    .curve((8.8, 19.8), (7.5, 19.2), (7.5, 17.8))
                    .close(),
            ))],
            Self::Music => vec![
                tinted(Shape::circle(6.8, 17.6, 2.8)),
                tinted(Shape::circle(16.8, 15.8, 2.8)),
                line(Path::start(9.6, 17.6).to(9.6, 6.4).to(19.6, 4.4).to(19.6, 15.8)),
            ],
            Self::Folder => vec![tinted(Shape::Path(
                Path::start(3.0, 7.5)
                    .curve((3.0, 6.0), (4.0, 5.0), (5.5, 5.0))
                    .to(8.6, 5.0)
                    .curve((10.0, 5.0), (10.6, 7.4), (12.2, 7.4))
                    .to(18.5, 7.4)
                    .curve((20.0, 7.4), (21.0, 8.4), (21.0, 9.9))
                    .to(21.0, 16.5)
                    .curve((21.0, 18.0), (20.0, 19.0), (18.5, 19.0))
                    .to(5.5, 19.0)
                    .curve((4.0, 19.0), (3.0, 18.0), (3.0, 16.5))
                    .close(),
            ))],
            Self::Globe => vec![
                tinted(Shape::circle(12.0, 12.0, 9.0)),
                Stroke { shape: Shape::Ellipse { c: Point(12.0, 12.0), rx: 4.0, ry: 9.0 }, tint: false },
                line(Path::start(3.0, 12.0).to(21.0, 12.0)),
            ],
            Self::Image => vec![
                tinted(rect(3.0, 4.5, 18.0, 15.0, 4.0)),
                Stroke { shape: Shape::circle(8.4, 9.6, 1.5), tint: false },
                line(
                    Path::start(3.6, 17.0)
                        .to(8.4, 13.6)
                        .curve((9.4, 12.9), (10.2, 13.0), (11.0, 13.8))
                        .to(12.4, 15.2)
                        .to(15.6, 11.8)
                        .curve((16.4, 11.0), (17.4, 11.0), (18.2, 11.8))
                        .to(20.8, 14.4),
                ),
            ],
            Self::Chart => vec![
                tinted(rect(3.5, 12.0, 4.4, 8.0, 1.6)),
                tinted(rect(9.8, 4.0, 4.4, 16.0, 1.6)),
                tinted(rect(16.1, 8.5, 4.4, 11.5, 1.6)),
            ],
            Self::Note => vec![
                tinted(rect(4.0, 3.5, 16.0, 17.0, 4.0)),
                line(Path::start(8.0, 9.0).to(16.0, 9.0)),
                line(Path::start(8.0, 13.0).to(13.0, 13.0)),
            ],
            Self::Bell => vec![
                tinted(Shape::Path(
                    Path::start(5.0, 16.6)
                        .curve((6.6, 14.8), (6.6, 12.8), (6.6, 10.4))
                        .curve((6.6, 6.8), (8.8, 4.4), (12.0, 4.4))
                        .curve((15.2, 4.4), (17.4, 6.8), (17.4, 10.4))
                        .curve((17.4, 12.8), (17.4, 14.8), (19.0, 16.6))
                        .close(),
                )),
                line(Path::arc(Point(12.0, 18.2), 2.4, 2.4, 20.0, 140.0)),
            ],
            Self::Check => vec![line(Path::start(5.5, 12.6).to(10.0, 17.0).to(18.5, 7.5))],
            Self::Trash => vec![
                line(Path::start(4.5, 7.0).to(19.5, 7.0)),
                line(Path::start(9.5, 7.0).curve((9.5, 3.4), (14.5, 3.4), (14.5, 7.0))),
                tinted(Shape::Path(
                    Path::start(6.4, 7.0)
                        .to(7.2, 17.8)
                        .curve((7.4, 19.4), (8.2, 20.2), (9.8, 20.2))
                        .to(14.2, 20.2)
                        .curve((15.8, 20.2), (16.6, 19.4), (16.8, 17.8))
                        .to(17.6, 7.0)
                        .close(),
                )),
            ],
            Self::Pause => {
                vec![tinted(rect(6.0, 5.0, 4.0, 14.0, 1.6)), tinted(rect(14.0, 5.0, 4.0, 14.0, 1.6))]
            }
            Self::Next => vec![
                tinted(Shape::Path(Path::start(5.5, 6.4).to(14.5, 12.0).to(5.5, 17.6).close())),
                line(Path::start(18.0, 6.0).to(18.0, 18.0)),
            ],
            Self::Previous => vec![
                tinted(Shape::Path(Path::start(18.5, 6.4).to(9.5, 12.0).to(18.5, 17.6).close())),
                line(Path::start(6.0, 6.0).to(6.0, 18.0)),
            ],
            Self::Up => vec![line(Path::start(6.0, 14.8).to(12.0, 9.0).to(18.0, 14.8))],
            Self::Down => vec![line(Path::start(6.0, 9.2).to(12.0, 15.0).to(18.0, 9.2))],
            Self::Undo => vec![
                line(Path::start(8.6, 4.8).to(4.4, 9.0).to(8.6, 13.2)),
                line(
                    Path::start(4.8, 9.0)
                        .to(14.4, 9.0)
                        .curve((21.6, 9.0), (21.6, 19.0), (14.4, 19.0))
                        .to(9.0, 19.0),
                ),
            ],
            Self::Redo => vec![
                line(Path::start(15.4, 4.8).to(19.6, 9.0).to(15.4, 13.2)),
                line(
                    Path::start(19.2, 9.0)
                        .to(9.6, 9.0)
                        .curve((2.4, 9.0), (2.4, 19.0), (9.6, 19.0))
                        .to(15.0, 19.0),
                ),
            ],
            Self::Eye => vec![
                line(
                    Path::start(2.8, 12.0)
                        .curve((6.4, 5.6), (17.6, 5.6), (21.2, 12.0))
                        .curve((17.6, 18.4), (6.4, 18.4), (2.8, 12.0))
                        .close(),
                ),
                tinted(Shape::circle(12.0, 12.0, 3.0)),
            ],
            Self::Shuffle => vec![
                line(
                    Path::start(4.0, 7.0)
                        .to(7.4, 7.0)
                        .curve((11.4, 7.0), (12.2, 17.0), (16.2, 17.0))
                        .to(20.0, 17.0),
                ),
                line(
                    Path::start(4.0, 17.0)
                        .to(7.4, 17.0)
                        .curve((11.4, 17.0), (12.2, 7.0), (16.2, 7.0))
                        .to(20.0, 7.0),
                ),
                line(Path::start(17.4, 4.4).to(20.0, 7.0).to(17.4, 9.6)),
                line(Path::start(17.4, 14.4).to(20.0, 17.0).to(17.4, 19.6)),
            ],
            Self::Repeat => vec![
                line(
                    Path::start(4.5, 12.0)
                        .to(4.5, 10.0)
                        .curve((4.5, 8.0), (5.8, 6.8), (7.8, 6.8))
                        .to(19.5, 6.8),
                ),
                line(Path::start(17.0, 4.2).to(19.6, 6.8).to(17.0, 9.4)),
                line(
                    Path::start(19.5, 12.0)
                        .to(19.5, 14.0)
                        .curve((19.5, 16.0), (18.2, 17.2), (16.2, 17.2))
                        .to(4.5, 17.2),
                ),
                line(Path::start(7.0, 14.6).to(4.4, 17.2).to(7.0, 19.8)),
            ],
            Self::Expand => vec![
                line(Path::start(14.0, 4.5).to(19.5, 4.5).to(19.5, 10.0)),
                line(Path::start(10.0, 19.5).to(4.5, 19.5).to(4.5, 14.0)),
                line(Path::start(19.0, 5.0).to(13.8, 10.2)),
                line(Path::start(5.0, 19.0).to(10.2, 13.8)),
            ],
            Self::Taskbar => vec![
                Stroke { shape: rect(3.0, 4.5, 18.0, 15.0, 3.0), tint: false },
                tinted(rect(6.0, 14.0, 12.0, 2.8, 1.2)),
            ],
            Self::Grid => vec![
                tinted(rect(4.0, 4.0, 6.4, 6.4, 2.0)),
                tinted(rect(13.6, 4.0, 6.4, 6.4, 2.0)),
                tinted(rect(4.0, 13.6, 6.4, 6.4, 2.0)),
                tinted(rect(13.6, 13.6, 6.4, 6.4, 2.0)),
            ],
            Self::Close => {
                vec![line(Path::start(6.5, 6.5).to(17.5, 17.5)), line(Path::start(17.5, 6.5).to(6.5, 17.5))]
            }
            Self::Minus => vec![line(Path::start(5.5, 12.0).to(18.5, 12.0))],
            Self::Plus => {
                vec![line(Path::start(5.5, 12.0).to(18.5, 12.0)), line(Path::start(12.0, 5.5).to(12.0, 18.5))]
            }
            Self::Speaker => vec![
                tinted(Shape::Path(
                    Path::start(4.0, 9.6)
                        .to(7.6, 9.6)
                        .to(12.0, 5.6)
                        .to(12.0, 18.4)
                        .to(7.6, 14.4)
                        .to(4.0, 14.4)
                        .close(),
                )),
                line(Path::arc(Point(12.0, 12.0), 4.0, 4.0, -45.0, 90.0)),
                line(Path::arc(Point(12.0, 12.0), 8.0, 8.0, -45.0, 90.0)),
            ],
            Self::Quiet => vec![
                tinted(Shape::Path(
                    Path::start(4.0, 9.6)
                        .to(7.6, 9.6)
                        .to(12.0, 5.6)
                        .to(12.0, 18.4)
                        .to(7.6, 14.4)
                        .to(4.0, 14.4)
                        .close(),
                )),
                line(Path::start(15.6, 9.6).to(20.4, 14.4)),
                line(Path::start(20.4, 9.6).to(15.6, 14.4)),
            ],
            Self::Clock => vec![
                tinted(Shape::circle(12.0, 12.0, 9.0)),
                line(Path::start(12.0, 7.0).to(12.0, 12.0).to(15.4, 14.0)),
            ],
            Self::Copy => vec![
                line(Path::start(5.5, 15.5).to(4.0, 15.5).to(4.0, 4.0).to(15.5, 4.0).to(15.5, 5.5)),
                tinted(rect(8.5, 8.5, 11.5, 11.5, 3.0)),
            ],
            Self::Microphone => vec![
                tinted(rect(8.6, 3.0, 6.8, 11.4, 3.4)),
                line(Path::start(5.4, 11.4).curve((5.4, 15.4), (8.2, 17.6), (12.0, 17.6)).curve(
                    (15.8, 17.6),
                    (18.6, 15.4),
                    (18.6, 11.4),
                )),
                line(Path::start(12.0, 17.8).to(12.0, 21.0)),
            ],
            Self::Camera => vec![
                tinted(rect(2.8, 7.0, 18.4, 13.0, 3.6)),
                line(Path::start(8.0, 6.8).to(9.4, 4.2).to(14.6, 4.2).to(16.0, 6.8)),
                Stroke { shape: Shape::circle(12.0, 13.4, 3.3), tint: false },
            ],
            Self::Pin => vec![
                tinted(Shape::Path(
                    Path::start(8.4, 3.4)
                        .to(15.6, 3.4)
                        .to(14.8, 9.6)
                        .to(18.0, 13.6)
                        .to(6.0, 13.6)
                        .to(9.2, 9.6)
                        .close(),
                )),
                line(Path::start(12.0, 13.8).to(12.0, 20.8)),
            ],
            Self::Search => {
                vec![tinted(Shape::circle(10.6, 10.6, 6.8)), line(Path::start(15.6, 15.6).to(20.4, 20.4))]
            }
            Self::Link => vec![
                line(
                    Path::start(10.6, 6.6)
                        .to(12.6, 4.8)
                        .curve((14.8, 2.8), (17.6, 3.0), (19.4, 4.8))
                        .curve((21.2, 6.6), (21.2, 9.4), (19.2, 11.4))
                        .to(16.6, 13.8)
                        .curve((14.8, 15.4), (12.0, 15.4), (10.2, 13.6)),
                ),
                line(
                    Path::start(13.4, 17.4)
                        .to(11.4, 19.2)
                        .curve((9.2, 21.2), (6.4, 21.0), (4.6, 19.2))
                        .curve((2.8, 17.4), (2.8, 14.6), (4.8, 12.6))
                        .to(7.4, 10.2)
                        .curve((9.2, 8.6), (12.0, 8.6), (13.8, 10.4)),
                ),
            ],
            Self::Crop => vec![
                line(Path::start(7.0, 2.8).to(7.0, 17.0).to(21.2, 17.0)),
                line(Path::start(2.8, 7.0).to(17.0, 7.0).to(17.0, 21.2)),
            ],
            Self::Headphones => vec![
                line(
                    Path::start(4.2, 14.4)
                        .to(4.2, 12.0)
                        .curve((4.2, 6.8), (7.6, 3.6), (12.0, 3.6))
                        .curve((16.4, 3.6), (19.8, 6.8), (19.8, 12.0))
                        .to(19.8, 14.4),
                ),
                tinted(rect(3.4, 13.4, 4.8, 7.0, 2.2)),
                tinted(rect(15.8, 13.4, 4.8, 7.0, 2.2)),
            ],
            Self::Gear => {
                let mut strokes = vec![
                    tinted(Shape::circle(12.0, 12.0, 6.2)),
                    Stroke { shape: Shape::circle(12.0, 12.0, 2.3), tint: false },
                ];
                strokes.extend((0..8).map(|tooth| {
                    let (sin, cos) = (tooth as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    line(
                        Path::start(12.0 + cos * 6.6, 12.0 + sin * 6.6)
                            .to(12.0 + cos * 8.9, 12.0 + sin * 8.9),
                    )
                }));
                strokes
            }
            Self::Screen => vec![
                tinted(rect(2.8, 4.0, 18.4, 12.6, 3.0)),
                line(Path::start(8.4, 20.2).to(15.6, 20.2)),
                line(Path::start(12.0, 16.8).to(12.0, 20.0)),
            ],
            Self::Bolt => vec![tinted(Shape::Path(
                Path::start(13.4, 3.4)
                    .to(5.6, 13.6)
                    .to(11.4, 13.6)
                    .to(10.4, 20.6)
                    .to(18.4, 10.4)
                    .to(12.6, 10.4)
                    .close(),
            ))],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tokens::size::ICON_STROKE;

    #[test]
    fn icons_fit_the_grid_with_room_for_the_stroke() {
        let half = ICON_STROKE / 2.0;
        for icon in Icon::ALL {
            let strokes = icon.strokes();
            assert!(!strokes.is_empty());
            for stroke in strokes {
                let (min, max) = stroke.shape.bounds();
                assert!(min.0 >= half && min.1 >= half, "{icon:?} {min:?}");
                assert!(max.0 <= GRID - half && max.1 <= GRID - half, "{icon:?} {max:?}");
            }
        }
    }
}
