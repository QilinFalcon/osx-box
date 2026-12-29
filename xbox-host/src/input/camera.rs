//! The mouse as the camera itself: the game asks each of its cameras how far the player looked,
//! and gets the mouse's movement added, without a stick or a dead zone between.
use std::time::{Duration, Instant};

/// Of the camera, for a point of the mouse at a sensitivity of 1.
const RADIANS: f32 = 0.0015;
/// A camera that was not asked for longer than this is not the one the player looks through.
const STILL_ASKED: Duration = Duration::from_millis(100);
/// While the game goes over from one camera to another it asks both in one frame.
const SAME_FRAME: Duration = Duration::from_micros(1500);

#[derive(Debug, Default)]
pub struct Camera {
    moved: [f32; 2],
    given: Option<Given>,
    pub zoom: f32,
}

#[derive(Clone, Copy, Debug)]
struct Given {
    camera: u64,
    at: Instant,
    turn: [f32; 2],
}

impl Camera {
    /// The mouse's movement for whoever asks next, in points at a sensitivity of 1.
    pub fn turn(&mut self, moved: [f32; 2]) {
        self.moved = [0, 1].map(|axis| self.moved[axis] + moved[axis]);
    }

    pub fn is_asked(&self, now: Instant) -> bool {
        self.given.is_some_and(|given| now.duration_since(given.at) < STILL_ASKED)
    }

    /// How far to turn: to the left and up, in radians.
    pub fn give(&mut self, camera: u64, now: Instant) -> [f32; 2] {
        if let Some(given) = self.given
            && given.camera != camera
            && now.duration_since(given.at) < SAME_FRAME
        {
            return given.turn;
        }
        // What came while no camera was asked, in a menu, would make the view jump.
        let was_asked = self.is_asked(now);
        let moved = std::mem::take(&mut self.moved);
        let turn = if was_asked { moved.map(|points| -points * RADIANS) } else { [0.0; 2] };
        self.given = Some(Given { camera, at: now, turn });
        turn
    }

    /// The angle of a view, in degrees, as near as the player's wheel has brought it.
    pub fn narrowed(&self, angle: f32) -> f32 {
        if self.zoom <= 1.0 || !(1.0..130.0).contains(&angle) {
            return angle;
        }
        2.0 * ((angle.to_radians() / 2.0).tan() / self.zoom).atan().to_degrees()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_movement_is_given_once_a_frame_and_not_saved_up() {
        let mut camera = Camera::default();
        let start = Instant::now();
        let after = |milliseconds| start + Duration::from_millis(milliseconds);
        camera.turn([500.0, 0.0]);
        assert_eq!(camera.give(1, start), [0.0; 2]);
        camera.turn([10.0, -20.0]);
        let turn = camera.give(1, after(16));
        assert!((turn[0] + 0.015).abs() < 1e-6 && (turn[1] - 0.03).abs() < 1e-6);
        assert_eq!(camera.give(2, after(17)), turn, "the camera it goes over to");
        assert_eq!(camera.give(1, after(33)), [0.0; 2]);
        assert!(camera.is_asked(after(100)) && !camera.is_asked(after(200)));
    }

    #[test]
    fn a_view_twice_as_near_shows_half_as_much() {
        let camera = Camera { zoom: 2.0, ..Camera::default() };
        assert!((camera.narrowed(90.0) - 53.13).abs() < 0.01);
        assert_eq!(Camera::default().narrowed(90.0), 90.0);
    }
}
