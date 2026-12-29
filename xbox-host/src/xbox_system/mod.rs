//! The console's game runtime: the module `xgameruntime`, which the game opens itself and asks
//! for interfaces by their names.
//!
//! The interfaces are not public, but each of their methods is a function of Microsoft's
//! public headers, in the headers' order. A method the game calls and the host does not do is
//! in its table under that function's name; any other is refused without a name.
pub(crate) mod answers;
pub mod codes;
mod door;
mod identity;
mod network;
mod packages;
mod saves;
mod screen;
mod store;
mod system;
pub mod tasks;
mod users;
