//! The layer inside the game's process: find the image, discover, install the planned seams.
//!
//! Every seam the layer installs is led to the layer's code (`routing`); what cannot be ends
//! the start.

pub mod answering;
pub mod clears_read;
pub mod compute_pass;
pub mod copies_between_addresses;
pub mod copy_function;
pub mod copy_pass;
pub mod dispatch_functions;
pub mod draw_functions;
mod games_context;
mod given_back_after_lists;
pub mod heap_of_views;
mod inputs_of_a_piece;
pub mod host;
mod left_out;
pub mod locks_for_the_cpu;
pub mod making_clears;
pub mod memory_of_the_game;
pub mod needed_of_the_game;
pub mod occlusion_counts;
pub mod owners_asked;
mod pages_the_gpu_reads;
pub mod pass_targets;
pub mod places_of_passes;
pub mod plan;
pub mod queues_of_the_layer;
pub mod ray_inputs_of_the_book;
mod writes_of_dispatches;
pub mod records_after_writes;
pub mod records_bounded_on_the_gpu;
pub mod records_copied_by_the_layer;
pub mod render_pass;
pub mod root_buffers_in_the_heap;
pub mod routing;
pub mod rows_read_back;
pub mod samplers_of_the_layer;
pub mod standstill;
pub mod streamed_texture_calls;
pub mod streamed_textures_of_the_layer;
pub mod table_fills_heard;
pub mod table_objects_heard;
mod tables_made;
pub mod target_textures_of_the_layer;
pub mod texture_lives;
mod textures_dispatches_write;
pub mod textures_the_cpu_reads;
pub mod textures_in_the_heap;
pub mod textures_of_numbers;
pub mod textures_of_the_game;
pub mod textures_on_the_games_memory;
pub mod threads_of_the_game;
pub mod upscaling;
pub mod views_of_target_textures;
mod words_by_key;
pub mod written_depth_planes;

#[cfg(windows)]
mod layer_report;
#[cfg(windows)]
mod process_images;
#[cfg(windows)]
pub mod start_up;
pub mod video_planes_written;
#[cfg(windows)]
mod windows_entry;

#[cfg(windows)]
pub use windows_entry::{LayerOptions, LoaderInstallError, install_before_the_game_starts, the_imports_of_the_game_are_bound};
