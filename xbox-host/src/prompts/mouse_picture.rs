//! Pictures of a mouse: one of its buttons lit, or arrows beside it for the way it is moved or
//! its wheel is turned. In twips, within the square of 1280 that a picture of the prompts has.
use super::drawing::Layers;
use super::outline::{Bounds, Edge, Outline, Point, arc, bounds, rounded};
use super::signs::Way;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// The body, 50 to 1230 high; with the buttons at its left side it stands in the middle.
const MIDDLE: f64 = 692.0;
const HALF_WIDTH: f64 = 365.0;
const TOP: f64 = 50.0;
const BOTTOM: f64 = 1230.0;
const LEFT: f64 = MIDDLE - HALF_WIDTH;
const RIGHT: f64 = MIDDLE + HALF_WIDTH;
const NOSE: f64 = 320.0;
const HEEL: f64 = HALF_WIDTH;

/// The black around everything, and half of that between the parts.
const BORDER: f64 = 50.0;
const HALF_SEAM: f64 = 23.0;
const INNER: Bounds = [LEFT + BORDER, TOP + BORDER, RIGHT - BORDER, BOTTOM - BORDER];
const INNER_HALF_WIDTH: f64 = HALF_WIDTH - BORDER;
const INNER_NOSE: f64 = NOSE - BORDER;
const INNER_HEEL: f64 = HEEL - BORDER;
const AT_THE_SEAM: f64 = 16.0;
const AT_THE_WALL: f64 = 24.0;

const WHEEL_HALF_WIDTH: f64 = 68.0;
const WHEEL: Bounds = [MIDDLE - WHEEL_HALF_WIDTH, 192.0, MIDDLE + WHEEL_HALF_WIDTH, 486.0];
const AROUND_THE_WHEEL: f64 = WHEEL_HALF_WIDTH + 38.0;

/// The buttons at the side: the upper goes forward, the lower back.
const FORWARD: [f64; 2] = [342.0, 558.0];
const BACK: [f64; 2] = [646.0, 862.0];
const SIDE_RIGHT: f64 = LEFT + 4.0;
const SIDE_LEFT: f64 = SIDE_RIGHT - 66.0;
const SIDE_RADIUS: f64 = 28.0;
const SIDE_INNER_RADIUS: f64 = 12.0;
const SIDE_BORDER: f64 = 40.0;

const WHOLE: Bounds = [SIDE_LEFT - SIDE_BORDER, TOP, RIGHT, BOTTOM];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    LeftButton,
    RightButton,
    Wheel,
    BackButton,
    ForwardButton,
    Palm,
}

/// The seam between the buttons and the palm is a flat arch, `below` lower.
fn waist(x: f64, below: f64) -> f64 {
    616.0 + below - 26.0 * ((x - MIDDLE) / INNER_HALF_WIDTH).powi(2)
}

/// Along the seam to `to`.
fn along_the_waist(from: f64, to: f64, below: f64) -> Edge {
    let slope = -52.0 * (from - MIDDLE) / INNER_HALF_WIDTH.powi(2);
    let half = (from + to) / 2.0;
    Edge::Curve { control: [half, waist(from, below) + slope * (half - from)], to: [to, waist(to, below)] }
}

fn left_button() -> Outline {
    let [left, top, ..] = INNER;
    let seam = MIDDLE - HALF_SEAM;
    let angle = (HALF_SEAM / AROUND_THE_WHEEL).asin();
    let (upper, lower) = (WHEEL[1] + WHEEL_HALF_WIDTH, WHEEL[3] - WHEEL_HALF_WIDTH);
    let (seam_ends, wall_ends) = (waist(seam, -HALF_SEAM), waist(left, -HALF_SEAM));
    let mut edges = vec![
        Edge::Line([seam - AT_THE_SEAM, top]),
        Edge::Curve { control: [seam, top], to: [seam, top + AT_THE_SEAM] },
        Edge::Line([seam, upper - AROUND_THE_WHEEL * angle.cos()]),
    ];
    edges.extend(arc([MIDDLE, upper], AROUND_THE_WHEEL, -FRAC_PI_2 - angle, -PI, 2));
    edges.push(Edge::Line([MIDDLE - AROUND_THE_WHEEL, lower]));
    edges.extend(arc([MIDDLE, lower], AROUND_THE_WHEEL, PI, FRAC_PI_2 + angle, 2));
    edges.extend([
        Edge::Line([seam, seam_ends - AT_THE_SEAM]),
        Edge::Curve { control: [seam, seam_ends], to: [seam - AT_THE_SEAM, waist(seam - AT_THE_SEAM, -HALF_SEAM)] },
        along_the_waist(seam - AT_THE_SEAM, left + AT_THE_WALL, -HALF_SEAM),
        Edge::Curve { control: [left, wall_ends], to: [left, wall_ends - AT_THE_WALL] },
        Edge::Line([left, top + INNER_NOSE]),
    ]);
    edges.extend(arc([left + INNER_NOSE, top + INNER_NOSE], INNER_NOSE, PI, 1.5 * PI, 2));
    Outline::closed([left + INNER_NOSE, top], edges)
}

fn palm() -> Outline {
    let [left, _, right, bottom] = INNER;
    let begins = waist(left, HALF_SEAM);
    let start = [left + AT_THE_WALL, waist(left + AT_THE_WALL, HALF_SEAM)];
    let mut edges = vec![
        along_the_waist(start[0], right - AT_THE_WALL, HALF_SEAM),
        Edge::Curve { control: [right, begins], to: [right, begins + AT_THE_WALL] },
        Edge::Line([right, bottom - INNER_HEEL]),
    ];
    edges.extend(arc([right - INNER_HEEL, bottom - INNER_HEEL], INNER_HEEL, 0.0, FRAC_PI_2, 2));
    edges.extend(arc([left + INNER_HEEL, bottom - INNER_HEEL], INNER_HEEL, FRAC_PI_2, PI, 2));
    edges.extend([Edge::Line([left, begins + AT_THE_WALL]), Edge::Curve { control: [left, begins], to: start }]);
    Outline::closed(start, edges)
}

fn side_button([top, bottom]: [f64; 2]) -> Outline {
    rounded([SIDE_LEFT, top, SIDE_RIGHT, bottom], [SIDE_RADIUS, SIDE_INNER_RADIUS, SIDE_INNER_RADIUS, SIDE_RADIUS])
}

/// The black silhouette around the body and the buttons at its side.
fn casing() -> Outline {
    const LEFT_OF_ALL: f64 = SIDE_LEFT - SIDE_BORDER;
    const RADIUS: f64 = SIDE_RADIUS + SIDE_BORDER * 0.72;
    /// Between the two buttons the silhouette goes in a little.
    const NOTCH: f64 = LEFT_OF_ALL + 24.0;
    const HALF_NOTCH: f64 = LEFT_OF_ALL + 12.0;
    let (top, bottom, between) = (FORWARD[0] - SIDE_BORDER, BACK[1] + SIDE_BORDER, (FORWARD[1] + BACK[0]) / 2.0);
    let (nose, heel) = (TOP + NOSE, BOTTOM - HEEL);
    let meets_the_heel = PI - ((bottom - heel) / HEEL).asin();
    let meets_the_nose = PI + ((nose - top) / NOSE).asin();
    let mut edges = vec![Edge::Line([RIGHT - NOSE, TOP])];
    edges.extend(arc([RIGHT - NOSE, nose], NOSE, -FRAC_PI_2, 0.0, 2));
    edges.push(Edge::Line([RIGHT, heel]));
    edges.extend(arc([RIGHT - HEEL, heel], HEEL, 0.0, FRAC_PI_2, 2));
    edges.extend(arc([LEFT + HEEL, heel], HEEL, FRAC_PI_2, meets_the_heel, 2));
    edges.push(Edge::Line([LEFT_OF_ALL + RADIUS, bottom]));
    edges.extend(arc([LEFT_OF_ALL + RADIUS, bottom - RADIUS], RADIUS, FRAC_PI_2, PI, 2));
    edges.extend([
        Edge::Line([LEFT_OF_ALL, between + 40.0]),
        Edge::Curve { control: [LEFT_OF_ALL, between + 26.0], to: [HALF_NOTCH, between + 13.0] },
        Edge::Curve { control: [NOTCH, between], to: [HALF_NOTCH, between - 13.0] },
        Edge::Curve { control: [LEFT_OF_ALL, between - 26.0], to: [LEFT_OF_ALL, between - 40.0] },
        Edge::Line([LEFT_OF_ALL, top + RADIUS]),
    ]);
    edges.extend(arc([LEFT_OF_ALL + RADIUS, top + RADIUS], RADIUS, PI, 1.5 * PI, 2));
    edges.push(Edge::Line([LEFT + NOSE + NOSE * meets_the_nose.cos(), top]));
    edges.extend(arc([LEFT + NOSE, nose], NOSE, meets_the_nose, 1.5 * PI, 2));
    Outline::closed([LEFT + NOSE, TOP], edges)
}

/// The mouse with this part of it lit, or none.
fn mouse(lit: Option<Part>) -> Layers {
    let left = left_button();
    let parts = [
        (Part::Palm, palm()),
        (Part::RightButton, left.mirrored(MIDDLE)),
        (Part::LeftButton, left),
        (Part::Wheel, rounded(WHEEL, [WHEEL_HALF_WIDTH; 4])),
        (Part::BackButton, side_button(BACK)),
        (Part::ForwardButton, side_button(FORWARD)),
    ];
    let (lit_parts, others): (Vec<_>, Vec<_>) = parts.into_iter().partition(|(part, _)| lit == Some(*part));
    let others: Vec<Outline> = others.into_iter().map(|(_, outline)| outline).collect();
    // White under the holes of the black, larger than they are, so that no seam shines through.
    const INSET: f64 = 22.0;
    let body = [LEFT + INSET, TOP + INSET, RIGHT - INSET, BOTTOM - INSET];
    let mut white = vec![rounded(body, [NOSE - INSET, NOSE - INSET, HEEL - INSET, HEEL - INSET])];
    for (part, [top, bottom]) in [(Part::ForwardButton, FORWARD), (Part::BackButton, BACK)] {
        if lit != Some(part) {
            let under = [SIDE_LEFT - SIDE_BORDER + 20.0, top - 16.0, SIDE_RIGHT + 10.0, bottom + 16.0];
            white.push(rounded(under, [34.0, SIDE_INNER_RADIUS, SIDE_INNER_RADIUS, 34.0]));
        }
    }
    Layers {
        white,
        black: std::iter::once(casing()).chain(others.iter().map(Outline::reversed)).collect(),
        lit: lit_parts.into_iter().map(|(_, outline)| outline).collect(),
        white_alone: others,
    }
}

pub fn button(lit: Part) -> (Layers, Bounds) {
    (mouse(Some(lit)), WHOLE)
}

/// The corners, clockwise, are circles of this radius.
fn rounded_triangle(corners: [Point; 3], radius: f64) -> Outline {
    let sides = [0, 1, 2].map(|side| {
        let [from, to] = [corners[side], corners[(side + 1) % 3]];
        // Outwards, as y goes down.
        let out = [to[1] - from[1], from[0] - to[0]];
        out[1].atan2(out[0])
    });
    let at = |corner: Point, angle: f64| [corner[0] + radius * angle.cos(), corner[1] + radius * angle.sin()];
    let mut edges = Vec::new();
    for side in 0..3 {
        let (corner, from) = (corners[(side + 1) % 3], sides[side]);
        edges.push(Edge::Line(at(corner, from)));
        edges.extend(arc(corner, radius, from, from + (sides[(side + 1) % 3] - from).rem_euclid(TAU), 2));
    }
    Outline::closed(at(corners[0], sides[0]), edges)
}

/// An arrow that fills these bounds with its black border.
fn arrow(way: Way, [left, top, right, bottom]: Bounds, radius: f64, border: f64) -> [Outline; 2] {
    let all = radius + border;
    let [left, top, right, bottom] = [left + all, top + all, right - all, bottom - all];
    let (across, down) = ((left + right) / 2.0, (top + bottom) / 2.0);
    let corners = match way {
        Way::Up => [[across, top], [right, bottom], [left, bottom]],
        Way::Down => [[across, bottom], [left, top], [right, top]],
        Way::Left => [[left, down], [right, top], [right, bottom]],
        Way::Right => [[right, down], [left, bottom], [left, top]],
    };
    [rounded_triangle(corners, all), rounded_triangle(corners, radius)]
}

/// The mouse so high, with its wheel at `wheel_at` and its middle at `down`.
fn placed(drawn: &Layers, wheel_at: f64, down: f64, height: f64) -> Layers {
    let size = height / (BOTTOM - TOP);
    drawn.moved(|[x, y]| [wheel_at + (x - MIDDLE) * size, down + (y - (TOP + BOTTOM) / 2.0) * size])
}

fn with_arrows(drawn: Layers, arrows: &[(Way, Bounds)], radius: f64, border: f64) -> (Layers, Bounds) {
    let mut all = drawn;
    for (way, bounds) in arrows {
        let [black, lit] = arrow(*way, *bounds, radius, border);
        all.black.push(black);
        all.lit.push(lit);
    }
    let bounds = bounds(&all.black);
    (all, bounds)
}

const HALF: f64 = 640.0;
/// Where the wheel is, so that the mouse with its side buttons stands in the middle.
const AXIS: f64 = 656.0;

/// The mouse with this part lit, and an arrow above or below it.
fn up_or_down(lit: Option<Part>, is_up: bool) -> (Layers, Bounds) {
    let (way, down, top) = if is_up { (Way::Up, 792.0, 68.0) } else { (Way::Down, 488.0, 964.0) };
    with_arrows(placed(&mouse(lit), AXIS, down, 840.0), &[(way, [AXIS - 192.0, top, AXIS + 192.0, top + 248.0])], 22.0, 36.0)
}

pub fn wheel(is_up: bool) -> (Layers, Bounds) {
    up_or_down(Some(Part::Wheel), is_up)
}

/// The mouse moved in one of these ways, or in any of them.
pub fn moved(ways: &[Way]) -> Option<(Layers, Bounds)> {
    let plain = |wheel_at, height| placed(&mouse(None), wheel_at, HALF, height);
    Some(match ways {
        [way @ (Way::Up | Way::Down)] => up_or_down(None, *way == Way::Up),
        [Way::Left] => with_arrows(plain(840.0, 960.0), &[(Way::Left, [144.0, HALF - 192.0, 400.0, HALF + 192.0])], 22.0, 36.0),
        [Way::Right] => with_arrows(plain(523.0, 960.0), &[(Way::Right, [880.0, HALF - 192.0, 1136.0, HALF + 192.0])], 22.0, 36.0),
        [Way::Up, Way::Down] => {
            let arrows = [(Way::Up, [AXIS - 170.0, 46.0, AXIS + 170.0, 266.0]), (Way::Down, [AXIS - 170.0, 1014.0, AXIS + 170.0, 1234.0])];
            with_arrows(plain(AXIS, 670.0), &arrows, 20.0, 34.0)
        }
        [Way::Left, Way::Right] => {
            let arrows =
                [(Way::Left, [40.0, HALF - 180.0, 270.0, HALF + 180.0]), (Way::Right, [1010.0, HALF - 180.0, 1240.0, HALF + 180.0])];
            with_arrows(plain(680.0, 920.0), &arrows, 20.0, 34.0)
        }
        [_, _, _, _] => {
            let arrows = [
                (Way::Up, [AXIS - 156.0, 50.0, AXIS + 156.0, 266.0]),
                (Way::Down, [AXIS - 156.0, 1014.0, AXIS + 156.0, 1230.0]),
                (Way::Left, [136.0, HALF - 156.0, 352.0, HALF + 156.0]),
                (Way::Right, [902.0, HALF - 156.0, 1118.0, HALF + 156.0]),
            ];
            with_arrows(plain(AXIS, 670.0), &arrows, 20.0, 34.0)
        }
        _ => return None,
    })
}
