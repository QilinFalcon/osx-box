//! The game's prompts name the player's keys, and the Xbox's buttons while a controller is
//! used. The game shows a prompt as a picture of one movie; that movie is `redraw`n when it is
//! loaded, with a picture for each `look`, and its pictures follow the look while they are
//! shown. `signs` says which key does what, `drawing` draws it with `letters` and
//! `mouse_picture`; `icons` knows the game's movie, `live` makes the pictures that follow, and
//! `movie`, `shape` and `script` are the format. Where the game asks is `start/prompts.rs`.
//! Rewritten from WinMac's prompts.
pub mod drawing;
pub mod icons;
pub mod letters;
pub mod live;
pub mod look;
pub mod mouse_picture;
pub mod movie;
pub mod outline;
pub mod script;
pub mod shape;
pub mod signs;
