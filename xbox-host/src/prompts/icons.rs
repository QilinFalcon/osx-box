//! The game's movie of prompt pictures. Each picture is a class whose name ends in a number,
//! and each number stands for controls of the controller. The movie is known by that, and
//! nothing of it is kept here.
use super::drawing::{picture, picture_of_a_key};
use super::letters::Letters;
use super::live;
use super::look::Look;
use super::movie::{Copy, Movie};
use super::script::{ANCESTORS_OF_AN_ASSET, Script};
use super::signs::{Control, Signs, Way};
use crate::input::keys::Key;
use crate::input::steering::button::*;
use std::collections::{BTreeMap, HashMap};

const CROSS: &[Control] = &[Control::Button(UP), Control::Button(DOWN), Control::Button(LEFT), Control::Button(RIGHT)];
const LEFT_WAYS: &[Control] =
    &[Control::LeftStick(Way::Up), Control::LeftStick(Way::Down), Control::LeftStick(Way::Left), Control::LeftStick(Way::Right)];
const RIGHT_WAYS: &[Control] =
    &[Control::RightStick(Way::Up), Control::RightStick(Way::Down), Control::RightStick(Way::Left), Control::RightStick(Way::Right)];

pub const PICTURED: [(u32, &[Control]); 38] = [
    (4, &[Control::Button(UP)]),
    (5, &[Control::Button(DOWN)]),
    (6, &[Control::Button(LEFT)]),
    (7, &[Control::Button(RIGHT)]),
    (8, CROSS),
    (9, CROSS),
    (10, &[Control::Button(UP), Control::Button(DOWN)]),
    (11, &[Control::Button(LEFT), Control::Button(RIGHT)]),
    (12, &[Control::LeftStick(Way::Up)]),
    (13, &[Control::LeftStick(Way::Down)]),
    (14, &[Control::LeftStick(Way::Left)]),
    (15, &[Control::LeftStick(Way::Right)]),
    (16, &[Control::Button(LEFT_STICK)]),
    (17, LEFT_WAYS),
    (18, &[Control::LeftStick(Way::Up), Control::LeftStick(Way::Down)]),
    (19, &[Control::LeftStick(Way::Left), Control::LeftStick(Way::Right)]),
    (20, LEFT_WAYS),
    (21, &[Control::RightStick(Way::Up)]),
    (22, &[Control::RightStick(Way::Down)]),
    (23, &[Control::RightStick(Way::Left)]),
    (24, &[Control::RightStick(Way::Right)]),
    (25, &[Control::Button(RIGHT_STICK)]),
    (26, RIGHT_WAYS),
    (27, &[Control::RightStick(Way::Up), Control::RightStick(Way::Down)]),
    (28, &[Control::RightStick(Way::Left), Control::RightStick(Way::Right)]),
    (29, RIGHT_WAYS),
    (30, &[Control::Button(A)]),
    (31, &[Control::Button(B)]),
    (32, &[Control::Button(X)]),
    (33, &[Control::Button(Y)]),
    (34, &[Control::Button(LEFT_SHOULDER)]),
    (35, &[Control::LeftTrigger]),
    (36, &[Control::Button(RIGHT_SHOULDER)]),
    (37, &[Control::RightTrigger]),
    (38, &[Control::Button(MENU)]),
    (39, &[Control::Button(VIEW)]),
    (58, LEFT_WAYS),
    (59, RIGHT_WAYS),
];

/// What a car that is started without its key asks for: both sticks pushed to each other, as
/// two gauges and an arrow in each. One key does all of it (`OnFoot::spin`). WinMac's numbers.
const OF_BOTH_STICKS_TOGETHER: [u32; 4] = [15, 17, 23, 26];
/// On foot this gauge comes alone: the lock of a car or a safe, felt for with the right stick.
const OF_A_LOCK: u32 = 26;

/// The game asks for its pictures by this and the number, so the movie that has them is known.
const OF_THE_GAME: &str = "platform_xbsx.input_icons.Main_Button_";

/// The class of a picture in this look. The Xbox's is a copy too, as the name of the game's own
/// goes to the live picture.
fn class_in(look: Look, number: u32) -> Vec<u8> {
    let platform = match look {
        Look::Xbox => "platform_xbox",
        Look::OnFoot => "platform_foot",
        Look::Driving => "platform_cars",
        Look::Flying => "platform_wing",
        Look::Menu => "platform_menu",
        Look::Map => "platform_maps",
    };
    format!("{}{number}", OF_THE_GAME.replace("platform_xbsx", platform)).into_bytes()
}

/// The number of a picture, from the class the game asks for.
fn number_in(class: &[u8]) -> Option<u32> {
    let number = std::str::from_utf8(class.strip_prefix(OF_THE_GAME.as_bytes())?).ok()?;
    number.parse().ok().filter(|number| PICTURED.iter().any(|(known, _)| known == number))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Refused {
    #[error("it is another movie")]
    AnotherMovie,
    #[error("it holds something that cannot be read")]
    CannotBeRead,
    #[error("none of its pictures can be drawn anew")]
    NothingDrawn,
}

/// What the prompts are drawn with.
pub struct Drawer {
    signs: Vec<(Look, Signs)>,
    moves_both_sticks: Option<Key>,
    drags_the_right_stick: Option<Key>,
    letters: Letters,
}

impl Drawer {
    pub fn with(bindings: &crate::input::bindings::Bindings, letters: Letters) -> Self {
        Self {
            signs: Look::ALL.into_iter().filter_map(|look| Some((look, Signs::of(bindings, look)?))).collect(),
            moves_both_sticks: bindings.on_foot.spin.first().copied(),
            drags_the_right_stick: bindings.on_foot.drag_right_stick.first().copied(),
            letters,
        }
    }

    /// The movie with a live picture for each of its own that can be drawn anew. Where a look
    /// has no key for a picture it shows the Xbox's.
    pub fn redraw(&self, bytes: &[u8]) -> Result<Vec<u8>, Refused> {
        let movie = Movie::read(bytes).ok_or(Refused::AnotherMovie)?;
        let mut sprites = BTreeMap::new();
        for (sprite, class) in movie.classes().ok_or(Refused::AnotherMovie)? {
            if let Some(number) = number_in(class) {
                sprites.entry(number).or_insert(sprite);
            }
        }
        if sprites.is_empty() {
            return Err(Refused::AnotherMovie);
        }
        let uses = movie.uses().ok_or(Refused::CannotBeRead)?;
        let mut copies = Vec::new();
        let mut script = Script::default();
        let live = live::define(&mut script);
        let mut replaced = Vec::new();
        for (number, controls) in PICTURED {
            let Some(sprite) = sprites.get(&number).copied() else { continue };
            // A shape that is seen elsewhere too belongs to something else as well.
            let is_its_own = |shapes: &Vec<u16>| shapes.iter().all(|shape| uses.get(shape) == Some(&1));
            let Some(shapes) = movie.still_shapes(sprite).filter(is_its_own) else { continue };
            let drawn = |(look, signs): &(Look, Signs)| {
                let of_one_key = match look {
                    Look::Driving if OF_BOTH_STICKS_TOGETHER.contains(&number) => self.moves_both_sticks,
                    Look::OnFoot if number == OF_A_LOCK => self.drags_the_right_stick,
                    _ => None,
                };
                let layers = match of_one_key {
                    Some(key) => picture_of_a_key(key, &self.letters),
                    None => picture(controls, signs, &self.letters),
                };
                let bodies = layers?.in_shapes(shapes.len())?;
                Some((*look, shapes.iter().copied().zip(bodies).collect::<HashMap<_, _>>()))
            };
            let mut drawn: Vec<_> = self.signs.iter().filter_map(drawn).collect();
            if drawn.is_empty() {
                continue;
            }
            drawn.push((Look::Xbox, HashMap::new()));
            let classes = Look::ALL.map(|look| {
                let has_one = drawn.iter().any(|(known, _)| *known == look);
                class_in(if has_one { look } else { Look::Xbox }, number)
            });
            for (look, shapes) in drawn {
                let class = class_in(look, number);
                script.plain_class(&class, &ANCESTORS_OF_AN_ASSET);
                copies.push(Copy { sprite, class, shapes });
            }
            let of_the_game = format!("{OF_THE_GAME}{number}").into_bytes();
            live.picture(&mut script, &of_the_game, &classes);
            replaced.push((sprite, of_the_game));
        }
        if copies.is_empty() {
            return Err(Refused::NothingDrawn);
        }
        let replaced: Vec<(u16, &[u8])> = replaced.iter().map(|(sprite, class)| (*sprite, &class[..])).collect();
        movie.with(&copies, &script.written(), &replaced).ok_or(Refused::CannotBeRead)
    }
}

#[cfg(test)]
mod tests {
    use super::super::movie::by_hand::{movie, shown};
    use super::*;
    use crate::input::bindings::Bindings;

    /// Each picture with three shapes of its own.
    fn the_movie() -> Vec<(u16, Vec<u16>, String)> {
        let picture = |(number, _): &(u32, &[Control])| {
            let first = *number as u16 * 10;
            (first, vec![first + 1, first + 2, first + 3], format!("{OF_THE_GAME}{number}"))
        };
        PICTURED.iter().map(picture).collect()
    }

    fn redrawn(sprites: &[(u16, Vec<u16>, String)]) -> Result<Vec<u8>, Refused> {
        Drawer::with(&Bindings::default(), Letters::read().unwrap()).redraw(&movie(sprites))
    }

    #[test]
    fn each_look_has_its_pictures_beside_the_games_own() {
        let made = redrawn(&the_movie()).unwrap();
        let made = Movie::read(&made).unwrap();
        let own = |number: u16| [1, 2, 3].map(|shape| (number * 10 + shape).to_be_bytes().to_vec());
        assert!(shown(&made, b"platform_xbsx.input_icons.Main_Button_30").is_empty(), "the live picture fills it");
        assert_eq!(shown(&made, b"platform_xbox.input_icons.Main_Button_30"), own(30));
        let [on_foot, menu] = [Look::OnFoot, Look::Menu].map(|look| shown(&made, &class_in(look, 30)));
        assert_ne!(on_foot, menu, "A is another key in a menu");
        assert_ne!(on_foot, own(30));
        let classes: Vec<_> = made.classes().unwrap().into_iter().map(|(_, class)| class.to_vec()).collect();
        assert!(!classes.contains(&class_in(Look::Map, 21)), "nothing moves the right stick on the map");
        assert!(classes.contains(&class_in(Look::OnFoot, 21)));
    }

    #[test]
    fn a_car_started_without_its_key_asks_for_one_key() {
        let made = redrawn(&the_movie()).unwrap();
        let made = Movie::read(&made).unwrap();
        let seen = |look, number| shown(&made, &class_in(look, number));
        let gauges = OF_BOTH_STICKS_TOGETHER.map(|number| seen(Look::Driving, number));
        assert!(!gauges[0].is_empty() && gauges.iter().all(|gauge| *gauge == gauges[0]));
        // The same sticks in other pictures, and in a menu, are the keys that move them.
        assert_ne!(seen(Look::Driving, 20), gauges[0]);
        assert_ne!(seen(Look::Menu, 17), gauges[0]);
        // The lock of a car, felt for from outside.
        assert!(!seen(Look::OnFoot, 26).is_empty() && seen(Look::OnFoot, 26) != gauges[0]);
    }

    #[test]
    fn another_movie_is_left_alone() {
        let others: Vec<_> = the_movie().into_iter().map(|(sprite, shapes, _)| (sprite, shapes, format!("a.Button_{sprite}"))).collect();
        assert_eq!(redrawn(&others), Err(Refused::AnotherMovie));
    }

    #[test]
    fn a_picture_that_shares_a_shape_keeps_its_own() {
        let mut all = the_movie();
        all.iter_mut().find(|(sprite, ..)| *sprite == 310).unwrap().1 = vec![301, 312];
        // The shape is defined by both, so neither can be read.
        let made = redrawn(&all).unwrap();
        let made = Movie::read(&made).unwrap();
        let classes: Vec<_> = made.classes().unwrap().into_iter().map(|(_, class)| class.to_vec()).collect();
        assert!([30, 31].iter().all(|number| !classes.contains(&class_in(Look::OnFoot, *number))));
        assert!(classes.contains(&class_in(Look::OnFoot, 32)));
    }
}
