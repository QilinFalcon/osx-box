//! Resources, views and copies read from sga's own state, in sga's terms: objects of the game
//! by their addresses, numbers as sga keeps them. No Metal value and no value of another
//! graphics API; what Metal makes of a reading is `crate::translation`'s and the host's.
//!
//! - `resource`, `buffer`, `texture`: what an object of the game says of itself;
//!   `texture_memory`: whether a texture is the GPU's or plain memory for the CPU.
//!   `texture_origin`: which case of the function that makes textures a texture took, and
//!   what the game says the GPU does with it. `texture_sharing`: how many textures a texture
//!   shares its memory with.
//! - `streamed_textures`: the game's tables of the textures whose levels it streams.
//! - `streamed_levels`: how the levels of a streamed texture lie in the game's memory and
//!   the copy of one out of it.
//! - `streamed_views`: what the game's functions that write a streamed texture's view are
//!   called with.
//!   `tiled_levels`: where the bytes of their levels lie in the game's memory, and the untile.
//!   `tiles_of_metal`: where they lie when they were put as Metal keeps them ahead of time.
//! - `view`: the resource and parts a view names; `parts`: what the three words of parts mean.
//! - `tracking`: the state sga keeps per part and recording, and the clear value of a resource.
//! - `copy`, `clear`: what a copy and a clear of sga ask, and which functions make them.
//!
//! No resolve was found in sga, so there is no type for one. How far that is known (the one
//! build, read in the file; nothing counted in the running game):
//!
//! - Which entry of the list a resolve is comes from the host, which implements the list: its
//!   table has one resolve, at entry 19, in the part of the list every title shares. A
//!   resolve of a region would be entry 111 in this title's layout; the host has no function
//!   there, so a call would have shown as a missing entry in every run.
//! - All code the answer key and the list of recording functions name (249 entries: every
//!   method of both kinds of context and every direct function), with every piece of code a
//!   direct jump leads to from them (391 pieces by the image's unwind table), holds no call
//!   and no jump through either entry.
//! - No call of the three functions that ask a state for a resource (about 3,100 calls in the
//!   whole image) asks one of the two resolve states of sga's numbering with a constant. In
//!   48 calls the state comes from the caller in a register; those were not followed.
//! - Open: code outside sga that would hold a list by other means, and the 48 calls above.
//!   Counting the calls of the host's resolve entry over a session settles it.
//!
//! Every place comes from discovery by the name of its field (`places`). What is the meaning
//! of a value of sga and not a place is marked WRITTEN DOWN where it stands.
mod blocks_to_rows;
pub mod buffer;
pub mod clear;
pub mod copy;
pub mod copy_part_place;
pub mod cpu_lock;
pub mod levels_in_rows;
pub mod parts;
pub mod places;
pub mod resource;
pub mod row_copy;
pub mod rows_in_pieces;
pub mod sampler;
pub mod streamed_levels;
pub mod streamed_textures;
pub mod streamed_views;
pub mod table_object;
pub mod texture;
pub mod texture_copy;
pub mod texture_memory;
pub mod texture_origin;
pub mod texture_sharing;
pub mod tiled_levels;
pub mod tiled_volume;
pub mod tiles_of_metal;
pub mod tracking;
pub mod video_planes;
pub mod view;
pub mod written_view;
