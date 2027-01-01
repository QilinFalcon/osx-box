//! The controller of the game's one player, as the public GameInput has it. `steering` makes it
//! of the `keys` as the `bindings` say and of the `mouse`, with `vehicles` for cars and planes;
//! `player` reads from the game what the player does, `camera` turns the game's own by the
//! mouse. `watching` brings them together with the Mac's controllers, `messages` is what the
//! game's window hears, `last_used` is what the prompts go by, `printed` what is written on the
//! player's keys, `history` keeps the readings, and `edge` is the game's side of it. The
//! Mac's side is `controllers.rs` and `mouse.rs` in `native/src`.
pub mod bindings;
pub mod camera;
#[cfg(windows)]
pub mod edge;
pub mod history;
pub mod keys;
pub mod last_used;
#[cfg(windows)]
pub mod messages;
pub mod mouse;
pub mod places;
pub mod player;
pub mod printed;
#[cfg(windows)]
pub mod scripted;
pub mod steering;
pub mod vehicles;
#[cfg(windows)]
pub mod watching;
