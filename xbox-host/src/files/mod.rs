//! The game's reads: DirectStorage as the console has it. Three parts that do not know each
//! other: `order` says when the game may be told, `reader` reads and hands out the work,
//! `unpacking` turns a packed piece into its bytes.
#[cfg(windows)]
pub mod direct;
#[cfg(windows)]
pub mod edge;
pub mod game_file;
pub mod order;
pub mod reader;
pub mod request;
pub mod unpacking;
