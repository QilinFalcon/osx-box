//! One Metal 4 list per pass, made from what sga has bound (`../GOAL.md`; README, "Design: one
//! list per pass").
//!
//! The types at the borders, which everything else is built against:
//!
//! - `bound`: what a state reader gives, in sga's terms. No Metal value, no D3D12 value.
//! - `graphics_layer_metal::list` and `graphics_layer_metal::render_pass`: what a list contains, in Metal's terms.
//! - `host`: what the host supplies, and nothing else of it is used for a pass of ours.
//!
//! Between `bound` and the list stands `crate::translation` (values) and a recorder per
//! context that keeps what its list has set already.
pub mod argument_bytes;
pub mod bound;
pub mod clear_pass;
pub mod compute_run;
pub mod copy_host;
pub mod counted_queries;
pub mod depth_stencil_states;
pub mod device;
pub mod games_memory_for_the_gpu;
pub mod host;
pub mod render_run;
