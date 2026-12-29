//! From the lists the game submits to the one Metal queue: which list may be committed next, in
//! what order, and what the game is told once the GPU has run it. Pure: the queue itself is
//! native, the game's memory and fences are reached through [`order::GameState`].

pub mod list_parts;
pub mod lists_of_the_game;
pub mod lists_run;
pub mod order;
pub mod owed;
pub mod state_of_the_queues;
pub mod submitter;
pub mod value_wait;
