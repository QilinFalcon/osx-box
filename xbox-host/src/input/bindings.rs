//! Which keys do what: the defaults, and `controls.toml` in the run folder, which changes them.
//! A line there takes the place of all the keys an action has here; a name nobody knows is an
//! error, so a slip of the pen is not silent.
use super::keys::Key;
use super::player::{Doing, Player};
use serde::Deserialize;

macro_rules! actions {
    ($(#[$about:meta])* $name:ident { $($(#[$what:meta])* $action:ident: [$($key:literal),*],)* }) => {
        $(#[$about])*
        #[derive(Clone, Debug, Deserialize)]
        #[serde(default, deny_unknown_fields)]
        pub struct $name {
            $($(#[$what])* pub $action: Vec<Key>,)*
        }

        impl Default for $name {
            fn default() -> Self {
                let key = |name: &str| Key::try_from(name.to_owned()).expect("a default is a key");
                Self { $($action: vec![$(key($key)),*],)* }
            }
        }

        impl $name {
            /// All its keys.
            pub fn keys(&self) -> impl Iterator<Item = Key> {
                [$(&self.$action),*].into_iter().flatten().copied()
            }
        }
    };
}

actions!(
    /// On foot, and wherever the host does not know better. Where several keys do the same, the
    /// game's prompts name the first.
    OnFoot {
        forward: ["W"],
        back: ["S"],
        left: ["A"],
        right: ["D"],
        /// While it is held, the others above move slowly.
        walk_slowly: ["G"],
        look_up: ["I"],
        look_down: ["K"],
        look_left: ["J"],
        look_right: ["L"],
        shoot: ["MOUSE1"],
        aim: ["MOUSE2", "Z"],
        sprint: ["SPACE"],
        confirm: ["ENTER"],
        jump: ["B"],
        melee: [],
        crouch: ["SHIFT"],
        cancel: ["BACKSPACE"],
        reload: ["C", "CTRL"],
        enter_vehicle: ["F", "E"],
        interact: [],
        weapon_wheel: ["TAB"],
        cover: ["Q", "MOUSE3"],
        look_behind: ["N"],
        focus: ["X", "CAPSLOCK"],
        /// With the mouse it drags the right stick, and at the wheel it alone pushes the sticks to
        /// each other: a car is broken into, and started without its key.
        spin: ["V"],
        view: ["M"],
        menu: ["ESC"],
        pause: ["P"],
        up: ["UP", "T"],
        down: ["DOWN", "U"],
        dpad_left: ["LEFT", "O"],
        dpad_right: ["RIGHT", "Y"],
        /// While it is held, the mouse is a stick and does not turn the camera itself.
        mouse_is_a_stick: ["ALT"],
        /// While one of these is held, the mouse drags a stick, which stays where it is.
        drag_left_stick: ["MOUSE4"],
        drag_right_stick: ["R", "MOUSE5"],
        /// Each press makes the mouse a step slower or faster, until the run ends.
        mouse_slower: ["["],
        mouse_faster: ["]"],
        weapon_1: ["1"],
        weapon_2: ["2"],
        weapon_3: ["3"],
        weapon_4: ["4"],
        weapon_5: ["5"],
        weapon_6: ["6"],
        weapon_7: ["7"],
        weapon_8: ["8"],
    }
);

actions!(
    /// At the wheel of a car, a boat or a bike, unless the wheel of weapons is open. These keys
    /// do not do what they do on foot.
    Driving {
        gas: ["W", "UP"],
        brake: ["S", "DOWN"],
        left: ["A", "LEFT"],
        right: ["D", "RIGHT"],
        lean_forward: ["SHIFT"],
        lean_back: ["CTRL"],
        shoot: ["MOUSE1"],
        handbrake: ["SPACE"],
        horn: ["G"],
        radio_wheel: ["Z", "Q"],
        headlights: ["H"],
    }
);

actions!(
    /// In a plane or a helicopter, where the mouse is a stick that springs back as well.
    Flying {
        throttle_up: ["W", "MOUSE1", "NUMADD"],
        throttle_down: ["S", "MOUSE2", "NUMSUBTRACT"],
        yaw_left: ["A", "NUM7"],
        yaw_right: ["D", "NUM9"],
        nose_down: ["NUM8", "I"],
        nose_up: ["NUM5", "K"],
        roll_left: ["NUM4", "J"],
        roll_right: ["NUM6", "L"],
        fire: ["SPACE", "NUM0"],
        gear: ["G"],
    }
);

impl OnFoot {
    /// In the order of the wheel, clockwise from the top.
    pub fn weapons(&self) -> [&[Key]; 8] {
        [&self.weapon_1, &self.weapon_2, &self.weapon_3, &self.weapon_4, &self.weapon_5, &self.weapon_6, &self.weapon_7, &self.weapon_8]
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mouse {
    pub sensitivity: f32,
    pub sensitivity_while_aiming: f32,
    pub invert_y: bool,
    pub map_drag_speed: f32,
    /// While aiming on foot the wheel brings the view nearer, and does not change the weapon.
    pub wheel_zooms: bool,
    /// The wheel does the opposite, wherever it does something.
    pub invert_wheel: bool,
}

impl Default for Mouse {
    fn default() -> Self {
        Self {
            sensitivity: 1.0,
            sensitivity_while_aiming: 1.0,
            invert_y: false,
            map_drag_speed: 1.0,
            wheel_zooms: true,
            invert_wheel: false,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Bindings {
    pub mouse: Mouse,
    pub on_foot: OnFoot,
    pub driving: Driving,
    pub flying: Flying,
}

impl Bindings {
    pub fn of(text: &str) -> Result<Self, String> {
        toml::from_str(text).map_err(|why| why.to_string())
    }

    /// The keys a prompt may name, those of what the player does before the others. A weapon's
    /// is not among them: it does several things after each other.
    pub fn in_order(&self, player: Player) -> Vec<Key> {
        let first: Vec<Key> = match player.does {
            _ if player.is_in_a_menu => self.on_foot.confirm.clone(),
            Doing::LooksAtTheMap => self.on_foot.confirm.clone(),
            Doing::Driving => self.driving.keys().collect(),
            Doing::Flying => self.flying.keys().collect(),
            Doing::OnFoot => Vec::new(),
        };
        let weapons = self.on_foot.weapons().concat();
        first.into_iter().chain(self.on_foot.keys().filter(|key| !weapons.contains(key))).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_takes_the_place_of_the_defaults_and_a_slip_is_an_error() {
        let read = Bindings::of("[mouse]\nsensitivity = 2.5\n[on_foot]\njump = [\"b\", \"F5\", \"num7\"]\nreload = []").unwrap();
        assert_eq!(read.on_foot.jump, [Key(0x42), Key(0x74), Key(0x67)]);
        assert!(read.on_foot.reload.is_empty() && read.on_foot.aim.len() == 2 && read.mouse.sensitivity == 2.5);
        for wrong in ["[on_foot]\njmup = [\"B\"]", "[on_foot]\njump = [\"F25\"]", "[on_foot]\njump = [\"MOUSE9\"]"] {
            assert!(Bindings::of(wrong).is_err(), "{wrong}");
        }
    }
}
