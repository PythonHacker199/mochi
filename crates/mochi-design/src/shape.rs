//! Minimal vector shapes shared by the mascot and the icons.

/// `x`, `y`. The y axis points down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point(pub f32, pub f32);

impl From<(f32, f32)> for Point {
    fn from((x, y): (f32, f32)) -> Self {
        Self(x, y)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Ellipse { c: Point, rx: f32, ry: f32 },
    RoundRect { x: f32, y: f32, w: f32, h: f32, r: f32 },
    Path(Path),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    Line(Point),
    Curve(Point, Point, Point),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    pub start: Point,
    pub segments: Vec<Segment>,
    pub closed: bool,
}

impl Path {
    pub fn start(x: f32, y: f32) -> Self {
        Self { start: Point(x, y), segments: Vec::new(), closed: false }
    }

    pub fn to(mut self, x: f32, y: f32) -> Self {
        self.segments.push(Segment::Line(Point(x, y)));
        self
    }

    pub fn curve(mut self, a: impl Into<Point>, b: impl Into<Point>, end: impl Into<Point>) -> Self {
        self.segments.push(Segment::Curve(a.into(), b.into(), end.into()));
        self
    }

    pub fn close(mut self) -> Self {
        self.closed = true;
        self
    }

    /// Part of an ellipse. Angles are in degrees, clockwise from three o'clock.
    ///
    /// Each piece spans at most 90 degrees, where a cubic Bezier with handle
    /// length `4/3 * tan(angle / 4)` is within 0.03% of a true arc.
    pub fn arc(c: Point, rx: f32, ry: f32, from: f32, sweep: f32) -> Self {
        let pieces = (sweep.abs() / 90.0).ceil().max(1.0);
        let step = (sweep / pieces).to_radians();
        let handle = 4.0 / 3.0 * (step / 4.0).tan();
        let at = |a: f32| Point(c.0 + rx * a.cos(), c.1 + ry * a.sin());
        let slope = |a: f32| Point(-rx * a.sin(), ry * a.cos());

        let mut angle = from.to_radians();
        let first = at(angle);
        let mut path = Self::start(first.0, first.1);
        for _ in 0..pieces as u32 {
            let next = angle + step;
            let (p0, p3, d0, d3) = (at(angle), at(next), slope(angle), slope(next));
            path = path.curve(
                (p0.0 + d0.0 * handle, p0.1 + d0.1 * handle),
                (p3.0 - d3.0 * handle, p3.1 - d3.1 * handle),
                p3,
            );
            angle = next;
        }
        path
    }
}

impl Shape {
    pub fn circle(x: f32, y: f32, r: f32) -> Self {
        Self::Ellipse { c: Point(x, y), rx: r, ry: r }
    }

    /// Corners of a box that contains the shape (control points included).
    pub fn bounds(&self) -> (Point, Point) {
        match self {
            Self::Ellipse { c, rx, ry } => (Point(c.0 - rx, c.1 - ry), Point(c.0 + rx, c.1 + ry)),
            Self::RoundRect { x, y, w, h, .. } => (Point(*x, *y), Point(x + w, y + h)),
            Self::Path(path) => {
                let mut min = path.start;
                let mut max = path.start;
                let mut include = |p: &Point| {
                    min = Point(min.0.min(p.0), min.1.min(p.1));
                    max = Point(max.0.max(p.0), max.1.max(p.1));
                };
                for segment in &path.segments {
                    match segment {
                        Segment::Line(p) => include(p),
                        Segment::Curve(a, b, p) => [a, b, p].into_iter().for_each(&mut include),
                    }
                }
                (min, max)
            }
        }
    }

    /// One SVG element carrying the given attributes.
    pub fn to_svg(&self, attributes: &str) -> String {
        match self {
            Self::Ellipse { c, rx, ry } => {
                format!("<ellipse cx=\"{}\" cy=\"{}\" rx=\"{rx}\" ry=\"{ry}\" {attributes}/>", c.0, c.1)
            }
            Self::RoundRect { x, y, w, h, r } => {
                format!("<rect x=\"{x}\" y=\"{y}\" width=\"{w}\" height=\"{h}\" rx=\"{r}\" {attributes}/>")
            }
            Self::Path(path) => {
                let mut d = format!("M{:.2} {:.2}", path.start.0, path.start.1);
                for segment in &path.segments {
                    d.push_str(&match segment {
                        Segment::Line(p) => format!("L{:.2} {:.2}", p.0, p.1),
                        Segment::Curve(a, b, p) => {
                            format!("C{:.2} {:.2} {:.2} {:.2} {:.2} {:.2}", a.0, a.1, b.0, b.1, p.0, p.1)
                        }
                    });
                }
                if path.closed {
                    d.push('Z');
                }
                format!("<path d=\"{d}\" {attributes}/>")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_arc_returns_to_its_start_and_stays_on_the_circle() {
        let path = Path::arc(Point(10.0, 10.0), 5.0, 5.0, 0.0, 360.0);
        assert_eq!(path.segments.len(), 4);
        let ends = path.segments.iter().map(|s| match s {
            Segment::Line(p) | Segment::Curve(_, _, p) => *p,
        });
        for p in ends {
            let distance = ((p.0 - 10.0).powi(2) + (p.1 - 10.0).powi(2)).sqrt();
            assert!((distance - 5.0).abs() < 0.001);
        }
    }
}
