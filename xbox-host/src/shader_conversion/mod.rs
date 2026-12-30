//! From the game's pipeline description to what the layer makes Metal's pipeline of.
//!
//! The game asks for pipelines by the thousand and goes on at once. Each passes three steps:
//! its programs are translated (`stage`, on several threads), converted by Apple's converter
//! (one at a time in a process, so in several processes) and made by the layer. `line` says which
//! is next, `workshop` runs the steps, `known_keys` remembers over runs what was drawn with
//! and what `built_ahead` has built once: the finished code of all pipelines lies on the disk.
pub mod built_ahead;
pub mod converter;
pub mod description;
#[cfg(windows)]
pub mod edge;
pub mod kept_parts;
pub mod known_keys;
pub mod line;
pub mod made_directly;
pub mod memory_use;
pub mod numbers;
pub mod part;
pub mod pipelines;
pub mod profile;
pub mod stage;
pub mod toolchain_optimizer;
pub mod workshop;
