//! Turns what sga means into what Metal needs. Pure rules: no Metal calls, no game image, and
//! no value of any other graphics API.

pub mod depth_view_entries;
pub mod fixed_state;
pub mod not_expressed;
pub mod pipeline_state;
pub mod primitives;
pub mod record_bounds;
pub mod rectangles;
pub mod samplers;
pub mod stage_barriers;
pub mod stages_that_complete_rectangles;
pub mod state_uses;
pub mod streamed_formats;
pub mod target_actions;
pub mod target_formats;
pub mod target_textures;
pub mod target_views;
pub mod upscale;
pub mod vertex_formats;
pub mod view_entries;
pub mod viewport_scissor;
pub mod views_for_programs;
pub mod written_depth_planes;
