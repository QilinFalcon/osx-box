//! The mouse as a stick, in the ways it can be one. Movement is in points, as macOS moves
//! the pointer: to the right and down.
use std::time::Duration;

/// Where the game begins to listen to a stick.
pub const BEGIN: f32 = 0.16;
/// Points a second for a stick at its end, at a sensitivity of 1.
const FULL_SPEED: f32 = 700.0;
/// How long a movement is spread: the mouse tells of it in bursts.
const SPREAD: f32 = 0.025;
/// Points for a dragged stick at its end.
const FULL_DRAG: f32 = 400.0;
/// Points from the middle at which a wheel is pointed at, and the farthest it is counted.
const BEGIN_TO_POINT: f32 = 20.0;
const MOST_POINTED: f32 = 80.0;

pub fn length([x, y]: [f32; 2]) -> f32 {
    x.hypot(y)
}

/// A stick moves in a circle.
pub fn stick_of_keys(x: f32, y: f32) -> [f32; 2] {
    no_longer_than(1.0, [x, y])
}

fn no_longer_than(most: f32, position: [f32; 2]) -> [f32; 2] {
    let over = (length(position) / most).max(1.0);
    position.map(|part| part / over)
}

/// A stick for a `deflection` whose end is 1, beyond what the game does not listen to. A
/// stick's y goes up.
fn stick(deflection: [f32; 2]) -> [f32; 2] {
    const NOTHING: f32 = 0.005;
    let [x, y] = no_longer_than(1.0, deflection);
    let far = length([x, y]);
    if far < NOTHING {
        return [0.0; 2];
    }
    let longer = (BEGIN + (1.0 - BEGIN) * far) / far;
    [x * longer, -y * longer]
}

/// The faster it moves, the farther the stick.
#[derive(Debug, Default)]
pub struct Moving {
    points_a_second: [f32; 2],
}

impl Moving {
    pub fn step(&mut self, moved: [f32; 2], since: Duration) {
        let kept = (-since.as_secs_f32() / SPREAD).exp();
        self.points_a_second = [0, 1].map(|axis| self.points_a_second[axis] * kept + moved[axis] / SPREAD);
    }

    pub fn stick(&self) -> [f32; 2] {
        stick(self.points_a_second.map(|speed| speed / FULL_SPEED))
    }
}

/// The stick stays where the mouse drags it.
#[derive(Debug, Default)]
pub struct Dragged {
    points: [f32; 2],
}

impl Dragged {
    pub fn step(&mut self, moved: [f32; 2]) {
        self.points = no_longer_than(FULL_DRAG, [0, 1].map(|axis| self.points[axis] + moved[axis]));
    }

    pub fn stick(&self) -> [f32; 2] {
        stick(self.points.map(|points| points / FULL_DRAG))
    }
}

/// The stick of a plane: the mouse moves it, and it springs back to the middle.
#[derive(Debug, Default)]
pub struct Springing {
    points: [f32; 2],
}

impl Springing {
    pub fn step(&mut self, moved: [f32; 2], since: Duration) {
        const FULL: f32 = 150.0;
        const BACK: f32 = 0.35;
        let kept = (-since.as_secs_f32() / BACK).exp();
        self.points = no_longer_than(1.0, [0, 1].map(|axis| self.points[axis] * kept + moved[axis] / FULL));
    }

    pub fn stick(&self) -> [f32; 2] {
        stick(self.points)
    }
}

/// The map follows the mouse while its button is held: what the mouse moved is owed to the
/// stick, which pays it off as fast as it is deflected.
#[derive(Debug, Default)]
pub struct DragsTheMap {
    owed: [f32; 2],
    held: Duration,
    way: f32,
}

impl DragsTheMap {
    pub fn step(&mut self, moved: [f32; 2], speed: f32, since: Duration) {
        /// Points a second a stick at its end pays off.
        const PAID: f32 = 500.0;
        const MOST_OWED: f32 = 36.0;
        self.held += since;
        self.way += length(moved);
        let stick = self.pull();
        self.owed = [0, 1].map(|axis| {
            let paid = (stick[axis].abs() * PAID * since.as_secs_f32()).min(self.owed[axis].abs());
            (self.owed[axis] - paid.copysign(self.owed[axis]) + moved[axis] * speed).clamp(-MOST_OWED, MOST_OWED)
        });
    }

    fn pull(&self) -> [f32; 2] {
        const FULL: f32 = 12.0;
        const NOTHING: f32 = 0.5;
        /// Less would be within what the game does not listen to.
        const LEAST: f32 = 0.25;
        self.owed.map(|owed| if owed.abs() < NOTHING { 0.0 } else { (owed.abs() / FULL).clamp(LEAST, 1.0).copysign(owed) })
    }

    /// Against the mouse: the map comes with it.
    pub fn stick(&self) -> [f32; 2] {
        let [x, y] = self.pull();
        [0.0 - x, y]
    }

    /// Whether the button, released now, was only clicked.
    pub fn was_a_click(&self) -> bool {
        self.held <= Duration::from_millis(300) && self.way < 6.0
    }
}

/// For a wheel on the screen: only the direction counts.
#[derive(Debug, Default)]
pub struct Pointing {
    points: [f32; 2],
}

impl Pointing {
    pub fn step(&mut self, moved: [f32; 2]) {
        self.points = no_longer_than(MOST_POINTED, [0, 1].map(|axis| self.points[axis] + moved[axis]));
    }

    pub fn stick(&self) -> [f32; 2] {
        let far = length(self.points);
        if far < BEGIN_TO_POINT { [0.0; 2] } else { [self.points[0] / far, -self.points[1] / far] }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_map_comes_with_the_mouse_and_stops_and_a_short_press_is_a_click() {
        let mut drags = DragsTheMap::default();
        drags.step([2.0, 0.0], 1.0, LOOK);
        assert!(drags.was_a_click());
        (0..10).for_each(|_| drags.step([3.0, 3.0], 1.0, LOOK));
        let [x, y] = drags.stick();
        assert!(x == -1.0 && y == 1.0 && !drags.was_a_click(), "the mouse goes right and down: {x} {y}");
        (0..100).for_each(|_| drags.step([0.0; 2], 1.0, LOOK));
        assert_eq!(drags.stick(), [0.0; 2]);
    }

    const LOOK: Duration = Duration::from_millis(4);

    #[test]
    fn a_steady_movement_is_a_steady_stick_and_ends_soon() {
        let mut moving = Moving::default();
        for _ in 0..100 {
            moving.step([1.4, 0.0], LOOK);
        }
        let [x, y] = moving.stick();
        assert!((x - (0.16 + 0.84 * 0.5)).abs() < 0.05 && y == 0.0, "350 points a second are half: {x}");
        moving.step([400.0, 0.0], LOOK);
        assert!(moving.stick()[0] > 0.999 && length(moving.stick()) < 1.001);
        for _ in 0..100 {
            moving.step([0.0; 2], LOOK);
        }
        assert_eq!(moving.stick(), [0.0; 2]);
    }

    #[test]
    fn a_dragged_stick_stays_and_a_pointed_one_is_at_its_end() {
        let (mut dragged, mut pointing) = (Dragged::default(), Pointing::default());
        dragged.step([0.0, 200.0]);
        dragged.step([0.0; 2]);
        assert!((dragged.stick()[1] + 0.58).abs() < 1e-5);
        pointing.step([0.0, -15.0]);
        assert_eq!(pointing.stick(), [0.0; 2]);
        pointing.step([0.0, -15.0]);
        assert_eq!(pointing.stick(), [0.0, 1.0]);
    }
}
