//! Compute work of sga, read from the context where the game keeps it, with no other graphics
//! API in between.
//!
//! Read so far: which pipeline a dispatch will run and with which counts
//! (`dispatch`), and what is bound for the program: tables, root buffers, constants
//! (`bound_arguments`), and a table's layout and records (`tables`). Each reading is checked live
//! against what the host saw arrive for the same call. A dispatch becomes the layer's as a command of a
//! pass (`crate::live::compute_pass`, `crate::pass::compute_run`).
pub mod dispatch;
