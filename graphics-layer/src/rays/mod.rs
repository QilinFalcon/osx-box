//! Ray tracing: from the game's calls to Metal 4 acceleration structures.
//!
//! The game traces in ordinary compute dispatches; what is special is how its structures are
//! made. It hands them to a builder of the console through seven imported functions, in the
//! builder's own formats (`builder_formats`), and names a structure everywhere by the address of
//! the memory it set aside for it. A Metal structure is an object with no address, so that
//! address is only its name here (`structures`).
//!
//! - `builder_formats`: what the game hands the builder, read into typed values or refused.
//! - `vertex_formats`, `packed_indices`: the console's geometry formats, as far as the CPU
//!   reads them; the GPU makes triangles of them (`graphics_layer_metal::ray_triangles`).
//! - `instances`: a top level's instance records and the header a tracing program reads.
//! - `triangle_copy`, `pool`: a bottom level's triangles, where programs and builds find them.
//! - `structures`: the table from the game's addresses to structures, and their lives.
//! - `inputs_key`, `repeats`, `kept_bytes`: the key of what a bottom level is built of, and the count of
//!   bottom levels built of inputs seen before in the run (on request).
//! - `kept`: bottom levels kept as bytes and loaded from them in place of a build of the same inputs (on
//!   request).
//! - `base`: the two things this module needs from the rest of the layer;
//!   `base_over_the_library`: who gives them in the game.
//! - `builder`: the answers to the builder's calls, which put the others together; `sizes`,
//!   `bottom_levels`, `top_levels`, `copies`: what each kind of call does; `piece_of_work`: the
//!   order the GPU does it in.
//! - `live`: the one set of structures of the running game, behind the calls of the host that
//!   stands at the builder's imports, and the addresses a tracing program is staged with.
//! - `memory_calls`: the game's two functions for the memory of structures, heard beside its code.
//! - `memory_of_the_process`: the game's memory, read where it lies without a fault.
//!
//! Everything a build or a trace will read on the GPU is checked here before anything is
//! recorded: a range the base does not hold resident, a count past its bound, a format with no
//! Metal form refuses the structure, and an instance that names it gets a stand-in no ray meets.
pub mod base;
pub mod base_over_the_library;
pub mod bottom_levels;
pub mod builder;
pub mod builder_formats;
pub mod calls_that_belong_together;
pub mod compacted_unasked;
pub mod copies;
pub mod inputs_key;
pub mod instances;
pub mod kept;
pub mod kept_bytes;
pub mod live;
pub mod memory;
pub mod memory_calls;
#[cfg(windows)]
pub mod memory_of_the_process;
pub mod packed_indices;
mod piece_of_work;
pub mod pool;
pub mod refusal;
pub mod repeats;
pub mod scene_written_down;
pub mod sizes;
pub mod solid_count;
pub mod structures;
pub mod top_levels;
pub mod triangle_copy;
pub mod vertex_formats;
pub mod without_rays;
#[cfg(test)]
mod written_down;
