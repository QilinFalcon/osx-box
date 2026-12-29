//! Closed outlines of lines and curves, in whatever unit the drawing is made. On the screen y
//! goes down. A filled outline runs clockwise, a hole in it the other way.

pub type Point = [f64; 2];
/// Left, top, right, bottom.
pub type Bounds = [f64; 4];

/// From where the edge before it ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Edge {
    Line(Point),
    /// A quadratic curve.
    Curve {
        control: Point,
        to: Point,
    },
}

impl Edge {
    pub fn to(self) -> Point {
        match self {
            Self::Line(to) | Self::Curve { to, .. } => to,
        }
    }

    fn led_to(self, to: Point) -> Self {
        match self {
            Self::Line(_) => Self::Line(to),
            Self::Curve { control, .. } => Self::Curve { control, to },
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub start: Point,
    pub edges: Vec<Edge>,
}

impl Outline {
    /// The last edge ends where the outline starts, whatever was lost in the reckoning.
    pub fn closed(start: Point, mut edges: Vec<Edge>) -> Self {
        if let Some(last) = edges.last_mut() {
            *last = last.led_to(start);
        }
        Self { start, edges }
    }

    /// With the points that draw the curves to them.
    pub fn points(&self) -> impl Iterator<Item = Point> {
        let of_edge = |edge: &Edge| match *edge {
            Edge::Line(to) => [to, to],
            Edge::Curve { control, to } => [control, to],
        };
        std::iter::once(self.start).chain(self.edges.iter().flat_map(of_edge))
    }

    pub fn moved(&self, place: impl Fn(Point) -> Point) -> Self {
        let edge = |edge: &Edge| match *edge {
            Edge::Line(to) => Edge::Line(place(to)),
            Edge::Curve { control, to } => Edge::Curve { control: place(control), to: place(to) },
        };
        Self { start: place(self.start), edges: self.edges.iter().map(edge).collect() }
    }

    /// The same line drawn the other way.
    pub fn reversed(&self) -> Self {
        let begins: Vec<Point> = std::iter::once(self.start).chain(self.edges.iter().map(|edge| edge.to())).collect();
        let edges = self.edges.iter().zip(&begins).rev().map(|(edge, begin)| edge.led_to(*begin)).collect();
        Self::closed(begins[begins.len() - 1], edges)
    }

    /// Mirrored at the line `x = axis`, still in its own direction.
    pub fn mirrored(&self, axis: f64) -> Self {
        self.moved(|[x, y]| [2.0 * axis - x, y]).reversed()
    }
}

pub fn bounds<'a>(outlines: impl IntoIterator<Item = &'a Outline>) -> Bounds {
    let nothing = [f64::MAX, f64::MAX, f64::MIN, f64::MIN];
    let points = outlines.into_iter().flat_map(Outline::points);
    points.fold(nothing, |[left, top, right, bottom], [x, y]| [left.min(x), top.min(y), right.max(x), bottom.max(y)])
}

/// A part of a circle in `pieces` curves, without its first point.
pub fn arc(centre: Point, radius: f64, from: f64, to: f64, pieces: u32) -> impl Iterator<Item = Edge> {
    let step = (to - from) / f64::from(pieces);
    let at = move |angle: f64, far: f64| [centre[0] + far * angle.cos(), centre[1] + far * angle.sin()];
    (1..=pieces).map(move |piece| {
        let end = from + f64::from(piece) * step;
        Edge::Curve { control: at(end - step / 2.0, radius / (step / 2.0).cos()), to: at(end, radius) }
    })
}

/// The radii of the corners clockwise from the left top one.
pub fn rounded([left, top, right, bottom]: Bounds, [left_top, right_top, right_bottom, left_bottom]: [f64; 4]) -> Outline {
    use std::f64::consts::{FRAC_PI_2, PI};
    let mut edges = Vec::new();
    let corners = [
        ([right - right_top, top + right_top], right_top, -FRAC_PI_2),
        ([right - right_bottom, bottom - right_bottom], right_bottom, 0.0),
        ([left + left_bottom, bottom - left_bottom], left_bottom, FRAC_PI_2),
        ([left + left_top, top + left_top], left_top, PI),
    ];
    for (centre, radius, angle) in corners {
        edges.push(Edge::Line([centre[0] + radius * angle.cos(), centre[1] + radius * angle.sin()]));
        edges.extend(arc(centre, radius, angle, angle + FRAC_PI_2, 2));
    }
    Outline::closed([left + left_top, top], edges)
}
