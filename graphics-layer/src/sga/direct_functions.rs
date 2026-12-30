//! The sga functions the game calls directly: they stand in no method table, so a table alone
//! cannot reach them. Together with the interface they carry everything the GPU is asked to do.
//!
//! Source: docs/graphics-interface/layer-spec.md sections 10 and 27 (how the list was shown to be complete for the
//! scenes captured).

use super::Handling;
use super::Handling::{Implemented, Missing};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirectFunctionDeclaration {
    pub name: &'static str,
    pub handling: Handling,
    pub summary: &'static str,
}

const fn function(name: &'static str, summary: &'static str) -> DirectFunctionDeclaration {
    DirectFunctionDeclaration {
        name,
        handling: Missing,
        summary,
    }
}

const fn answered(name: &'static str, summary: &'static str) -> DirectFunctionDeclaration {
    DirectFunctionDeclaration {
        name,
        handling: Implemented,
        summary,
    }
}

pub const DIRECT_FUNCTIONS: &[DirectFunctionDeclaration] = &[
    answered(
        "shared_buffer_barrier",
        "barrier on the one shared GPU buffer, merged into one record per batch (graphics)",
    ),
    answered(
        "async_shared_buffer_barrier",
        "barrier on the one shared GPU buffer, merged into one record per batch (async)",
    ),
    function("table_fill", "fill a descriptor table from the bound views (graphics)"),
    function("async_table_fill", "fill a descriptor table from the bound views (async)"),
    function("join_notes", "join the first-use notes of lists into barriers"),
    function("first_use_note", "note the first use of a resource in a list"),
    function("state_request", "the state request behind the state methods (graphics)"),
    function("async_state_request", "the state request behind the state methods (async)"),
    function("barrier_build", "append one barrier to the pending batch (graphics)"),
    function("async_barrier_build", "append one barrier to the pending batch (async)"),
    function("barriers_send", "send the pending barriers to the list (graphics)"),
    function("async_barriers_send", "send the pending barriers to the list (async)"),
    function("last_state_note", "note the last state of a resource in a list"),
    function("resolve_first_use", "turn first-use notes into barriers when lists are joined"),
    function("draw_flush", "bring all graphics state to the list before a draw"),
    function("draw_flush_arguments", "bring only the root arguments to the list before a draw"),
    function(
        "pipeline_by_key",
        "the pipeline object of a key of the draw state, for a context that was told no pipeline",
    ),
    function("compute_flush", "bring compute state to the list before a dispatch (graphics)"),
    function("async_compute_flush", "bring compute state to the list before a dispatch (async)"),
    function("draw_a", "draw"),
    function("draw_b", "draw"),
    function("draw_c", "draw"),
    function("draw_mesh", "mesh draw"),
    function("draw_indirect_a", "indirect draw"),
    function("draw_indirect_b", "indirect draw"),
    function("draw_indexed_indirect_a", "indirect indexed draw"),
    function("draw_indexed_indirect_b", "indirect indexed draw"),
    function("draw_mesh_indirect_a", "indirect mesh draw"),
    function("draw_mesh_indirect_b", "indirect mesh draw"),
    function("dispatch", "dispatch (graphics)"),
    function("dispatch_indirect_a", "indirect dispatch (graphics)"),
    function("dispatch_indirect_b", "indirect dispatch (graphics)"),
    function("async_dispatch", "dispatch (async)"),
    function("async_dispatch_indirect_a", "indirect dispatch (async)"),
    function("async_dispatch_indirect_b", "indirect dispatch (async)"),
    function("targets_set_colours", "set the colour targets of a context"),
    function("targets_set_depth", "set the depth target of a context"),
    function("targets_set_depth_alone", "set a depth target and no colour target"),
    function(
        "targets_begin_a",
        "begin targets: colours, depth, noted as new, the clear when asked (one of the shared copies)",
    ),
    function(
        "targets_begin_b",
        "begin targets: colours, depth, noted as new, the clear when asked (one of the shared copies)",
    ),
    function(
        "targets_begin_c",
        "begin targets: colours, depth, noted as new, the clear when asked (one of the shared copies)",
    ),
    function(
        "targets_begin_d",
        "begin targets: colours, depth, noted as new, the clear when asked (one of the shared copies)",
    ),
    function(
        "targets_begin_e",
        "begin targets: colours, depth, noted as new, the clear when asked (one of the shared copies)",
    ),
    function(
        "targets_begin_f",
        "begin targets: colours, depth, noted as new, the clear when asked (one of the shared copies)",
    ),
    function(
        "targets_begin_g",
        "begin targets: colours, depth, noted as new, the clear when asked (one of the shared copies)",
    ),
    function(
        "targets_begin_h",
        "begin targets: colours, depth, noted as new, the clear when asked (one of the shared copies)",
    ),
    function(
        "targets_begin_i",
        "begin targets: colours, depth, noted as new, the clear when asked (one of the shared copies)",
    ),
    function(
        "targets_begin_j",
        "begin targets: colours, depth, noted as new, the clear when asked (one of the shared copies)",
    ),
    function(
        "targets_begin_k",
        "begin targets: colours, depth, noted as new, the clear when asked (one of the shared copies)",
    ),
    function("clear", "clear the bound colour and depth targets"),
    function("copy", "all copies: entry"),
    function("copy_body", "all copies: body, shared by both context kinds"),
    function("query_begin", "begin a query that is no timestamp"),
    function(
        "table_object_build",
        "build a table object: copy the record of every view a context has bound for its layout",
    ),
    function(
        "sampler_make",
        "have the device make the sampler of a description at an index of the table",
    ),
    function(
        "samplers_make_again",
        "make every named sampler of the table again, for a changed bias",
    ),
    function(
        "thread_make",
        "make a thread with a priority, the cores it may run on and a name (no part of sga)",
    ),
    function(
        "ray_memory_set_aside",
        "set a block of memory for ray structures aside (no part of sga: the game's own memory)",
    ),
    function(
        "ray_memory_give_back",
        "give memory of ray structures back, to the arena that holds it or to the heap",
    ),
    function(
        "ray_structures_end",
        "end the ray structures of one of the game's lists of those it let go of",
    ),
    function("query_write", "write a timestamp, or end a query"),
    function("query_resolve", "resolve queries"),
    function("ray_build", "build an acceleration structure (graphics)"),
    function("ray_copy", "copy an acceleration structure (graphics)"),
    function("ray_rehydrate", "rehydrate an acceleration structure (graphics)"),
    function("async_ray_build", "build an acceleration structure (async)"),
    function("async_ray_copy", "copy an acceleration structure (async)"),
    function("async_ray_rehydrate", "rehydrate an acceleration structure (async)"),
    function("breadcrumb_write", "write a marker value from the GPU"),
    function("queue_signal", "signal for another queue"),
    function("queue_wait", "wait for another queue (graphics)"),
    function("async_queue_wait", "wait for another queue (async)"),
    function("list_open", "open a list for recording"),
    function("list_close", "close a list"),
    function("list_finish", "finish a list and hand it to the submit thread"),
    function("list_reset", "reset a list"),
    function("buffer_create", "create a buffer"),
    function("texture_create", "create a texture"),
    function(
        "buffer_release",
        "give a buffer back: the host's object, the memory if the buffer owns it",
    ),
    function("texture_release", "give a texture back at once"),
    function("memory_free", "free memory sga took for a buffer or a texture"),
    function("pipeline_derive", "derive a pipeline variant from a base pipeline"),
    function(
        "written_view_make",
        "make a view programs write on a texture, from a description of the view",
    ),
    function("streamed_textures_let_go", "let every streamed texture go, file by file"),
    function(
        "streamed_texture_bind",
        "bind the texture of a streamed record where its slot shows a level",
    ),
    function(
        "streamed_levels_memory",
        "work out the memory a change of levels of a streamed texture takes",
    ),
    function("streamed_texture_make", "make the texture of a streamed record from its class"),
    function(
        "streamed_slot_take_in",
        "take what a request brought into a record's slot: its first texture, or a carrier's memory",
    ),
    function(
        "streamed_levels_swap_in",
        "show the levels a finished read brought: the texture's memory, then its view",
    ),
    function(
        "streamed_view_rewrite",
        "write the view of a streamed texture again, from a first level",
    ),
    function(
        "streamed_view_from_level",
        "write a texture's view from a level, or the record for nothing where it has no memory",
    ),
    function(
        "streamed_slot_give_up",
        "take the texture out of a streamed record's slot and free the slot",
    ),
    function("texture_view_build", "build the view a texture keeps, when the texture is made"),
    function(
        "streamed_requests_decide",
        "go over the ring of streamed requests: drop, make the carriers, ask the reads",
    ),
    function("copy_parts_describe", "say which parts of a texture a side of a copy names"),
    function("copy_part_place", "say where one part of a texture lies for a copy"),
    function("resource_lock_open", "open a lock of a resource for the CPU: where its bytes lie"),
    function("resource_lock_end", "end a lock of a resource for the CPU"),
    function(
        "video_planes_flush",
        "flush from the CPU's cache the planes a frame of a video was decoded into",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer_metal::fast_hash::{Set as HashSet};

    #[test]
    fn function_names_are_unique() {
        let names: HashSet<&str> = DIRECT_FUNCTIONS.iter().map(|function| function.name).collect();
        assert_eq!(names.len(), DIRECT_FUNCTIONS.len());
    }
}
