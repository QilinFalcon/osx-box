// More of the answer key of the one build mapped by hand, beside layer/sga_abi.h (which is not changed any more):
// functions the description is written from. Authoring only: the layer at run time never reads this file.
// The functions of the game that set render targets and that callers share (graphics-layer/src/render/pass_boundary.rs).
  {"targets_set_colours", 0x04FC6A50, 0},
  {"targets_set_depth", 0x04FC69B0, 0},
  {"targets_set_depth_alone", 0x04FC6950, 0},
  {"targets_begin_a", 0x052B8C20, 0},
  {"targets_begin_b", 0x053B60F0, 0},
  {"targets_begin_c", 0x050A5DA0, 0},
  {"targets_begin_d", 0x053F9FA0, 0},
  {"targets_begin_e", 0x052159B0, 0},
  {"targets_begin_f", 0x04E96470, 0},
  {"targets_begin_g", 0x002AAB70, 0},
  {"targets_begin_h", 0x0011FB90, 0},
  {"targets_begin_i", 0x00CF03F0, 0},
  {"targets_begin_j", 0x00119D70, 0},
  {"targets_begin_k", 0x00862B10, 0},
// The release of a buffer: reached from no code the description knows, found by its shape (graphics-layer/src/live/memory_of_the_game.rs).
  {"buffer_release", 0x04FAFDB0, 0},
// The maker of a view programs write on a texture: reached from no code the description knows, found by its shape (SGA-TEXTURE-MEMORY.md, "The format of a view programs write on a texture").
  {"written_view_make", 0x01647460, 0},
// The game's tables of streamed textures, read by a census (graphics-layer/src/live/streamed_textures_alive.rs). Four functions
// reached from no code the description knows, found by their shapes: the one that lets every streamed texture go, one
// that binds the texture of a record where its slot shows a level, one that works out the memory a change of levels
// takes, and the maker of the texture of a record.
  {"streamed_textures_let_go", 0x03BDE340, 0},
  {"streamed_texture_bind", 0x0555F240, 0},
  {"streamed_levels_memory", 0x043C4D90, 0},
  {"streamed_texture_make", 0x05204D60, 0},
  {"streamed_slot_take_in", 0x043C4850, 0},
  {"streamed_levels_swap_in", 0x043C4BF0, 0},
  {"streamed_view_rewrite", 0x04ECC510, 0},
  {"streamed_view_from_level", 0x0555EB70, 0},
  {"streamed_slot_give_up", 0x0516B5D0, 0},
// The constructor of a texture's view, and the function that goes over the ring of streamed requests once a tick and
// makes the carriers (TEXTURE-LOADING.md 7.10, 7.18): reached from no code the description knows, found by their shapes.
  {"texture_view_build", 0x0501F530, 0},
  {"streamed_requests_decide", 0x00122CE0, 0},
// The opening and the end of a lock of a resource for the CPU (TEXTURE-LOADING.md 7.19): reached from no code the
// description knows, found by their shapes.
  {"resource_lock_open", 0x05121690, 0},
  {"resource_lock_end", 0x04E8ABE0, 0},
// The function that flushes from the CPU's cache the planes a frame of a video was decoded into (SGA-PRESENT.md,
// third reading): the game's only word that those bytes changed. Reached from no code the description knows, found by its shape.
  {"video_planes_flush", 0x0532F140, 0},
// The begin of a query, the twin of query_write (its end): reached from no code the description knows, found by its shape (graphics-layer/README.md, "Occlusion queries").
  {"query_begin", 0x04F55040, 0},
// The samplers of sga's table (graphics-layer/ARGUMENT-TABLES.md, step C): the function that has the device make
// the sampler of a description at an index, and the one that makes every named sampler again when the
// bias they share changes. Reached from no code the description knows, found by their shapes.
  {"sampler_make", 0x012B96B0, 0},
  {"samplers_make_again", 0x02475F80, 0},
// Table objects (graphics-layer/ARGUMENT-TABLES.md, E.13): the function that builds one from what a context has
// bound, and the one that writes one read view into one that stands. Reached from no code the
// description knows, found by their shapes.
  {"table_object_build", 0x04FD29E0, 0},
// The memory of ray structures (graphics-layer/BASE.md, "The seam"): the function that sets a block aside (size ->
// address) and the one that gives memory back (address). No part of sga and reached from no code the
// description knows, found by their shapes.
  {"ray_memory_set_aside", 0x056ABF90, 0},
  {"ray_memory_give_back", 0x00BFAFB0, 0},
// The function that ends the ray structures the game let go of two frames before: those in memory of their own go
// through ray_memory_give_back, those inside a loaded asset only here. Found by its shape.
  {"ray_structures_end", 0x00BFAEA0, 0},
// Where the game starts its device: it makes the command signatures of its records there (graphics-layer/src/render/record_signatures.rs).
  {"device_start", 0x02478440, 0},
// The function that makes every thread of the game (graphics-layer/src/live/threads_of_the_game.rs): no part of sga and reached
// from no code the description knows, found by its shape.
  {"thread_make", 0x01AD0FD0, 0},
