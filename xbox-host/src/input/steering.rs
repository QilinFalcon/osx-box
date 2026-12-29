//! The keyboard and the mouse as a controller: what is pressed, what the mouse did, and the
//! bindings make the buttons and the sticks. The Mac's controllers join it: for the game all of
//! them are one, which is always there.
use super::bindings::Bindings;
use super::keys::{Key, LEFT_BUTTON, MIDDLE_BUTTON, Pressed, RIGHT_BUTTON};
use super::mouse::{Dragged, DragsTheMap, Moving, Pointing, Springing, length, stick_of_keys};
use super::player::{Doing, Player};
use super::vehicles::{Wheel, fly};
use host_native::Controller;
use std::collections::VecDeque;
use std::time::Duration;

/// The bits of `GameInputGamepadButtons`.
pub mod button {
    pub const MENU: u32 = 0x1;
    pub const VIEW: u32 = 0x2;
    pub const A: u32 = 0x4;
    pub const B: u32 = 0x8;
    pub const X: u32 = 0x10;
    pub const Y: u32 = 0x20;
    pub const UP: u32 = 0x40;
    pub const DOWN: u32 = 0x80;
    pub const LEFT: u32 = 0x100;
    pub const RIGHT: u32 = 0x200;
    pub const LEFT_SHOULDER: u32 = 0x400;
    pub const RIGHT_SHOULDER: u32 = 0x800;
    pub const LEFT_STICK: u32 = 0x1000;
    pub const RIGHT_STICK: u32 = 0x2000;
}

/// The left stick of one who walks slowly.
const SLOWLY: f32 = 0.4;
/// Longer than a frame of the game, which looks once in each.
const A_TAP: Duration = Duration::from_millis(50);
const A_CLICK: Duration = Duration::from_millis(120);
/// The game's wheel of weapons opens, takes the direction, and chooses when the button is let
/// go, for which the stick must still stand.
const UNTIL_THE_WHEEL_IS_OPEN: Duration = Duration::from_millis(200);
const POINTS_AT_A_WEAPON: Duration = Duration::from_millis(300);
const UNTIL_IT_IS_CHOSEN: Duration = Duration::from_millis(80);
/// Steps of the mouse's wheel that wait for their turn; more would go on after the hand rests.
const MOST_WAITING: usize = 8;
/// What a step of the mouse's wheel brings the view nearer, and the nearest.
const NEARER: f32 = 1.25;
const NEAREST: f32 = 4.0;

/// For the keys that change the mouse's sensitivity, as in WinMac.
const A_STEP_FASTER: f32 = 1.15;
const SLOWEST: f32 = 0.05;
const FASTEST: f32 = 10.0;

/// A piece of something that is done in the player's place.
#[derive(Clone, Copy, Debug, Default)]
struct Done {
    lasts: Duration,
    buttons: u32,
    triggers: [f32; 2],
    right_stick: [f32; 2],
}

#[derive(Debug, Default)]
pub struct Steering {
    bindings: Bindings,
    pressed: Pressed,
    player: Player,
    /// Settled when the key goes down, so that the press that opens a menu does not close it.
    menu_goes_back: bool,
    moving: Moving,
    springing: Springing,
    wheel: Wheel,
    zoom: f32,
    /// Each for as long as its key is held.
    drags_left_stick: Option<Dragged>,
    drags_right_stick: Option<Dragged>,
    drags_the_map: Option<DragsTheMap>,
    points_at_a_weapon: Option<Pointing>,
    spins: Option<Dragged>,
    to_do: VecDeque<Done>,
}

/// What `held` keeps goes with the key.
fn while_held<What: Default>(is_held: bool, held: &mut Option<What>) -> Option<&mut What> {
    if is_held { Some(held.get_or_insert_default()) } else { held.take().and(None) }
}

fn further(one: [f32; 2], other: [f32; 2]) -> [f32; 2] {
    if length(other) > length(one) { other } else { one }
}

/// The buttons whose keys are pressed.
pub fn buttons<'a>(all: impl IntoIterator<Item = (&'a Vec<Key>, u32)>, is_pressed: impl Fn(&[Key]) -> bool) -> u32 {
    all.into_iter().filter(|(keys, _)| is_pressed(keys)).fold(0, |all, (_, button)| all | button)
}

impl Steering {
    pub fn with(bindings: Bindings) -> Self {
        Self { bindings, ..Default::default() }
    }

    pub fn bindings(&self) -> &Bindings {
        &self.bindings
    }

    pub fn press(&mut self, key: Key) {
        if !self.pressed.press(key) {
            return;
        }
        let keys = &self.bindings.on_foot;
        let faster = i32::from(keys.mouse_faster.contains(&key)) - i32::from(keys.mouse_slower.contains(&key));
        if faster != 0 {
            let sensitivity = &mut self.bindings.mouse.sensitivity;
            *sensitivity = (*sensitivity * A_STEP_FASTER.powi(faster)).clamp(SLOWEST, FASTEST);
        }
        let keys = &self.bindings.on_foot;
        if keys.menu.contains(&key) {
            self.menu_goes_back = self.player.is_in_a_menu || self.player.does == Doing::LooksAtTheMap;
        }
        if self.menu_or_map() || !self.to_do.is_empty() {
            return;
        }
        let Some(weapon) = keys.weapons().iter().position(|keys| keys.contains(&key)) else { return };
        let (across, up) = (weapon as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
        let buttons = button::LEFT_SHOULDER;
        let right_stick = [across, up];
        self.to_do.extend([
            Done { lasts: UNTIL_THE_WHEEL_IS_OPEN, buttons, ..Done::default() },
            Done { lasts: POINTS_AT_A_WEAPON, buttons, right_stick, ..Done::default() },
            Done { lasts: UNTIL_IT_IS_CHOSEN, right_stick, ..Done::default() },
        ]);
    }

    pub fn release(&mut self, key: Key) {
        self.pressed.release(key);
    }

    pub fn is_pressed(&self, key: Key) -> bool {
        self.pressed.has(key)
    }

    /// Nothing is held any more: another window has the keyboard, and hears of the releases.
    pub fn let_go(&mut self) {
        *self = Self { player: self.player, ..Self::with(std::mem::take(&mut self.bindings)) };
    }

    fn menu_or_map(&self) -> bool {
        self.player.is_in_a_menu || self.player.does == Doing::LooksAtTheMap
    }

    fn zooms(&self) -> bool {
        let keys = &self.bindings.on_foot;
        let aims = self.pressed.any(&keys.aim) && !self.pressed.any(&keys.weapon_wheel);
        self.bindings.mouse.wheel_zooms && aims && self.player.does == Doing::OnFoot && !self.player.is_in_a_menu
    }

    /// How much nearer the view is, 1 for not at all.
    pub fn zoom(&self) -> f32 {
        if self.zooms() { self.zoom.max(1.0) } else { 1.0 }
    }

    /// One step of the mouse's wheel: the weapon before or after, or nearer and farther.
    pub fn turn_wheel(&mut self, is_up: bool) {
        let is_up = is_up != self.bindings.mouse.invert_wheel;
        if self.zooms() {
            self.zoom = (self.zoom() * if is_up { NEARER } else { 1.0 / NEARER }).clamp(1.0, NEAREST);
            return;
        }
        if self.to_do.len() >= MOST_WAITING {
            return;
        }
        let step = match (self.player.does, is_up) {
            (Doing::LooksAtTheMap, true) => Done { triggers: [0.0, 1.0], ..Done::default() },
            (Doing::LooksAtTheMap, false) => Done { triggers: [1.0, 0.0], ..Done::default() },
            (_, true) => Done { buttons: button::LEFT, ..Done::default() },
            (_, false) => Done { buttons: button::RIGHT, ..Done::default() },
        };
        self.to_do.extend([step, Done::default()].map(|done| Done { lasts: A_TAP, ..done }));
    }

    /// Time goes on, the mouse has moved by so many points in it, and `player` is what the
    /// player does now. Answered is what turns the camera itself, if it `listens`.
    pub fn step(&mut self, moved: [f32; 2], since: Duration, player: Player, listens: bool) -> [f32; 2] {
        self.player = player;
        self.zoom = self.zoom();
        let (keys, pressed, mouse) = (&self.bindings.on_foot, &self.pressed, &self.bindings.mouse);
        let is_on_the_map = player.does == Doing::LooksAtTheMap;

        let was_clicked = self.drags_the_map.as_ref().is_some_and(DragsTheMap::was_a_click);
        match while_held(is_on_the_map && pressed.has(LEFT_BUTTON), &mut self.drags_the_map) {
            Some(map) => map.step(moved, mouse.map_drag_speed, since),
            None if was_clicked && is_on_the_map => self.to_do.push_back(Done { lasts: A_CLICK, buttons: button::A, ..Done::default() }),
            None => {}
        }
        let drags_left = while_held(!is_on_the_map && pressed.any(&keys.drag_left_stick), &mut self.drags_left_stick);
        let drags_right = while_held(!is_on_the_map && pressed.any(&keys.drag_right_stick), &mut self.drags_right_stick);
        let points = while_held(!is_on_the_map && pressed.any(&keys.weapon_wheel), &mut self.points_at_a_weapon);
        let spins = while_held(!is_on_the_map && pressed.any(&keys.spin), &mut self.spins);
        let is_free = !is_on_the_map && drags_left.is_none() && drags_right.is_none() && points.is_none() && spins.is_none();
        drags_left.into_iter().chain(drags_right).chain(spins).for_each(|stick| stick.step(moved));
        points.into_iter().for_each(|stick| stick.step(moved));

        let is_a_stick = pressed.any(&keys.mouse_is_a_stick);
        let flies = is_free && player.does == Doing::Flying && !is_a_stick;
        self.springing.step(if flies { moved } else { [0.0; 2] }, since);
        self.wheel.step(&self.bindings.driving, pressed, since);

        let sensitivity = if pressed.any(&keys.aim) { mouse.sensitivity * mouse.sensitivity_while_aiming } else { mouse.sensitivity };
        let turned = if is_free && !flies { moved.map(|points| points * sensitivity / self.zoom) } else { [0.0; 2] };
        let turned = [turned[0], if mouse.invert_y { -turned[1] } else { turned[1] }];
        let turns_the_camera = listens && !is_a_stick;
        self.moving.step(if turns_the_camera { [0.0; 2] } else { turned }, since);

        let mut left = since;
        while let Some(done) = self.to_do.front_mut() {
            if done.lasts > left {
                done.lasts -= left;
                break;
            }
            left -= done.lasts;
            self.to_do.pop_front();
        }
        if turns_the_camera { turned } else { [0.0; 2] }
    }

    /// The keys as on foot, which are also those of the menus.
    fn on_foot(&self, pressed: &Pressed) -> Controller {
        let keys = &self.bindings.on_foot;
        let all = [
            (&keys.confirm, button::A),
            (&keys.sprint, button::A),
            (&keys.cancel, button::B),
            (&keys.reload, if self.menu_or_map() { 0 } else { button::B }),
            (&keys.jump, button::X),
            (&keys.melee, button::X),
            (&keys.shoot, if self.player.is_unarmed { button::X } else { 0 }),
            (&keys.enter_vehicle, button::Y),
            (&keys.interact, button::RIGHT),
            (&keys.weapon_wheel, button::LEFT_SHOULDER),
            (&keys.cover, button::RIGHT_SHOULDER),
            (&keys.crouch, button::LEFT_STICK),
            (&keys.look_behind, button::RIGHT_STICK),
            (&keys.focus, button::LEFT_STICK | button::RIGHT_STICK),
            (&keys.view, button::VIEW),
            (&keys.menu, if self.menu_goes_back { button::B } else { button::MENU }),
            (&keys.pause, button::MENU),
            (&keys.up, button::UP),
            (&keys.down, button::DOWN),
            (&keys.dpad_left, button::LEFT),
            (&keys.dpad_right, button::RIGHT),
        ];
        let far = if pressed.any(&keys.walk_slowly) { SLOWLY } else { 1.0 };
        let moves = stick_of_keys(pressed.along(&keys.left, &keys.right), pressed.along(&keys.back, &keys.forward));
        Controller {
            name: 0,
            buttons: buttons(all, |keys| pressed.any(keys)),
            triggers: [f32::from(pressed.any(&keys.aim)), f32::from(pressed.any(&keys.shoot))],
            left_stick: moves.map(|part| part * far),
            right_stick: stick_of_keys(pressed.along(&keys.look_left, &keys.look_right), pressed.along(&keys.look_down, &keys.look_up)),
        }
    }

    fn on_the_map(&self) -> Controller {
        let on_foot = self.on_foot(&self.pressed.those(|key| !key.is_of_the_mouse()));
        let of_the_mouse = [(RIGHT_BUTTON, button::A), (MIDDLE_BUTTON, button::X)];
        let of_the_mouse = of_the_mouse.into_iter().filter(|(key, _)| self.pressed.has(*key)).fold(0, |all, (_, button)| all | button);
        let dragged = self.drags_the_map.as_ref().map_or([0.0; 2], DragsTheMap::stick);
        Controller {
            buttons: on_foot.buttons | of_the_mouse,
            triggers: [0.0; 2],
            left_stick: further(on_foot.left_stick, dragged),
            right_stick: [0.0; 2],
            ..on_foot
        }
    }

    pub fn controller(&self) -> Controller {
        let Bindings { on_foot: keys, driving, flying, .. } = &self.bindings;
        let without = |taken: Vec<Key>| self.on_foot(&self.pressed.those(|key| !taken.contains(&key)));
        let chooses_a_weapon = self.pressed.any(&keys.weapon_wheel);
        let steered = match self.player.does {
            Doing::LooksAtTheMap => self.on_the_map(),
            Doing::Driving if !chooses_a_weapon => self.wheel.drive(driving, &self.pressed, without(driving.keys().collect())),
            Doing::Flying if !chooses_a_weapon => fly(flying, &self.pressed, &self.springing, without(flying.keys().collect())),
            _ => self.on_foot(&self.pressed),
        };
        let dragged = |stick: &Option<Dragged>| stick.as_ref().map_or([0.0; 2], Dragged::stick);
        let pointed = self.points_at_a_weapon.as_ref().map_or([0.0; 2], Pointing::stick);
        let done = self.to_do.front().copied().unwrap_or_default();
        let spun = dragged(&self.spins);
        // On foot it would only turn the camera: a lock there asks for the right stick alone.
        let pushes_together = self.player.does == Doing::Driving && self.spins.is_some() && spun == [0.0; 2];
        let right_sticks = [spun, self.moving.stick(), dragged(&self.drags_right_stick), pointed, done.right_stick];
        Controller {
            name: 0,
            buttons: steered.buttons | done.buttons,
            triggers: [0, 1].map(|side| steered.triggers[side].max(done.triggers[side])),
            left_stick: if pushes_together { [1.0, 0.0] } else { further(steered.left_stick, dragged(&self.drags_left_stick)) },
            right_stick: if pushes_together { [-1.0, 0.0] } else { right_sticks.into_iter().fold(steered.right_stick, further) },
        }
    }
}

/// Every button that is pressed anywhere, and each stick from where it is moved furthest.
pub fn together(controllers: &[Controller], keys: Controller) -> Controller {
    controllers.iter().fold(keys, |all, one| Controller {
        name: 0,
        buttons: all.buttons | one.buttons,
        triggers: [0, 1].map(|side| all.triggers[side].max(one.triggers[side])),
        left_stick: further(all.left_stick, one.left_stick),
        right_stick: further(all.right_stick, one.right_stick),
    })
}

#[cfg(test)]
mod tests {
    use super::super::keys::ESCAPE;
    use super::*;

    const LOOK: Duration = Duration::from_millis(4);

    fn holding(names: &[&str]) -> Steering {
        let mut steering = Steering::default();
        names.iter().for_each(|name| steering.press(Key::try_from((*name).to_owned()).unwrap()));
        steering
    }

    #[test]
    fn keys_are_a_controller_until_the_window_loses_them() {
        let mut steering = holding(&["ENTER", "SHIFT", "N", "MOUSE1", "W", "D"]);
        let seen = steering.controller();
        assert_eq!((seen.buttons, seen.triggers), (button::A | button::LEFT_STICK | button::RIGHT_STICK, [0.0, 1.0]));
        assert!((length(seen.left_stick) - 1.0).abs() < 1e-6 && seen.left_stick[0] > 0.0 && seen.left_stick[1] > 0.0);
        steering.press(Key(b'G'.into()));
        assert!((length(steering.controller().left_stick) - 0.4).abs() < 1e-6);
        steering.let_go();
        assert_eq!(steering.controller(), Controller::default());
    }

    #[test]
    fn the_mouse_gets_faster_by_a_key_and_the_wheel_turns_the_other_way() {
        let bindings = Bindings::of("[mouse]\ninvert_wheel = true\nsensitivity = 2.0").unwrap();
        let mut steering = Steering::with(bindings);
        let turned = |steering: &mut Steering| steering.step([10.0, 0.0], LOOK, Player::default(), true)[0];
        for (name, turns) in [("]", 23.0), ("[", 20.0)] {
            let key = Key::try_from(name.to_owned()).unwrap();
            // Windows says again and again that a key is held.
            (0..5).for_each(|_| steering.press(key));
            steering.release(key);
            assert!((turned(&mut steering) - turns).abs() < 1e-3, "{name}");
        }
        steering.let_go();
        assert!((turned(&mut steering) - 20.0).abs() < 1e-3);
        steering.turn_wheel(true);
        assert_eq!(steering.controller().buttons, button::RIGHT);
    }

    #[test]
    fn a_controller_and_the_keys_steer_together() {
        let held = Controller { name: 7, buttons: button::A, triggers: [0.5, 0.0], left_stick: [0.1, 0.0], right_stick: [0.0, -0.4] };
        let seen = together(&[held, Controller::default()], holding(&["DOWN", "A"]).controller());
        let buttons = button::A | button::DOWN;
        assert_eq!(seen, Controller { name: 0, buttons, triggers: [0.5, 0.0], left_stick: [-1.0, 0.0], right_stick: [0.0, -0.4] });
    }

    #[test]
    fn the_mouse_looks_or_drags_or_points_but_does_one_of_them() {
        let after = |names: &[&str]| {
            let mut steering = holding(names);
            (0..20).for_each(|_| _ = steering.step([4.0, 0.0], LOOK, Player::default(), false));
            let seen = steering.controller();
            (seen.left_stick[0], seen.right_stick[0])
        };
        let (left, right) = after(&[]);
        assert!(left == 0.0 && right > 0.99);
        let (left, right) = after(&["MOUSE4"]);
        assert!((left - (0.16 + 0.84 * 0.2)).abs() < 1e-5 && right == 0.0);
        assert_eq!(after(&["TAB"]), (0.0, 1.0));
    }

    #[test]
    fn a_digit_opens_the_wheel_points_and_lets_go() {
        let mut steering = holding(&["3"]);
        let mut seen = Vec::new();
        for _ in 0..200 {
            steering.press(Key(b'3'.into()));
            steering.step([0.0; 2], LOOK, Player::default(), false);
            let now = steering.controller();
            let now = (now.buttons, now.right_stick.map(|part| part.round() as i32));
            if seen.last() != Some(&now) {
                seen.push(now);
            }
        }
        assert_eq!(seen, [(button::LEFT_SHOULDER, [0, 0]), (button::LEFT_SHOULDER, [1, 0]), (0, [1, 0]), (0, [0, 0])]);
    }

    #[test]
    fn each_step_of_the_wheel_is_a_press_of_its_own() {
        let mut steering = Steering::default();
        steering.turn_wheel(true);
        steering.turn_wheel(false);
        let seen: Vec<u32> = (0..5)
            .map(|_| {
                let buttons = steering.controller().buttons;
                steering.step([0.0; 2], A_TAP, Player::default(), false);
                buttons
            })
            .collect();
        assert_eq!(seen, [button::LEFT, 0, button::RIGHT, 0, 0]);
    }

    fn doing(names: &[&str], does: Doing) -> Steering {
        let mut steering = Steering::default();
        let player = Player { does, ..Player::default() };
        steering.step([0.0; 2], LOOK, player, false);
        names.iter().for_each(|name| steering.press(Key::try_from((*name).to_owned()).unwrap()));
        (0..50).for_each(|_| _ = steering.step([0.0; 2], LOOK, player, false));
        steering
    }

    #[test]
    fn a_key_the_wheel_takes_does_not_do_what_it_does_on_foot() {
        let seen = doing(&["W", "A", "SPACE", "G", "MOUSE1", "SHIFT", "F"], Doing::Driving).controller();
        assert_eq!(seen.buttons, button::A | button::LEFT_STICK | button::RIGHT_SHOULDER | button::Y);
        assert_eq!((seen.triggers, seen.left_stick), ([0.0, 1.0], [-1.0, 1.0]));
        let seen = doing(&["W", "D", "I", "SPACE"], Doing::Flying).controller();
        assert_eq!(seen.buttons, button::B | button::RIGHT_SHOULDER);
        assert_eq!((seen.triggers, seen.left_stick, seen.right_stick), ([0.0, 1.0], [0.0, 1.0], [0.0; 2]));
        let seen = doing(&["TAB", "W"], Doing::Driving).controller();
        assert_eq!((seen.buttons, seen.triggers, seen.left_stick), (button::LEFT_SHOULDER, [0.0; 2], [0.0, 1.0]));
    }

    #[test]
    fn a_car_is_started_without_its_key_and_broken_into_with_the_mouse() {
        let mut steering = doing(&["V", "W"], Doing::Driving);
        let seen = steering.controller();
        assert_eq!((seen.left_stick, seen.right_stick, seen.triggers), ([1.0, 0.0], [-1.0, 0.0], [0.0, 1.0]));
        steering.step([0.0, -400.0], LOOK, Player { does: Doing::Driving, ..Player::default() }, true);
        let seen = steering.controller();
        assert!(seen.left_stick == [0.0; 2] && seen.right_stick[1] > 0.99);
    }

    #[test]
    fn on_foot_a_lock_is_felt_for_with_the_mouse_and_the_key_alone_moves_nothing() {
        for key in ["V", "R"] {
            let mut steering = holding(&[key]);
            let seen = steering.controller();
            assert_eq!((seen.left_stick, seen.right_stick), ([0.0; 2], [0.0; 2]), "{key}");
            steering.step([400.0, 0.0], LOOK, Player::default(), true);
            let seen = steering.controller();
            assert!(seen.left_stick == [0.0; 2] && seen.right_stick[0] > 0.99, "{key}");
        }
    }

    #[test]
    fn escape_goes_back_only_where_it_went_down_in_a_menu() {
        let mut steering = holding(&["ESC"]);
        let in_a_menu = Player { is_in_a_menu: true, ..Player::default() };
        steering.step([0.0; 2], LOOK, in_a_menu, false);
        assert_eq!(steering.controller().buttons, button::MENU);
        steering.release(ESCAPE);
        steering.press(ESCAPE);
        steering.press(Key(b'C'.into()));
        steering.step([0.0; 2], LOOK, Player::default(), false);
        assert_eq!(steering.controller().buttons, button::B);
        assert_eq!(doing(&["ESC"], Doing::LooksAtTheMap).controller().buttons, button::B);
    }

    #[test]
    fn a_click_on_the_map_confirms_and_a_drag_does_not() {
        let on_the_map = Player { does: Doing::LooksAtTheMap, ..Player::default() };
        let after = |moved: f32| {
            let mut steering = doing(&[], Doing::LooksAtTheMap);
            steering.press(LEFT_BUTTON);
            (0..10).for_each(|_| _ = steering.step([moved, 0.0], LOOK, on_the_map, true));
            let held = steering.controller();
            steering.release(LEFT_BUTTON);
            steering.step([0.0; 2], LOOK, on_the_map, true);
            (held.buttons, held.left_stick, steering.controller().buttons)
        };
        assert_eq!(after(0.0), (0, [0.0; 2], button::A));
        assert_eq!(after(4.0), (0, [-1.0, 0.0], 0));
    }

    #[test]
    fn the_mouse_turns_the_camera_that_listens_and_the_wheel_brings_it_nearer() {
        let mut steering = holding(&["MOUSE2"]);
        assert_eq!(steering.step([4.0, 2.0], LOOK, Player::default(), true), [4.0, 2.0]);
        assert_eq!(steering.controller().right_stick, [0.0; 2]);
        (0..20).for_each(|_| steering.turn_wheel(true));
        assert_eq!((steering.zoom(), steering.controller().buttons), (4.0, 0));
        assert_eq!(steering.step([4.0, 0.0], LOOK, Player::default(), true), [1.0, 0.0]);
        steering.release(RIGHT_BUTTON);
        steering.step([0.0; 2], LOOK, Player::default(), true);
        assert_eq!(steering.zoom(), 1.0);
        steering.press(Key(0x12));
        assert_eq!(steering.step([4.0, 0.0], LOOK, Player::default(), true), [0.0; 2]);
        assert!(steering.controller().right_stick[0] > 0.16);
    }
}
