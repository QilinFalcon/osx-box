//! What the keys and the mouse do at the wheel and in a plane, in place of what they do on foot.
use super::bindings::{Driving, Flying};
use super::keys::{Key, Pressed};
use super::mouse::{Springing, stick_of_keys};
use super::steering::{button, buttons};
use host_native::Controller;
use std::time::Duration;

/// The wheel of a car: keys turn it as a hand would, and do not throw it over.
#[derive(Debug, Default)]
pub struct Wheel {
    turned: f32,
}

impl Wheel {
    pub fn step(&mut self, keys: &Driving, pressed: &Pressed, since: Duration) {
        /// [guess] From the middle to the end, and back again.
        const TO_THE_END: f32 = 0.12;
        const BACK: f32 = 0.06;
        let wanted = pressed.along(&keys.left, &keys.right);
        let turns_back = wanted == 0.0 || wanted * self.turned < 0.0;
        let most = since.as_secs_f32() / if turns_back { BACK } else { TO_THE_END };
        self.turned += (wanted - self.turned).clamp(-most, most);
    }

    pub fn drive(&self, keys: &Driving, pressed: &Pressed, on_foot: Controller) -> Controller {
        let done = [
            (&keys.shoot, button::RIGHT_SHOULDER),
            (&keys.handbrake, button::A),
            (&keys.horn, button::LEFT_STICK),
            (&keys.radio_wheel, button::LEFT),
            (&keys.headlights, button::X),
        ];
        let is_pressed = |keys: &[Key]| f32::from(pressed.any(keys));
        Controller {
            buttons: on_foot.buttons | buttons(done, |keys| pressed.any(keys)),
            triggers: [is_pressed(&keys.brake), is_pressed(&keys.gas)],
            left_stick: [self.turned, pressed.along(&keys.lean_back, &keys.lean_forward)],
            ..on_foot
        }
    }
}

pub fn fly(keys: &Flying, pressed: &Pressed, mouse: &Springing, on_foot: Controller) -> Controller {
    let done =
        [(&keys.yaw_left, button::X), (&keys.yaw_right, button::B), (&keys.fire, button::RIGHT_SHOULDER), (&keys.gear, button::LEFT_STICK)];
    let is_pressed = |keys: &[Key]| f32::from(pressed.any(keys));
    // The mouse pulled to the player raises the nose, as the stick pulled back does.
    let of_the_keys = stick_of_keys(pressed.along(&keys.roll_left, &keys.roll_right), pressed.along(&keys.nose_up, &keys.nose_down));
    let of_the_mouse = mouse.stick();
    Controller {
        buttons: on_foot.buttons | buttons(done, |keys| pressed.any(keys)),
        triggers: [is_pressed(&keys.throttle_down), is_pressed(&keys.throttle_up)],
        left_stick: [0, 1].map(|axis| (of_the_keys[axis] + of_the_mouse[axis]).clamp(-1.0, 1.0)),
        ..on_foot
    }
}
