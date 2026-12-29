//! The game's memory for the GPU: one book that answers "is this range memory the GPU has,
//! and where". Vertex and index bytes, the bytes a view shows, the inputs of ray structures
//! and the pages programs find by address all ask here.
//!
//! The game's memory reaches the GPU in two ways, and in no third:
//!
//! - **A commit**: pages the game commits. The layer makes a Metal buffer over the same
//!   pages, without a copy, when the game commits them.
//! - **A view of a section**: the game takes physical pages (a section) and maps runs of
//!   them at addresses of its choice, also the same pages at two addresses. The section is a
//!   Metal buffer the layer makes when the game takes the pages; whoever maps the game's
//!   views maps them onto that buffer's pages and says where each lies in it.
//!
//! A buffer the game has made through the device has no memory of the device's: the game's
//! allocator gives it, from commits or sections, so it is in the book already.
//!
//! The parts, each of which is tested without the game and makes no Metal object:
//!
//! - `pieces`: which pages. The runs of the game's addresses that stand, and where in which
//!   buffer each lies.
//! - `runs`: for texture buffers, which a range can have none over: the buffers made over runs of addresses that lie in several buffers, or in one
//!   out of order.
//! - `ranges`: the reservations the game maps views into, as addresses of the GPU laid out as
//!   the game's, which is what programs, draws and copies are given for memory in a view.
//! - `typed_views`: the texture buffers kept over one buffer.
//! - `how_bytes_lie`: which bytes hold textures whose levels were put otherwise ahead of time.
//! - `pages_the_gpu_reads`: which pages are pages of a texture too.
//! - `waiting`: what was taken away and goes once every list that may name it has run.
//! - `book`: which Metal buffer and which address. It holds every buffer and texture buffer
//!   it has made, by handle, and is the one that gives them back.
//!
//! The device (`book::Device`) makes and gives back as it is told; in the game it is the
//! layer's native library. `crate::live::memory_of_the_game` is the book in the running game.
pub mod book;
pub mod how_bytes_lie;
pub mod pages_the_gpu_reads;
pub mod pieces;
pub mod ranges;
pub mod runs;
pub mod typed_views;
pub mod waiting;
