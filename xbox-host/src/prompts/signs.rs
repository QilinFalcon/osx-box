//! Which key or which move of the mouse does what a control of the controller does. It is asked
//! of the steering itself: each key is pressed for a moment, and what the controller then shows
//! is what the key does. So no picture names a key that does nothing, whatever `controls.toml`
//! says.
use super::look::Look;
use crate::input::bindings::Bindings;
use crate::input::keys::Key;
use crate::input::steering::Steering;
use host_native::Controller;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Control {
    /// One of the bits of `steering::button`.
    Button(u32),
    LeftTrigger,
    RightTrigger,
    LeftStick(Way),
    RightStick(Way),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sign {
    Key(Key),
    /// The mouse moved this way.
    Mouse(Way),
    /// One step of its wheel.
    Wheel {
        is_up: bool,
    },
}

/// The keys that do something, those named first in front, and what the mouse does.
pub struct Signs(Vec<(Control, Sign)>);

/// Longer than a car's wheel takes to turn.
const A_MOMENT: Duration = Duration::from_secs(1);

/// Which way a stick stands that stands in one.
fn way_of([across, up]: [f32; 2]) -> Option<Way> {
    const STANDS: f32 = 0.1;
    match (across.abs() > STANDS, up.abs() > STANDS) {
        (true, false) => Some(if across > 0.0 { Way::Right } else { Way::Left }),
        (false, true) => Some(if up > 0.0 { Way::Up } else { Way::Down }),
        _ => None,
    }
}

/// The control that is used, if it is only one.
fn only_control(seen: &Controller) -> Option<Control> {
    let is_one = seen.buttons.is_power_of_two();
    let used = [
        is_one.then_some(Control::Button(seen.buttons)),
        (seen.triggers[0] > 0.0).then_some(Control::LeftTrigger),
        (seen.triggers[1] > 0.0).then_some(Control::RightTrigger),
        way_of(seen.left_stick).map(Control::LeftStick),
        way_of(seen.right_stick).map(Control::RightStick),
    ];
    let mut used = used.into_iter().flatten();
    used.next().filter(|_| used.next().is_none() && (is_one || seen.buttons == 0))
}

impl Signs {
    /// None for the look of the Xbox.
    pub fn of(bindings: &Bindings, look: Look) -> Option<Self> {
        let player = look.player()?;
        let steering = || {
            let mut steering = Steering::with(bindings.clone());
            steering.step([0.0; 2], A_MOMENT, player, true);
            steering
        };
        let of_a_key = |key: Key| {
            let mut steering = steering();
            steering.press(key);
            steering.step([0.0; 2], A_MOMENT, player, true);
            Some((only_control(&steering.controller())?, Sign::Key(key)))
        };
        let of_the_mouse = |(way, moved): (Way, [f32; 2])| {
            let mut steering = steering();
            let turned = steering.step(moved, A_MOMENT, player, true);
            // On the screen down is more.
            let of_the_camera = way_of([turned[0], -turned[1]]).map(Control::RightStick);
            Some((of_the_camera.or_else(|| only_control(&steering.controller()))?, Sign::Mouse(way)))
        };
        let of_the_wheel = |is_up: bool| {
            let mut steering = steering();
            steering.turn_wheel(is_up);
            Some((only_control(&steering.controller())?, Sign::Wheel { is_up }))
        };
        const FAR: f32 = 500.0;
        let ways = [(Way::Up, [0.0, -FAR]), (Way::Down, [0.0, FAR]), (Way::Left, [-FAR, 0.0]), (Way::Right, [FAR, 0.0])];
        // Before all others the mouse looks, as the keys for it are for those without one.
        let mouse = ways.into_iter().filter_map(of_the_mouse).filter(|(control, _)| matches!(control, Control::RightStick(_)));
        let keys = bindings.in_order(look.player()?).into_iter().filter_map(of_a_key);
        Some(Self(mouse.chain(keys).chain([true, false].into_iter().filter_map(of_the_wheel)).collect()))
    }

    /// The first for this control that `can_be_drawn`.
    pub fn sign(&self, control: Control, can_be_drawn: impl Fn(Sign) -> bool) -> Option<Sign> {
        self.0.iter().find(|(known, sign)| *known == control && can_be_drawn(*sign)).map(|(_, sign)| *sign)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::steering::button;

    fn named(bindings: &Bindings, look: Look, control: Control) -> Option<Sign> {
        Signs::of(bindings, look).unwrap().sign(control, |_| true)
    }

    fn key(name: &str) -> Option<Sign> {
        Key::try_from(name.to_owned()).ok().map(Sign::Key)
    }

    #[test]
    fn a_control_is_named_by_the_key_that_does_it_there() {
        let bindings = Bindings::default();
        let said = |look| {
            [Control::Button(button::A), Control::Button(button::B), Control::Button(button::RIGHT_SHOULDER), Control::RightTrigger]
                .map(|control| named(&bindings, look, control))
        };
        assert_eq!(said(Look::OnFoot), [key("SPACE"), key("BACKSPACE"), key("Q"), key("MOUSE1")]);
        assert_eq!(said(Look::Menu), [key("ENTER"), key("BACKSPACE"), key("Q"), key("MOUSE1")]);
        assert_eq!(said(Look::Map), [key("ENTER"), key("BACKSPACE"), key("Q"), Some(Sign::Wheel { is_up: true })]);
        assert_eq!(said(Look::Driving), [key("SPACE"), key("BACKSPACE"), key("MOUSE1"), key("W")]);
        assert_eq!(said(Look::Flying), [key("ENTER"), key("D"), key("SPACE"), key("W")]);
        assert_eq!(named(&bindings, Look::OnFoot, Control::Button(button::UP)), key("UP"));
        assert_eq!(named(&bindings, Look::Driving, Control::Button(button::UP)), key("T"), "the arrow is the gas there");
        assert_eq!(named(&bindings, Look::OnFoot, Control::Button(button::LEFT_SHOULDER)), key("TAB"));
        assert!(Signs::of(&bindings, Look::Xbox).is_none());
    }

    #[test]
    fn the_mouse_is_named_where_it_looks() {
        let bindings = Bindings::default();
        for look in [Look::OnFoot, Look::Driving, Look::Menu] {
            for way in [Way::Up, Way::Down, Way::Left, Way::Right] {
                assert_eq!(named(&bindings, look, Control::RightStick(way)), Some(Sign::Mouse(way)));
            }
        }
        assert_eq!(named(&bindings, Look::Map, Control::RightStick(Way::Up)), None, "nothing does it there");
        assert_eq!(named(&bindings, Look::Driving, Control::LeftStick(Way::Left)), key("A"));
    }

    #[test]
    fn a_key_of_the_players_own_is_named_and_none_where_nothing_does_it() {
        let own = Bindings::of("[on_foot]\nenter_vehicle = [\"H\"]\nweapon_wheel = []").unwrap();
        assert_eq!(named(&own, Look::OnFoot, Control::Button(button::Y)), key("H"));
        // A digit opens the wheel only to take a weapon.
        assert_eq!(named(&own, Look::OnFoot, Control::Button(button::LEFT_SHOULDER)), None);
        // At the wheel H is the light.
        assert_eq!(named(&own, Look::Driving, Control::Button(button::Y)), None);
    }
}
