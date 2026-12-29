//! Draws of sga, read from the context where the game keeps them, with no other graphics API in
//! between.
//!
//! What a draw function is asked to draw is read from its call (`draw`); everything a draw
//! runs with is read whole from the context in `draw_state`, for a pass of the layer.
pub mod draw;
pub mod draw_state;
pub mod pass_boundary;
pub mod pipeline_key;
pub mod prepared_states;
pub mod record_signatures;
pub mod targets;
