//! What a person read in sga's code and no list of addresses says: which code is reached from
//! which, and in which instruction a field offset stands. Positions only (the nth outside
//! target of a function, the nth instruction), never an address or an offset: the values are
//! read from the image, when the description is written and again by discovery.
//!
//! `seams shape` lists the instructions of a piece of code with their numbers.
use crate::description::WitnessOperand::{Immediate, IndexMultiple, MemoryDisplacement, ReferencedData};
use crate::description::{CodeName, WitnessOperand};
use crate::sga::ContextKind;
use crate::sga::ContextKind::{Async, Graphics};

/// A piece of code that each kind of context has its own copy of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CodeOfKind {
    Method(&'static str),
    Function(&'static str),
}

impl CodeOfKind {
    pub fn name(self, kind: ContextKind) -> CodeName {
        match self {
            CodeOfKind::Method(method) => CodeName::Method {
                interface: kind.interface_name().to_string(),
                method: method.to_string(),
            },
            CodeOfKind::Function(function) => CodeName::Function(kind.name_of_its_own(function)),
        }
    }
}

/// Whether a rule holds once per kind of context, or once for code both kinds share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Scope {
    /// The rule is read once per kind, with that kind's names.
    EachContextKind,
    /// One piece of code serves both kinds; the rule is read with the graphics names.
    SharedByBothKinds,
    /// The code of the two kinds was compiled differently here, so each kind has a rule of its own.
    Only(ContextKind),
}

impl Scope {
    fn kinds(self) -> &'static [ContextKind] {
        match self {
            Scope::EachContextKind => &ContextKind::ALL,
            Scope::SharedByBothKinds | Scope::Only(ContextKind::Graphics) => &[ContextKind::Graphics],
            Scope::Only(ContextKind::Async) => &[ContextKind::Async],
        }
    }
}

/// "`name` is the code that `from` calls or jumps to as its nth outside target" (counted from 0,
/// in the order of the instructions, repeats included).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReachedFunctionRule {
    pub name: &'static str,
    pub from: CodeOfKind,
    pub outside_target_index: usize,
    pub scope: Scope,
}

/// "The value of `name` is this operand of the nth instruction of `code`."
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WitnessedFieldRule {
    pub name: &'static str,
    pub code: CodeOfKind,
    pub instruction_index: usize,
    pub operand: WitnessOperand,
    pub scope: Scope,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReachedFunction {
    pub name: String,
    pub from: CodeName,
    pub outside_target_index: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WitnessedField {
    pub name: String,
    pub code: CodeName,
    pub instruction_index: usize,
    pub operand: WitnessOperand,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Structure {
    /// Later rules may start from functions of earlier ones.
    pub reached_function_rules: &'static [ReachedFunctionRule],
    pub witnessed_field_rules: &'static [WitnessedFieldRule],
    /// Functions that witness only the fields a rule above names them for, and none of the
    /// answer key's. A field is known only when every witness of it is read, so a function
    /// that is found by its shape alone, which a patched image may not show, would take the
    /// fields of located methods down with it.
    pub witnesses_of_their_own_fields_only: &'static [&'static str],
}

impl Structure {
    pub const NONE: Structure = Structure {
        reached_function_rules: &[],
        witnessed_field_rules: &[],
        witnesses_of_their_own_fields_only: &[],
    };

    /// Every rule read for the kinds it holds for, in the order of the rules.
    pub fn reached_functions(&self) -> Vec<ReachedFunction> {
        let read_for = |rule: &ReachedFunctionRule, kind: ContextKind| ReachedFunction {
            name: kind.name_of_its_own(rule.name),
            from: rule.from.name(kind),
            outside_target_index: rule.outside_target_index,
        };
        self.reached_function_rules
            .iter()
            .flat_map(|rule| rule.scope.kinds().iter().map(move |kind| read_for(rule, *kind)))
            .collect()
    }

    pub fn witnessed_fields(&self) -> Vec<WitnessedField> {
        let read_for = |rule: &WitnessedFieldRule, kind: ContextKind| WitnessedField {
            name: kind.name_of_its_own(rule.name),
            code: rule.code.name(kind),
            instruction_index: rule.instruction_index,
            operand: rule.operand,
        };
        self.witnessed_field_rules
            .iter()
            .flat_map(|rule| rule.scope.kinds().iter().map(move |kind| read_for(rule, *kind)))
            .collect()
    }
}

const fn reached(name: &'static str, from: CodeOfKind, outside_target_index: usize, scope: Scope) -> ReachedFunctionRule {
    ReachedFunctionRule {
        name,
        from,
        outside_target_index,
        scope,
    }
}

const fn witnessed(name: &'static str, code: CodeOfKind, instruction_index: usize, operand: WitnessOperand) -> WitnessedFieldRule {
    WitnessedFieldRule {
        name,
        code,
        instruction_index,
        operand,
        scope: Scope::EachContextKind,
    }
}

const fn only(kind: ContextKind, rule: WitnessedFieldRule) -> WitnessedFieldRule {
    WitnessedFieldRule {
        scope: Scope::Only(kind),
        ..rule
    }
}

const BARRIER: CodeOfKind = CodeOfKind::Function("shared_buffer_barrier");
const BARRIER_ENTRY: CodeOfKind = CodeOfKind::Function("shared_buffer_barrier_entry");
const APPEND_CALL: CodeOfKind = CodeOfKind::Function("shared_buffer_record_append_call");
const APPEND: CodeOfKind = CodeOfKind::Function("shared_buffer_record_append");
const COMPUTE_FLUSH: CodeOfKind = CodeOfKind::Function("compute_flush");
const DRAW_FLUSH_ARGUMENTS: CodeOfKind = CodeOfKind::Function("draw_flush_arguments");
const DRAW_FLUSH: CodeOfKind = CodeOfKind::Function("draw_flush");
const DISPATCH_FUNCTION: CodeOfKind = CodeOfKind::Function("dispatch");
const INDEXED_DRAW: CodeOfKind = CodeOfKind::Function("draw_b");
const DRAW_OF_VERTICES: CodeOfKind = CodeOfKind::Function("draw_a");
const PIPELINE_DERIVE: CodeOfKind = CodeOfKind::Function("pipeline_derive");
const PIPELINE_OF_AN_OBJECT: CodeOfKind = CodeOfKind::Function("pipeline_of_an_object");
const MESH_DRAW_OF_SHARED_RECORD: CodeOfKind = CodeOfKind::Function("draw_mesh_indirect_b");
const DISPATCH_INDIRECT: CodeOfKind = CodeOfKind::Function("dispatch_indirect_a");
const DEVICE_START: CodeOfKind = CodeOfKind::Function("device_start");
const DRAW_OF_RECORD: CodeOfKind = CodeOfKind::Function("draw_indirect_a");
const INDEXED_DRAW_OF_RECORD: CodeOfKind = CodeOfKind::Function("draw_indexed_indirect_a");
const DRAW_OF_SHARED_RECORD: CodeOfKind = CodeOfKind::Function("draw_indirect_b");
const INDEXED_DRAW_OF_SHARED_RECORD: CodeOfKind = CodeOfKind::Function("draw_indexed_indirect_b");
const TABLE_FILL_ENTRY: CodeOfKind = CodeOfKind::Function("table_fill");
const TABLE_FILL: CodeOfKind = CodeOfKind::Function("table_fill_body");
const CLEAR: CodeOfKind = CodeOfKind::Function("clear");
const SET_COLOURS: CodeOfKind = CodeOfKind::Function("targets_set_colours");
const SET_DEPTH: CodeOfKind = CodeOfKind::Function("targets_set_depth");
const BUFFER_CREATE: CodeOfKind = CodeOfKind::Function("buffer_create");
const TEXTURE_CREATE: CodeOfKind = CodeOfKind::Function("texture_create");
const TEXTURE_DESCRIBE: CodeOfKind = CodeOfKind::Function("texture_describe");
const BARRIER_BUILD: CodeOfKind = CodeOfKind::Function("barrier_build");
const COPY_BODY: CodeOfKind = CodeOfKind::Function("copy_body");
const TEXTURE_MAKE_ENTRY: CodeOfKind = CodeOfKind::Function("texture_make_entry");
const COPY_PART_PLACE: CodeOfKind = CodeOfKind::Function("copy_part_place");
const TEXTURE_MAKE: CodeOfKind = CodeOfKind::Function("texture_make");
const TEXTURE_RELEASE: CodeOfKind = CodeOfKind::Function("texture_release");
const TEXTURE_RELEASE_RECORD: CodeOfKind = CodeOfKind::Function("texture_release_record");
const BUFFER_RELEASE: CodeOfKind = CodeOfKind::Function("buffer_release");
const BUFFER_RELEASE_RECORD: CodeOfKind = CodeOfKind::Function("buffer_release_record");
const RECORD_MAKE: CodeOfKind = CodeOfKind::Function("tracking_record_make");
const STATE_BY_TARGET_VIEW: CodeOfKind = CodeOfKind::Method("change_state_by_target_view");
const STATE_BY_READ_VIEW: CodeOfKind = CodeOfKind::Method("change_state_by_read_view");
const WRITTEN_VIEW_MAKE: CodeOfKind = CodeOfKind::Function("written_view_make");
const RESOURCE_LOCK_OPEN: CodeOfKind = CodeOfKind::Function("resource_lock_open");
const VIDEO_PLANES_FLUSH: CodeOfKind = CodeOfKind::Function("video_planes_flush");
const STREAMED_TEXTURES_LET_GO: CodeOfKind = CodeOfKind::Function("streamed_textures_let_go");
const STREAMED_TEXTURE_BIND: CodeOfKind = CodeOfKind::Function("streamed_texture_bind");
const STREAMED_LEVELS_MEMORY: CodeOfKind = CodeOfKind::Function("streamed_levels_memory");
const STREAMED_TEXTURE_MAKE: CodeOfKind = CodeOfKind::Function("streamed_texture_make");
const STREAMED_VIEW_REWRITE: CodeOfKind = CodeOfKind::Function("streamed_view_rewrite");
const STREAMED_VIEW_FROM_LEVEL: CodeOfKind = CodeOfKind::Function("streamed_view_from_level");
const RAY_STRUCTURES_END: CodeOfKind = CodeOfKind::Function("ray_structures_end");
const SAMPLER_MAKE: CodeOfKind = CodeOfKind::Function("sampler_make");
const TABLE_OBJECT_BUILD: CodeOfKind = CodeOfKind::Function("table_object_build");
const SAMPLERS_MAKE_AGAIN: CodeOfKind = CodeOfKind::Function("samplers_make_again");

/// The shared-buffer barrier (docs/graphics-interface/layer-spec.md section 26). The interface methods jump to a
/// short entry that turns the context into its barrier block and jumps on to the function. The
/// function asks two pure functions what a state means to D3D12, then either merges that into
/// the pending record or has a new record appended.
pub const SGA: Structure = Structure {
    reached_function_rules: &[
        // The function that turns a texture's own description into the one the host is asked with.
        reached("texture_describe", TEXTURE_CREATE, 1, Scope::Only(Graphics)),
        // The function that makes a tracking record: the copy makes a texture through a jump to the
        // function that makes textures, and that one makes the record.
        reached("texture_make_entry", COPY_BODY, 7, Scope::Only(Graphics)),
        // The two functions the copy asks where the rows of a part of a texture lie: the
        // parts a side names, and the place of one of them.
        reached("copy_parts_describe", COPY_BODY, 12, Scope::Only(Graphics)),
        reached("copy_part_place", COPY_BODY, 14, Scope::Only(Graphics)),
        reached("texture_make", TEXTURE_MAKE_ENTRY, 0, Scope::Only(Graphics)),
        reached("tracking_record_make", TEXTURE_MAKE, 4, Scope::Only(Graphics)),
        // How memory goes back (README, "How the game gives memory back"). The function that
        // frees memory sga took is reached four ways; each way has a name of its own, and the
        // layer watches the function only where all four name the same code. The release of a
        // buffer is reached from nothing known: it stands in the answer key and is found by
        // its shape alone.
        reached("memory_free", BUFFER_CREATE, 5, Scope::Only(Graphics)),
        reached("memory_free_reached_from_texture_create", TEXTURE_CREATE, 17, Scope::Only(Graphics)),
        reached("texture_release", TEXTURE_MAKE, 2, Scope::Only(Graphics)),
        reached("texture_release_record", TEXTURE_RELEASE, 0, Scope::Only(Graphics)),
        reached(
            "memory_free_reached_from_texture_release",
            TEXTURE_RELEASE_RECORD,
            1,
            Scope::Only(Graphics),
        ),
        reached("buffer_release_record", BUFFER_RELEASE, 0, Scope::Only(Graphics)),
        reached(
            "memory_free_reached_from_buffer_release",
            BUFFER_RELEASE_RECORD,
            1,
            Scope::Only(Graphics),
        ),
        reached(
            "shared_buffer_barrier_entry",
            CodeOfKind::Method("shared_buffer_barrier_first"),
            0,
            Scope::EachContextKind,
        ),
        reached("shared_buffer_barrier", BARRIER_ENTRY, 0, Scope::EachContextKind),
        reached("shared_buffer_record_append_call", BARRIER, 4, Scope::EachContextKind),
        reached("shared_buffer_record_append", APPEND_CALL, 0, Scope::EachContextKind),
        reached("state_synchronisation", BARRIER, 0, Scope::SharedByBothKinds),
        reached("state_access", BARRIER, 2, Scope::SharedByBothKinds),
        reached("table_fill_body", TABLE_FILL_ENTRY, 0, Scope::EachContextKind),
        // What the compute flush calls that is not its list: opening a list, sending the gathered
        // barriers, handing out a table.
        reached("list_open", COMPUTE_FLUSH, 0, Scope::Only(Async)),
        // What the function for counts in a record calls once a list is open: of one kind the
        // function that sends the gathered barriers, of the other its flush.
        reached("record_dispatch_call_after_opening", DISPATCH_INDIRECT, 1, Scope::EachContextKind),
        reached("flush_pending_barriers", COMPUTE_FLUSH, 1, Scope::EachContextKind),
        reached("table_allocate", COMPUTE_FLUSH, 2, Scope::EachContextKind),
        // The function the flush of a draw's state asks for a pipeline when the context was
        // given no pipeline object: a key of the state, and whether the draw waits.
        reached("pipeline_by_key", DRAW_FLUSH, 2, Scope::Only(Graphics)),
        // The function that makes a pipeline object's pipeline from the numbers of prepared
        // states the object holds; the lookup by key calls it for an object it made.
        reached(
            "pipeline_of_an_object",
            CodeOfKind::Function("pipeline_by_key"),
            10,
            Scope::Only(Graphics),
        ),
        // The two flushes each draw function chooses between, by the place of the call in it
        // (the compiler laid the functions out in two ways).
        reached("draw_b_whole_flush", CodeOfKind::Function("draw_b"), 1, Scope::Only(Graphics)),
        reached("draw_b_arguments_flush", CodeOfKind::Function("draw_b"), 2, Scope::Only(Graphics)),
        reached("draw_c_whole_flush", CodeOfKind::Function("draw_c"), 1, Scope::Only(Graphics)),
        reached("draw_c_arguments_flush", CodeOfKind::Function("draw_c"), 2, Scope::Only(Graphics)),
        reached(
            "draw_indirect_a_whole_flush",
            CodeOfKind::Function("draw_indirect_a"),
            1,
            Scope::Only(Graphics),
        ),
        reached(
            "draw_indirect_a_arguments_flush",
            CodeOfKind::Function("draw_indirect_a"),
            2,
            Scope::Only(Graphics),
        ),
        reached(
            "draw_indexed_indirect_a_whole_flush",
            CodeOfKind::Function("draw_indexed_indirect_a"),
            1,
            Scope::Only(Graphics),
        ),
        reached(
            "draw_indexed_indirect_a_arguments_flush",
            CodeOfKind::Function("draw_indexed_indirect_a"),
            2,
            Scope::Only(Graphics),
        ),
        reached(
            "draw_indirect_b_whole_flush",
            CodeOfKind::Function("draw_indirect_b"),
            1,
            Scope::Only(Graphics),
        ),
        reached(
            "draw_indirect_b_arguments_flush",
            CodeOfKind::Function("draw_indirect_b"),
            2,
            Scope::Only(Graphics),
        ),
        reached(
            "draw_indexed_indirect_b_whole_flush",
            CodeOfKind::Function("draw_indexed_indirect_b"),
            1,
            Scope::Only(Graphics),
        ),
        reached(
            "draw_indexed_indirect_b_arguments_flush",
            CodeOfKind::Function("draw_indexed_indirect_b"),
            2,
            Scope::Only(Graphics),
        ),
        reached("draw_mesh_whole_flush", CodeOfKind::Function("draw_mesh"), 0, Scope::Only(Graphics)),
        reached(
            "draw_mesh_arguments_flush",
            CodeOfKind::Function("draw_mesh"),
            2,
            Scope::Only(Graphics),
        ),
        reached(
            "draw_mesh_indirect_a_whole_flush",
            CodeOfKind::Function("draw_mesh_indirect_a"),
            0,
            Scope::Only(Graphics),
        ),
        reached(
            "draw_mesh_indirect_a_arguments_flush",
            CodeOfKind::Function("draw_mesh_indirect_a"),
            2,
            Scope::Only(Graphics),
        ),
        reached(
            "draw_mesh_indirect_b_whole_flush",
            CodeOfKind::Function("draw_mesh_indirect_b"),
            0,
            Scope::Only(Graphics),
        ),
        reached(
            "draw_mesh_indirect_b_arguments_flush",
            CodeOfKind::Function("draw_mesh_indirect_b"),
            2,
            Scope::Only(Graphics),
        ),
    ],
    witnessed_field_rules: &[
        witnessed("barrier_block", BARRIER_ENTRY, 0, Immediate),
        only(Graphics, witnessed("barrier_block_queue_kind", BARRIER, 26, MemoryDisplacement)),
        only(Async, witnessed("barrier_block_queue_kind", BARRIER, 30, MemoryDisplacement)),
        witnessed("barrier_block_list_flags", APPEND, 87, MemoryDisplacement),
        witnessed("barrier_block_groups", APPEND, 11, MemoryDisplacement),
        witnessed("barrier_block_groups", APPEND, 53, MemoryDisplacement),
        witnessed("barrier_block_group_count", APPEND, 7, MemoryDisplacement),
        witnessed("barrier_block_group_count", APPEND, 86, MemoryDisplacement),
        witnessed("barrier_block_group_count_limit", APPEND, 21, Immediate),
        witnessed("barrier_block_buffer_records", APPEND, 57, MemoryDisplacement),
        witnessed("barrier_block_buffer_record_count", APPEND, 37, MemoryDisplacement),
        witnessed("barrier_block_buffer_record_count", APPEND, 85, MemoryDisplacement),
        witnessed("barrier_block_buffer_record_count_limit", APPEND, 39, Immediate),
        only(
            Graphics,
            witnessed("barrier_block_pending_shared_record", BARRIER, 46, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("barrier_block_pending_shared_record", BARRIER, 50, MemoryDisplacement),
        ),
        witnessed("barrier_block_pending_shared_record", APPEND, 84, MemoryDisplacement),
        only(Graphics, witnessed("shared_buffer_object", BARRIER, 22, ReferencedData)),
        // The table fill (docs/graphics-interface/layer-spec.md sections 3 and 38). Its entry moves the context on by a fixed
        // step before the body runs, so the body holds every place in the context less that step.
        witnessed("fill_context_step", TABLE_FILL_ENTRY, 0, Immediate),
        only(Graphics, witnessed("layout_read_view_count", TABLE_FILL, 9, MemoryDisplacement)),
        only(Async, witnessed("layout_read_view_count", TABLE_FILL, 9, MemoryDisplacement)),
        only(Graphics, witnessed("layout_read_view_count", TABLE_FILL, 38, MemoryDisplacement)),
        only(Async, witnessed("layout_read_view_count", TABLE_FILL, 36, MemoryDisplacement)),
        only(Graphics, witnessed("layout_written_view_count", TABLE_FILL, 59, MemoryDisplacement)),
        only(Async, witnessed("layout_written_view_count", TABLE_FILL, 57, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("layout_written_view_count", TABLE_FILL, 121, MemoryDisplacement),
        ),
        only(Async, witnessed("layout_written_view_count", TABLE_FILL, 77, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("layout_constant_buffer_count", TABLE_FILL, 61, MemoryDisplacement),
        ),
        only(Async, witnessed("layout_constant_buffer_count", TABLE_FILL, 86, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("layout_constant_buffer_count", TABLE_FILL, 82, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("layout_constant_buffer_count", TABLE_FILL, 109, MemoryDisplacement),
        ),
        only(Graphics, witnessed("layout_first_entry", TABLE_FILL, 14, MemoryDisplacement)),
        only(Async, witnessed("layout_first_entry", TABLE_FILL, 11, MemoryDisplacement)),
        only(Graphics, witnessed("entry_shadow_index_mask", TABLE_FILL, 21, Immediate)),
        only(Async, witnessed("entry_shadow_index_mask", TABLE_FILL, 19, Immediate)),
        only(Graphics, witnessed("entry_shadow_index_mask", TABLE_FILL, 67, Immediate)),
        only(Async, witnessed("entry_shadow_index_mask", TABLE_FILL, 92, Immediate)),
        only(Graphics, witnessed("entry_shadow_index_mask", TABLE_FILL, 109, Immediate)),
        only(Async, witnessed("entry_shadow_index_mask", TABLE_FILL, 65, Immediate)),
        only(Graphics, witnessed("entry_place_shift", TABLE_FILL, 32, Immediate)),
        only(Async, witnessed("entry_place_shift", TABLE_FILL, 30, Immediate)),
        only(Graphics, witnessed("entry_place_shift", TABLE_FILL, 76, Immediate)),
        only(Async, witnessed("entry_place_shift", TABLE_FILL, 104, Immediate)),
        only(Graphics, witnessed("entry_place_shift", TABLE_FILL, 115, Immediate)),
        only(Async, witnessed("entry_place_shift", TABLE_FILL, 71, Immediate)),
        only(Graphics, witnessed("entry_place_byte_mask", TABLE_FILL, 35, Immediate)),
        only(Async, witnessed("entry_place_byte_mask", TABLE_FILL, 33, Immediate)),
        only(Graphics, witnessed("entry_place_byte_mask", TABLE_FILL, 79, Immediate)),
        only(Async, witnessed("entry_place_byte_mask", TABLE_FILL, 106, Immediate)),
        only(Graphics, witnessed("entry_place_byte_mask", TABLE_FILL, 118, Immediate)),
        only(Async, witnessed("entry_place_byte_mask", TABLE_FILL, 74, Immediate)),
        only(Graphics, witnessed("entry_empty_kind_bit_field", TABLE_FILL, 17, Immediate)),
        only(Async, witnessed("entry_empty_kind_bit_field", TABLE_FILL, 14, Immediate)),
        only(Graphics, witnessed("entry_empty_kind_bit_field", TABLE_FILL, 97, Immediate)),
        only(Async, witnessed("entry_empty_kind_bit_field", TABLE_FILL, 60, Immediate)),
        only(Graphics, witnessed("entry_empty_kind_when_marked", TABLE_FILL, 18, Immediate)),
        only(Async, witnessed("entry_empty_kind_when_marked", TABLE_FILL, 15, Immediate)),
        only(Graphics, witnessed("entry_empty_kind_when_marked", TABLE_FILL, 98, Immediate)),
        only(Async, witnessed("entry_empty_kind_when_marked", TABLE_FILL, 61, Immediate)),
        only(Graphics, witnessed("fill_read_views_stepped", TABLE_FILL, 26, MemoryDisplacement)),
        only(Async, witnessed("fill_read_views_stepped", TABLE_FILL, 24, MemoryDisplacement)),
        only(Graphics, witnessed("fill_read_views_stepped", TABLE_FILL, 45, MemoryDisplacement)),
        only(Async, witnessed("fill_read_views_stepped", TABLE_FILL, 45, MemoryDisplacement)),
        only(Graphics, witnessed("fill_read_views_stepped", TABLE_FILL, 50, MemoryDisplacement)),
        only(Async, witnessed("fill_read_views_stepped", TABLE_FILL, 55, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("fill_read_view_element_counts_stepped", TABLE_FILL, 23, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("fill_read_view_element_counts_stepped", TABLE_FILL, 21, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("fill_read_view_element_counts_stepped", TABLE_FILL, 42, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("fill_read_view_element_counts_stepped", TABLE_FILL, 40, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("fill_written_views_stepped", TABLE_FILL, 110, MemoryDisplacement),
        ),
        only(Async, witnessed("fill_written_views_stepped", TABLE_FILL, 66, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("fill_constant_buffers_stepped", TABLE_FILL, 72, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("fill_constant_buffers_stepped", TABLE_FILL, 97, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("fill_constant_buffers_stepped", TABLE_FILL, 128, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("fill_constant_buffers_stepped", TABLE_FILL, 134, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("fill_constant_buffers_stepped", TABLE_FILL, 131, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("fill_constant_buffers_stepped", TABLE_FILL, 140, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("fill_constant_buffer_element_counts_stepped", TABLE_FILL, 69, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("fill_constant_buffer_element_counts_stepped", TABLE_FILL, 94, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("fill_constant_buffer_element_counts_stepped", TABLE_FILL, 125, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("fill_constant_buffer_element_counts_stepped", TABLE_FILL, 129, MemoryDisplacement),
        ),
        only(Graphics, witnessed("view_descriptor", TABLE_FILL, 30, Immediate)),
        only(Async, witnessed("view_descriptor", TABLE_FILL, 28, Immediate)),
        only(Graphics, witnessed("view_descriptor", TABLE_FILL, 113, Immediate)),
        only(Async, witnessed("view_descriptor", TABLE_FILL, 69, Immediate)),
        only(
            Graphics,
            witnessed("constant_buffer_descriptor", TABLE_FILL, 73, MemoryDisplacement),
        ),
        only(Async, witnessed("constant_buffer_descriptor", TABLE_FILL, 101, Immediate)),
        only(Graphics, witnessed("empty_read_view_descriptors", TABLE_FILL, 19, ReferencedData)),
        only(Async, witnessed("empty_read_view_descriptors", TABLE_FILL, 16, ReferencedData)),
        only(
            Graphics,
            witnessed("empty_written_view_descriptors", TABLE_FILL, 99, ReferencedData),
        ),
        only(Async, witnessed("empty_written_view_descriptors", TABLE_FILL, 62, ReferencedData)),
        only(
            Graphics,
            witnessed("empty_constant_buffer_descriptor", TABLE_FILL, 64, ReferencedData),
        ),
        only(Async, witnessed("empty_constant_buffer_descriptor", TABLE_FILL, 89, ReferencedData)),
        only(Async, witnessed("shared_buffer_object", BARRIER, 26, ReferencedData)),
        witnessed("shared_buffer_object_resource", APPEND, 80, MemoryDisplacement),
        // The indirect dispatch takes from the buffer it is handed the object its list knows the buffer
        // by, and adds where the buffer starts when its flags say it is a part of a larger one.
        only(
            Graphics,
            witnessed("counts_buffer_flags", DISPATCH_INDIRECT, 58, MemoryDisplacement),
        ),
        only(Async, witnessed("counts_buffer_flags", DISPATCH_INDIRECT, 48, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("counts_buffer_object", DISPATCH_INDIRECT, 59, MemoryDisplacement),
        ),
        only(Async, witnessed("counts_buffer_object", DISPATCH_INDIRECT, 49, MemoryDisplacement)),
        only(Graphics, witnessed("counts_buffer_part_flags", DISPATCH_INDIRECT, 60, Immediate)),
        only(Async, witnessed("counts_buffer_part_flags", DISPATCH_INDIRECT, 50, Immediate)),
        only(
            Graphics,
            witnessed("counts_buffer_part_start", DISPATCH_INDIRECT, 62, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("counts_buffer_part_start", DISPATCH_INDIRECT, 52, MemoryDisplacement),
        ),
        // The compute flush starts by comparing the pipeline of the context's bound program with the
        // one it flushed last.
        witnessed("bound_program", COMPUTE_FLUSH, 17, MemoryDisplacement),
        witnessed("program_compute_pipeline", COMPUTE_FLUSH, 18, MemoryDisplacement),
        // Its loop over the table banks counts from a start that is not zero, so every place it reads
        // through the counter stands in the code less that start (times the size of what is read).
        only(Graphics, witnessed("flush_bank_counter_start", COMPUTE_FLUSH, 53, Immediate)),
        only(Async, witnessed("flush_bank_counter_start", COMPUTE_FLUSH, 43, Immediate)),
        only(Graphics, witnessed("flush_bank_counter_end", COMPUTE_FLUSH, 102, Immediate)),
        only(Async, witnessed("flush_bank_counter_end", COMPUTE_FLUSH, 92, Immediate)),
        only(Graphics, witnessed("flush_table_parameter_none", COMPUTE_FLUSH, 56, Immediate)),
        only(Async, witnessed("flush_table_parameter_none", COMPUTE_FLUSH, 46, Immediate)),
        only(
            Graphics,
            witnessed("flush_table_parameters_biased", COMPUTE_FLUSH, 55, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("flush_table_parameters_biased", COMPUTE_FLUSH, 45, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("flush_table_parameters_biased", COMPUTE_FLUSH, 78, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("flush_table_parameters_biased", COMPUTE_FLUSH, 68, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("flush_table_layouts_biased", COMPUTE_FLUSH, 59, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("flush_table_layouts_biased", COMPUTE_FLUSH, 49, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("flush_prepared_tables_biased", COMPUTE_FLUSH, 60, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("flush_prepared_tables_biased", COMPUTE_FLUSH, 50, MemoryDisplacement),
        ),
        // The graphics kind also reads the first bank's parameter without the counter.
        only(
            Graphics,
            witnessed("program_table_parameters", COMPUTE_FLUSH, 51, MemoryDisplacement),
        ),
        only(Graphics, witnessed("compute_dirty", COMPUTE_FLUSH, 58, MemoryDisplacement)),
        only(Async, witnessed("compute_dirty", COMPUTE_FLUSH, 48, MemoryDisplacement)),
        // Then the root buffers the program reads, those it writes, and its constants: each a run of
        // parameters (first, count) in the program and the values in the context.
        only(
            Graphics,
            witnessed("program_read_buffer_count", COMPUTE_FLUSH, 121, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("program_read_buffer_count", COMPUTE_FLUSH, 111, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("program_read_buffer_count", COMPUTE_FLUSH, 144, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("program_read_buffer_count", COMPUTE_FLUSH, 134, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("program_read_buffer_first", COMPUTE_FLUSH, 125, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("program_read_buffer_first", COMPUTE_FLUSH, 115, MemoryDisplacement),
        ),
        only(Graphics, witnessed("read_buffers", COMPUTE_FLUSH, 126, MemoryDisplacement)),
        only(Async, witnessed("read_buffers", COMPUTE_FLUSH, 116, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("program_written_buffer_count", COMPUTE_FLUSH, 152, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("program_written_buffer_count", COMPUTE_FLUSH, 142, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("program_written_buffer_count", COMPUTE_FLUSH, 175, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("program_written_buffer_count", COMPUTE_FLUSH, 165, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("program_written_buffer_first", COMPUTE_FLUSH, 156, MemoryDisplacement),
        ),
        only(
            Async,
            witnessed("program_written_buffer_first", COMPUTE_FLUSH, 146, MemoryDisplacement),
        ),
        only(Graphics, witnessed("written_buffers", COMPUTE_FLUSH, 157, MemoryDisplacement)),
        only(Async, witnessed("written_buffers", COMPUTE_FLUSH, 147, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("program_constant_count", COMPUTE_FLUSH, 183, MemoryDisplacement),
        ),
        only(Async, witnessed("program_constant_count", COMPUTE_FLUSH, 173, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("program_constant_first", COMPUTE_FLUSH, 186, MemoryDisplacement),
        ),
        only(Async, witnessed("program_constant_first", COMPUTE_FLUSH, 176, MemoryDisplacement)),
        only(Graphics, witnessed("constants", COMPUTE_FLUSH, 188, MemoryDisplacement)),
        only(Async, witnessed("constants", COMPUTE_FLUSH, 178, MemoryDisplacement)),
        // The flush of a draw's arguments sends the same three sorts for the graphics program, from
        // places of their own: tables per bank, root buffers read and written, constants.
        only(
            Graphics,
            witnessed("draw_bound_program", DRAW_FLUSH_ARGUMENTS, 9, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_flush_bank_counter_start", DRAW_FLUSH_ARGUMENTS, 19, Immediate),
        ),
        only(
            Graphics,
            witnessed("draw_flush_bank_counter_end", DRAW_FLUSH_ARGUMENTS, 53, Immediate),
        ),
        only(
            Graphics,
            witnessed("draw_flush_table_parameter_none", DRAW_FLUSH_ARGUMENTS, 21, Immediate),
        ),
        only(
            Graphics,
            witnessed("draw_flush_table_parameters_biased", DRAW_FLUSH_ARGUMENTS, 20, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_flush_table_parameters_biased", DRAW_FLUSH_ARGUMENTS, 44, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_flush_table_layouts_biased", DRAW_FLUSH_ARGUMENTS, 23, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_flush_prepared_tables_biased", DRAW_FLUSH_ARGUMENTS, 24, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_program_read_buffer_count", DRAW_FLUSH_ARGUMENTS, 106, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_program_read_buffer_count", DRAW_FLUSH_ARGUMENTS, 119, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_program_read_buffer_first", DRAW_FLUSH_ARGUMENTS, 110, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_read_buffers", DRAW_FLUSH_ARGUMENTS, 111, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_program_written_buffer_count", DRAW_FLUSH_ARGUMENTS, 146, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_program_written_buffer_count", DRAW_FLUSH_ARGUMENTS, 165, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_program_written_buffer_first", DRAW_FLUSH_ARGUMENTS, 150, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_written_buffers", DRAW_FLUSH_ARGUMENTS, 151, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_program_constant_count", DRAW_FLUSH_ARGUMENTS, 185, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_program_constant_first", DRAW_FLUSH_ARGUMENTS, 188, MemoryDisplacement),
        ),
        only(Graphics, witnessed("draw_constants", DRAW_FLUSH_ARGUMENTS, 190, Immediate)),
        // A draw is left out while no pipeline has been set on the list: the draw functions look at
        // the pipeline the context set last.
        // What the compute flush reads of the context.
        witnessed("list", COMPUTE_FLUSH, 9, MemoryDisplacement),
        witnessed("list_block", COMPUTE_FLUSH, 11, MemoryDisplacement),
        only(Async, witnessed("layout_slot_count", COMPUTE_FLUSH, 57, MemoryDisplacement)),
        only(Graphics, witnessed("layout_slot_count", COMPUTE_FLUSH, 67, MemoryDisplacement)),
        only(Async, witnessed("table_heap_start", COMPUTE_FLUSH, 66, ReferencedData)),
        only(Graphics, witnessed("table_heap_start", COMPUTE_FLUSH, 76, ReferencedData)),
        // What the dispatch function does before its flush: the changes it calls the context's owner
        // back for, and the callback with its argument and the counter raised around it.
        only(Async, witnessed("compute_dirty", DISPATCH_FUNCTION, 17, MemoryDisplacement)),
        only(Graphics, witnessed("compute_dirty", DISPATCH_FUNCTION, 52, MemoryDisplacement)),
        only(Async, witnessed("callback_changes", DISPATCH_FUNCTION, 18, Immediate)),
        only(Async, witnessed("callback", DISPATCH_FUNCTION, 21, MemoryDisplacement)),
        only(Async, witnessed("callback_counter", DISPATCH_FUNCTION, 24, MemoryDisplacement)),
        only(Async, witnessed("callback_counter_step", DISPATCH_FUNCTION, 26, MemoryDisplacement)),
        only(Async, witnessed("callback_argument", DISPATCH_FUNCTION, 32, MemoryDisplacement)),
        only(Graphics, witnessed("callback_changes", DISPATCH_FUNCTION, 21, Immediate)),
        only(Graphics, witnessed("callback", DISPATCH_FUNCTION, 30, MemoryDisplacement)),
        only(Graphics, witnessed("callback_counter", DISPATCH_FUNCTION, 33, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("callback_counter_step", DISPATCH_FUNCTION, 35, MemoryDisplacement),
        ),
        only(Graphics, witnessed("callback_argument", DISPATCH_FUNCTION, 41, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("opening_noted_together", DISPATCH_FUNCTION, 19, MemoryDisplacement),
        ),
        only(Graphics, witnessed("opening_spread_masks", DISPATCH_FUNCTION, 22, ReferencedData)),
        only(Graphics, witnessed("opening_kept_words", DISPATCH_FUNCTION, 23, MemoryDisplacement)),
        // On a graphics context the compute flush leaves the pipeline to some programs, and after a
        // new pipeline notes all state of the draws to go again.
        only(Graphics, witnessed("flush_draw_changed", COMPUTE_FLUSH, 39, MemoryDisplacement)),
        only(Graphics, witnessed("last_set_pipeline", INDEXED_DRAW, 83, MemoryDisplacement)),
        // What the flush of a draw's state reads, part by part in the game's order.
        // The kind of primitive; two kinds go to the list as triangles.
        only(Graphics, witnessed("primitive_type", DRAW_FLUSH, 19, MemoryDisplacement)),
        only(Graphics, witnessed("primitive_polygon", DRAW_FLUSH, 25, Immediate)),
        only(Graphics, witnessed("primitive_quads", DRAW_FLUSH, 27, Immediate)),
        // The shading rate: one word that holds the rate and, in bit fields, its two combiners.
        only(Graphics, witnessed("draw_shading_rate", DRAW_FLUSH, 44, MemoryDisplacement)),
        // The pipeline: an object the context was given, or one looked up by a key of the state.
        only(Graphics, witnessed("draw_pipeline_object", DRAW_FLUSH, 71, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("draw_flush_last_pipeline_object", DRAW_FLUSH, 75, MemoryDisplacement),
        ),
        only(Graphics, witnessed("draw_pipeline_awaited", DRAW_FLUSH, 79, MemoryDisplacement)),
        only(Graphics, witnessed("draw_pipeline_awaited_value", DRAW_FLUSH, 79, Immediate)),
        only(Graphics, witnessed("pipeline_object_ready", DRAW_FLUSH, 82, MemoryDisplacement)),
        only(Graphics, witnessed("pipeline_object_pipeline", DRAW_FLUSH, 88, MemoryDisplacement)),
        only(Graphics, witnessed("last_set_pipeline", DRAW_FLUSH, 89, MemoryDisplacement)),
        // The key the flush makes on its stack for `pipeline_by_key`: where each part comes
        // from in the context and where it goes in the key. The first parts are placed from
        // the stack pointer, the last three from the key's start.
        only(Graphics, witnessed("draw_key_first_words", DRAW_FLUSH, 93, MemoryDisplacement)),
        only(Graphics, witnessed("draw_key_first_words_order", DRAW_FLUSH, 93, Immediate)),
        only(Graphics, witnessed("draw_key_target_formats", DRAW_FLUSH, 94, MemoryDisplacement)),
        only(Graphics, witnessed("draw_key_on_stack", DRAW_FLUSH, 96, MemoryDisplacement)),
        only(Graphics, witnessed("draw_key_blend_state", DRAW_FLUSH, 97, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("draw_key_blend_state_on_stack", DRAW_FLUSH, 98, MemoryDisplacement),
        ),
        only(Graphics, witnessed("draw_key_depth_state", DRAW_FLUSH, 99, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("draw_key_depth_state_on_stack", DRAW_FLUSH, 100, MemoryDisplacement),
        ),
        only(Graphics, witnessed("draw_key_raster_state", DRAW_FLUSH, 101, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("draw_key_raster_state_on_stack", DRAW_FLUSH, 102, MemoryDisplacement),
        ),
        only(Graphics, witnessed("draw_key_masked_byte", DRAW_FLUSH, 103, MemoryDisplacement)),
        only(Graphics, witnessed("draw_key_masked_byte_mask", DRAW_FLUSH, 104, Immediate)),
        only(
            Graphics,
            witnessed("draw_key_masked_byte_on_stack", DRAW_FLUSH, 105, MemoryDisplacement),
        ),
        only(Graphics, witnessed("draw_key_primitive", DRAW_FLUSH, 106, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("draw_key_primitive_class_in_key", DRAW_FLUSH, 122, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_key_first_formats_in_key", DRAW_FLUSH, 124, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_key_last_format_in_context", DRAW_FLUSH, 125, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("draw_key_last_format_in_key", DRAW_FLUSH, 126, MemoryDisplacement),
        ),
        only(Graphics, witnessed("draw_key_waits", DRAW_FLUSH, 127, MemoryDisplacement)),
        // The class of primitive in the key is made by comparisons; their constants, in the
        // order of the code (`crate::render::pipeline_key` holds the rule and checks them).
        only(
            Graphics,
            witnessed("draw_key_primitive_class_of_the_first", DRAW_FLUSH, 95, Immediate),
        ),
        only(Graphics, witnessed("draw_key_primitive_first", DRAW_FLUSH, 107, Immediate)),
        only(
            Graphics,
            witnessed("draw_key_primitive_class_of_the_pair", DRAW_FLUSH, 110, Immediate),
        ),
        only(Graphics, witnessed("draw_key_primitive_pair_mask", DRAW_FLUSH, 111, Immediate)),
        only(Graphics, witnessed("draw_key_primitive_pair", DRAW_FLUSH, 112, Immediate)),
        only(
            Graphics,
            witnessed("draw_key_primitive_class_of_the_one", DRAW_FLUSH, 114, Immediate),
        ),
        only(Graphics, witnessed("draw_key_primitive_one", DRAW_FLUSH, 115, Immediate)),
        only(Graphics, witnessed("draw_key_primitive_limit", DRAW_FLUSH, 117, Immediate)),
        only(
            Graphics,
            witnessed("draw_key_primitive_class_below_the_limit", DRAW_FLUSH, 118, Immediate),
        ),
        only(
            Graphics,
            witnessed("draw_key_primitive_class_from_the_limit", DRAW_FLUSH, 119, Immediate),
        ),
        only(Graphics, witnessed("draw_sample_mask", DRAW_FLUSH, 150, MemoryDisplacement)),
        // The index buffer and the vertex buffers: buffers of sga, of which the list is told the
        // address, the size (element count times element size) and the element size or the stride.
        only(Graphics, witnessed("draw_index_buffer", DRAW_FLUSH, 174, MemoryDisplacement)),
        only(Graphics, witnessed("buffer_address", DRAW_FLUSH, 177, MemoryDisplacement)),
        only(Graphics, witnessed("buffer_element_size_word", DRAW_FLUSH, 179, MemoryDisplacement)),
        only(Graphics, witnessed("buffer_element_count", DRAW_FLUSH, 180, MemoryDisplacement)),
        only(Graphics, witnessed("buffer_element_size_bits", DRAW_FLUSH, 181, Immediate)),
        only(Graphics, witnessed("draw_vertex_buffer_count", DRAW_FLUSH, 211, MemoryDisplacement)),
        only(Graphics, witnessed("draw_vertex_buffers", DRAW_FLUSH, 216, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("draw_vertex_buffer_strides_and_offsets", DRAW_FLUSH, 219, MemoryDisplacement),
        ),
        only(Graphics, witnessed("vertex_buffer_offset_shift", DRAW_FLUSH, 224, Immediate)),
        // Stencil reference, sample mask, blend factor.
        only(Graphics, witnessed("draw_stencil_reference", DRAW_FLUSH, 249, MemoryDisplacement)),
        only(Graphics, witnessed("draw_sample_mask", DRAW_FLUSH, 264, MemoryDisplacement)),
        only(Graphics, witnessed("draw_blend_factor", DRAW_FLUSH, 280, MemoryDisplacement)),
        // The targets (the layer leaves a flush with these changes to the game), then the depth bounds:
        // those the context was told if its depth state tests them, else the widest.
        only(Graphics, witnessed("draw_depth_state_number", DRAW_FLUSH, 790, MemoryDisplacement)),
        only(Graphics, witnessed("depth_states", DRAW_FLUSH, 791, ReferencedData)),
        only(Graphics, witnessed("depth_states_first", DRAW_FLUSH, 792, MemoryDisplacement)),
        only(Graphics, witnessed("depth_state_tests_bounds", DRAW_FLUSH, 793, MemoryDisplacement)),
        only(Graphics, witnessed("draw_depth_bounds", DRAW_FLUSH, 795, MemoryDisplacement)),
        only(Graphics, witnessed("draw_targets_set_bit", DRAW_FLUSH, 798, Immediate)),
        // Scissor (cut to the viewport) and viewport.
        only(Graphics, witnessed("draw_viewport", DRAW_FLUSH, 815, MemoryDisplacement)),
        only(Graphics, witnessed("draw_scissor", DRAW_FLUSH, 817, MemoryDisplacement)),
        only(Graphics, witnessed("draw_viewport", DRAW_FLUSH, 840, MemoryDisplacement)),
        // The flush of a draw's arguments: which changes bring a bank's table, the buffers and the
        // constants; it looks at the count of slots of a layout, and adds the heap's start as the
        // compute flush does.
        only(
            Graphics,
            witnessed("draw_layout_slot_count", DRAW_FLUSH_ARGUMENTS, 31, MemoryDisplacement),
        ),
        only(Graphics, witnessed("table_heap_start", DRAW_FLUSH_ARGUMENTS, 42, ReferencedData)),
        // What a draw function does around its flush: the note that barriers were gathered.
        only(Graphics, witnessed("draw_barriers_noted", INDEXED_DRAW, 81, MemoryDisplacement)),
        only(Graphics, witnessed("draw_barriers_noted_value", INDEXED_DRAW, 81, Immediate)),
        // A draw without indices looks at the kind of primitive the context was told, and draws two
        // kinds through index lists of the game.
        only(Graphics, witnessed("primitive_type", DRAW_OF_VERTICES, 20, MemoryDisplacement)),
        only(Graphics, witnessed("primitive_polygon", DRAW_OF_VERTICES, 21, Immediate)),
        only(Graphics, witnessed("primitive_quads", DRAW_OF_VERTICES, 23, Immediate)),
        // The two index lists: words of the image that hold a buffer of sga each, which the
        // function puts in place of the context's index buffer for its one draw.
        // The prepared states of the game: a store each for raster and for depth-stencil states,
        // with compact descriptions in line that the function for a variant of a pipeline copies
        // out, by the number its key holds. A pipeline object holds such a key.
        only(Graphics, witnessed("raster_states", PIPELINE_DERIVE, 105, ReferencedData)),
        only(Graphics, witnessed("key_raster_state", PIPELINE_DERIVE, 108, MemoryDisplacement)),
        only(Graphics, witnessed("raster_state_shift", PIPELINE_DERIVE, 112, Immediate)),
        only(
            Graphics,
            witnessed("raster_states_compact", PIPELINE_DERIVE, 115, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("raster_states_compact_floats", PIPELINE_DERIVE, 121, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("raster_states_compact_depth_clip", PIPELINE_DERIVE, 116, MemoryDisplacement),
        ),
        only(Graphics, witnessed("depth_stencil_states", PIPELINE_DERIVE, 134, ReferencedData)),
        only(
            Graphics,
            witnessed("key_depth_stencil_state", PIPELINE_DERIVE, 136, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("depth_stencil_state_multiple", PIPELINE_DERIVE, 140, IndexMultiple),
        ),
        only(
            Graphics,
            witnessed("depth_stencil_states_compact", PIPELINE_DERIVE, 141, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("depth_stencil_state_compare_and_stencil", PIPELINE_DERIVE, 143, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("depth_stencil_state_faces", PIPELINE_DERIVE, 144, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("depth_stencil_state_write", PIPELINE_DERIVE, 147, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("depth_stencil_state_read_mask", PIPELINE_DERIVE, 148, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("depth_stencil_state_write_mask", PIPELINE_DERIVE, 149, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("pipeline_object_key", PIPELINE_OF_AN_OBJECT, 12, MemoryDisplacement),
        ),
        only(Graphics, witnessed("quads_index_list", DRAW_OF_VERTICES, 27, ReferencedData)),
        only(Graphics, witnessed("polygon_index_list", DRAW_OF_VERTICES, 81, ReferencedData)),
        // The buffer of records the game fills itself: a record is named by its address, from which
        // the function takes the start of the buffer's memory, and the buffer by its object.
        only(
            Graphics,
            witnessed("shared_records_memory_start", MESH_DRAW_OF_SHARED_RECORD, 68, ReferencedData),
        ),
        only(
            Graphics,
            witnessed("shared_records_object", MESH_DRAW_OF_SHARED_RECORD, 69, ReferencedData),
        ),
        // What the records of an indirect draw name (`crate::render::record_signatures`). The two
        // functions of a pair are one code but for the signature each hands its list, and
        // discovery gives the names of a pair to its two places in no order that means anything:
        // what a place draws is told by its signature alone. Where the game starts its device it
        // makes the signatures one after the other, each from a description stored in one move
        // (bytes of a record, one argument): of draws, then of indexed draws.
        only(
            Graphics,
            witnessed("record_signature_handed_on_by_draw_indirect_a", DRAW_OF_RECORD, 88, ReferencedData),
        ),
        only(
            Graphics,
            witnessed(
                "record_signature_handed_on_by_draw_indexed_indirect_a",
                INDEXED_DRAW_OF_RECORD,
                88,
                ReferencedData,
            ),
        ),
        only(
            Graphics,
            witnessed(
                "record_signature_handed_on_by_draw_indirect_b",
                DRAW_OF_SHARED_RECORD,
                83,
                ReferencedData,
            ),
        ),
        only(
            Graphics,
            witnessed(
                "record_signature_handed_on_by_draw_indexed_indirect_b",
                INDEXED_DRAW_OF_SHARED_RECORD,
                83,
                ReferencedData,
            ),
        ),
        only(Graphics, witnessed("draw_record_description", DEVICE_START, 866, Immediate)),
        only(Graphics, witnessed("indexed_draw_record_description", DEVICE_START, 869, Immediate)),
        only(Graphics, witnessed("draw_record_signature", DEVICE_START, 895, ReferencedData)),
        only(
            Graphics,
            witnessed("indexed_draw_record_signature", DEVICE_START, 907, ReferencedData),
        ),
        // The render targets a context has bound (`crate::render::targets`).
        // The byte that says shaders read the bound depth target. The answer key calls the same place
        // `depth_read_only`, which it is not; the layer reads this name.
        only(Graphics, witnessed("depth_read_by_shaders", DRAW_FLUSH, 715, MemoryDisplacement)),
        only(Graphics, witnessed("depth_read_by_shaders", SET_DEPTH, 5, MemoryDisplacement)),
        only(Graphics, witnessed("target_colour_view_count", DRAW_FLUSH, 289, MemoryDisplacement)),
        only(Graphics, witnessed("target_colour_view_count", CLEAR, 9, MemoryDisplacement)),
        only(Graphics, witnessed("target_colour_view_count", SET_COLOURS, 13, MemoryDisplacement)),
        only(Graphics, witnessed("target_colour_slot_count", SET_COLOURS, 77, Immediate)),
        // The word the game hands the host to name a view as a target: the flush copies it from each
        // colour view into the row of views it sets, and from the depth view.
        only(Graphics, witnessed("target_view_of_the_host", DRAW_FLUSH, 299, MemoryDisplacement)),
        only(Graphics, witnessed("target_view_of_the_host", DRAW_FLUSH, 732, MemoryDisplacement)),
        only(Graphics, witnessed("target_view_resource", DRAW_FLUSH, 302, MemoryDisplacement)),
        only(Graphics, witnessed("target_view_resource", DRAW_FLUSH, 733, MemoryDisplacement)),
        only(Graphics, witnessed("target_view_parts", DRAW_FLUSH, 304, MemoryDisplacement)),
        only(Graphics, witnessed("target_view_parts", DRAW_FLUSH, 735, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("target_view_parts_last_word", DRAW_FLUSH, 301, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("target_view_parts_last_word", DRAW_FLUSH, 737, MemoryDisplacement),
        ),
        only(Graphics, witnessed("target_view_parts_last_word", CLEAR, 27, MemoryDisplacement)),
        only(Graphics, witnessed("target_view_flags", DRAW_FLUSH, 714, MemoryDisplacement)),
        only(Graphics, witnessed("target_view_stencil_read_only_bit", DRAW_FLUSH, 719, Immediate)),
        only(
            Graphics,
            witnessed("target_view_stencil_read_only_bit", DRAW_FLUSH, 1313, Immediate),
        ),
        only(Graphics, witnessed("target_view_depth_read_only_bit", DRAW_FLUSH, 1316, Immediate)),
        only(Graphics, witnessed("target_view_read_only_bits", DRAW_FLUSH, 724, Immediate)),
        // The format a target view was made with: both functions that take new targets copy the
        // byte from the view into the context, the colours' one into the formats of the draw's key.
        only(Graphics, witnessed("target_view_format", SET_COLOURS, 70, MemoryDisplacement)),
        only(Graphics, witnessed("target_view_format", SET_DEPTH, 16, MemoryDisplacement)),
        only(Graphics, witnessed("draw_key_target_formats", SET_COLOURS, 71, MemoryDisplacement)),
        // Resources, views, sga's state per part and copies (`crate::resources`). All of this code exists
        // once for both kinds of context (the two methods have a copy per kind; the graphics one is read).
        // A resource: the word that tells a texture from a buffer, as the copy tests it.
        only(Graphics, witnessed("resource_kind_word", COPY_BODY, 30, MemoryDisplacement)),
        only(Graphics, witnessed("resource_kind_bits", COPY_BODY, 31, Immediate)),
        only(Graphics, witnessed("resource_kind_bits_of_a_texture", COPY_BODY, 32, Immediate)),
        // What both creating functions read first, and what they write when the memory is known.
        only(Graphics, witnessed("resource_usage", BUFFER_CREATE, 8, MemoryDisplacement)),
        only(Graphics, witnessed("resource_usage", TEXTURE_CREATE, 8, MemoryDisplacement)),
        only(Graphics, witnessed("resource_memory", BUFFER_CREATE, 96, MemoryDisplacement)),
        only(Graphics, witnessed("resource_memory", TEXTURE_CREATE, 21, MemoryDisplacement)),
        only(Graphics, witnessed("resource_tracking_number", CLEAR, 34, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("resource_tracking_number", TEXTURE_CREATE, 47, MemoryDisplacement),
        ),
        // The object the copy hands the list for a resource; a texture made around a given one.
        only(
            Graphics,
            witnessed("resource_object_of_the_host", COPY_BODY, 27, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("resource_object_of_the_host", TEXTURE_CREATE, 27, MemoryDisplacement),
        ),
        only(Graphics, witnessed("buffer_usage_of_constants", BUFFER_CREATE, 13, Immediate)),
        // A texture: where its description starts, and the description as the describing function
        // reads it.
        only(Graphics, witnessed("texture_description", TEXTURE_CREATE, 45, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("texture_description_kind", TEXTURE_DESCRIBE, 7, MemoryDisplacement),
        ),
        only(Graphics, witnessed("texture_kind_of_a_volume", TEXTURE_DESCRIBE, 10, Immediate)),
        only(
            Graphics,
            witnessed("texture_description_sample_mode", TEXTURE_DESCRIBE, 12, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("sample_count_powers_last_index", TEXTURE_DESCRIBE, 15, Immediate),
        ),
        only(Graphics, witnessed("sample_count_powers", TEXTURE_DESCRIBE, 18, ReferencedData)),
        only(
            Graphics,
            witnessed("texture_description_depth_or_layer_count", TEXTURE_DESCRIBE, 23, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("texture_description_height", TEXTURE_DESCRIBE, 24, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("texture_description_width", TEXTURE_DESCRIBE, 27, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("texture_description_mip_count", TEXTURE_DESCRIBE, 28, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("texture_description_format", TEXTURE_DESCRIBE, 29, MemoryDisplacement),
        ),
        // The two formats the clear lets a stencil clear through for.
        only(Graphics, witnessed("format_with_stencil_first", CLEAR, 305, Immediate)),
        only(Graphics, witnessed("format_with_stencil_second", CLEAR, 307, Immediate)),
        // Views: a bound colour target in the clear, and the views the state methods take.
        only(Graphics, witnessed("target_view_resource", CLEAR, 28, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("target_view_resource", STATE_BY_TARGET_VIEW, 3, MemoryDisplacement),
        ),
        only(Graphics, witnessed("target_view_parts", CLEAR, 30, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("target_view_parts", STATE_BY_TARGET_VIEW, 14, MemoryDisplacement),
        ),
        only(Graphics, witnessed("read_view_resource", STATE_BY_READ_VIEW, 5, MemoryDisplacement)),
        only(Graphics, witnessed("read_view_parts", STATE_BY_READ_VIEW, 17, MemoryDisplacement)),
        // The maker of a view programs write on a texture (view, texture, description). Of the
        // description: the format (none means the texture's own), the plane, the mip, and for a
        // texture of layers the first layer with the count behind it. Then the three formats
        // of numbers the maker itself gives a view on a plane of a depth format: the first
        // plane of a depth of 16 bits (with or without stencil), the first plane of a depth of
        // floats (the same), and the stencil plane of either format with stencil.
        // The game's tables of streamed textures (`resources/streamed_textures.rs`): the files, their records,
        // the slots and the classes, each read where one of four functions of the game uses it.
        only(
            Graphics,
            witnessed("streamed_file_count", STREAMED_TEXTURES_LET_GO, 6, ReferencedData),
        ),
        only(Graphics, witnessed("streamed_files", STREAMED_TEXTURES_LET_GO, 9, ReferencedData)),
        only(
            Graphics,
            witnessed("streamed_file_pointer_byte_count", STREAMED_TEXTURES_LET_GO, 10, IndexMultiple),
        ),
        only(
            Graphics,
            witnessed("streamed_file_record_count", STREAMED_TEXTURES_LET_GO, 11, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_file_records", STREAMED_TEXTURES_LET_GO, 16, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_record_slot", STREAMED_TEXTURES_LET_GO, 17, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_record_byte_count", STREAMED_TEXTURES_LET_GO, 17, IndexMultiple),
        ),
        only(Graphics, witnessed("ended_structures_lists", RAY_STRUCTURES_END, 7, ReferencedData)),
        only(
            Graphics,
            witnessed("ended_structures_list_byte_count_power", RAY_STRUCTURES_END, 8, Immediate),
        ),
        only(
            Graphics,
            witnessed("ended_structures_list_count", RAY_STRUCTURES_END, 9, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("ended_structures_list_entries", RAY_STRUCTURES_END, 13, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("ended_structure_as_built", RAY_STRUCTURES_END, 17, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("ended_structure_compacted", RAY_STRUCTURES_END, 26, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("ended_structure_byte_count", RAY_STRUCTURES_END, 54, Immediate),
        ),
        only(Graphics, witnessed("streamed_slots", STREAMED_TEXTURES_LET_GO, 14, ReferencedData)),
        only(
            Graphics,
            witnessed("streamed_slot_byte_count_power", STREAMED_TEXTURES_LET_GO, 18, Immediate),
        ),
        only(
            Graphics,
            witnessed("streamed_slot_texture", STREAMED_TEXTURES_LET_GO, 19, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_slot_level_count_first", STREAMED_TEXTURE_BIND, 6, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_slot_level_count_second", STREAMED_TEXTURE_BIND, 7, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_record_key", STREAMED_TEXTURE_MAKE, 29, MemoryDisplacement),
        ),
        only(Graphics, witnessed("streamed_classes", STREAMED_TEXTURE_MAKE, 26, ReferencedData)),
        only(Graphics, witnessed("streamed_class_of_a_key", STREAMED_TEXTURE_MAKE, 30, Immediate)),
        only(
            Graphics,
            witnessed("streamed_class_byte_count", STREAMED_TEXTURE_MAKE, 31, Immediate),
        ),
        only(
            Graphics,
            witnessed("streamed_class_description", STREAMED_TEXTURE_MAKE, 32, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_class_level_word", STREAMED_LEVELS_MEMORY, 28, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_class_level_count_bits", STREAMED_LEVELS_MEMORY, 35, Immediate),
        ),
        only(
            Graphics,
            witnessed("streamed_class_key", STREAMED_LEVELS_MEMORY, 36, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_class_key_with_a_level_more", STREAMED_LEVELS_MEMORY, 36, Immediate),
        ),
        only(
            Graphics,
            witnessed("streamed_class_level_pages", STREAMED_LEVELS_MEMORY, 52, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_class_level_pages_byte_count", STREAMED_LEVELS_MEMORY, 52, IndexMultiple),
        ),
        only(
            Graphics,
            witnessed("streamed_page_byte_count_power", STREAMED_LEVELS_MEMORY, 49, Immediate),
        ),
        // The calls a streamed texture's view changes at (`live/streamed_texture_calls.rs`): the
        // function that writes a view from a level asks first whether the texture has memory, and
        // the one that writes the view again takes the texture from the view and knows one number
        // of a level as "the last".
        only(
            Graphics,
            witnessed("streamed_texture_byte_count", STREAMED_VIEW_FROM_LEVEL, 5, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_view_texture", STREAMED_VIEW_REWRITE, 6, MemoryDisplacement),
        ),
        // The record of a streamed texture's view, for the entry of ours at the same record
        // (`live/streamed_textures_of_the_layer.rs`, `live/streamed_textures_answered.rs`): the function that writes a view from a level
        // takes the view the texture keeps, and where the texture has no memory it takes the
        // address of the view's record to copy "nothing" there.
        only(
            Graphics,
            witnessed("streamed_texture_view", STREAMED_VIEW_FROM_LEVEL, 4, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_view_record", STREAMED_VIEW_FROM_LEVEL, 17, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("streamed_view_level_meaning_the_last", STREAMED_VIEW_REWRITE, 10, Immediate),
        ),
        // The number of the order that leaves the components as the texture has them: the
        // rewrite holds its third word against it before it makes any other order.
        only(
            Graphics,
            witnessed("streamed_view_order_of_the_texture", STREAMED_VIEW_REWRITE, 13, Immediate),
        ),
        // How the levels of a texture lie in its memory: the describing function reads a byte of
        // flags of the description and tests two of its bits before it says the mode.
        only(
            Graphics,
            witnessed("texture_description_layout_flags", TEXTURE_DESCRIBE, 117, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("texture_layout_flag_of_no_mode_said", TEXTURE_DESCRIBE, 118, Immediate),
        ),
        only(
            Graphics,
            witnessed("texture_layout_flag_of_large_blocks", TEXTURE_DESCRIBE, 120, Immediate),
        ),
        // Without either bit the mode is a byte of the description: the console's number, or
        // one value that leaves the choice to the console's library. The function holds the
        // byte against that value before it asks the library, and writes the mode it keeps
        // with a mark; for large blocks it writes one number with that mark.
        only(
            Graphics,
            witnessed("texture_description_mode", TEXTURE_DESCRIBE, 101, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("texture_mode_left_to_the_library", TEXTURE_DESCRIBE, 124, Immediate),
        ),
        only(
            Graphics,
            witnessed("texture_layout_mark_of_a_mode", TEXTURE_DESCRIBE, 127, Immediate),
        ),
        only(
            Graphics,
            witnessed("texture_layout_of_large_blocks", TEXTURE_DESCRIBE, 149, Immediate),
        ),
        only(
            Graphics,
            witnessed("written_view_description_format", WRITTEN_VIEW_MAKE, 5, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("written_view_description_plane", WRITTEN_VIEW_MAKE, 12, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("written_view_description_mip", WRITTEN_VIEW_MAKE, 43, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("written_view_description_mip", WRITTEN_VIEW_MAKE, 68, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("written_view_description_mip", WRITTEN_VIEW_MAKE, 78, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("written_view_description_mip", WRITTEN_VIEW_MAKE, 88, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("written_view_description_layers", WRITTEN_VIEW_MAKE, 90, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("written_view_record", WRITTEN_VIEW_MAKE, 54, MemoryDisplacement),
        ),
        // The record of a lock for the CPU keeps its resource where the opening first reads it.
        only(Graphics, witnessed("cpu_lock_resource", RESOURCE_LOCK_OPEN, 9, MemoryDisplacement)),
        // A player of a video, where the function that flushes its planes reads it: whether the
        // decoder has planes of its own, the state and the one in which frames are decoded, the
        // set of planes decoded into last, and the textures of all sets.
        only(
            Graphics,
            witnessed("video_player_planes_not_in_textures", VIDEO_PLANES_FLUSH, 4, MemoryDisplacement),
        ),
        only(Graphics, witnessed("video_player_state", VIDEO_PLANES_FLUSH, 6, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("video_player_state_of_playing", VIDEO_PLANES_FLUSH, 8, Immediate),
        ),
        only(
            Graphics,
            witnessed("video_player_set_decoded_into", VIDEO_PLANES_FLUSH, 10, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("video_player_textures", VIDEO_PLANES_FLUSH, 16, MemoryDisplacement),
        ),
        only(Graphics, witnessed("written_view_first_plane", WRITTEN_VIEW_MAKE, 14, Immediate)),
        only(Graphics, witnessed("written_view_stencil_plane", WRITTEN_VIEW_MAKE, 27, Immediate)),
        only(Graphics, witnessed("written_view_stencil_plane", WRITTEN_VIEW_MAKE, 46, Immediate)),
        only(Graphics, witnessed("written_view_stencil_plane", WRITTEN_VIEW_MAKE, 93, Immediate)),
        only(
            Graphics,
            witnessed("written_view_depth_of_16_bits", WRITTEN_VIEW_MAKE, 11, Immediate),
        ),
        only(
            Graphics,
            witnessed("written_view_depth_of_16_bits_with_stencil", WRITTEN_VIEW_MAKE, 30, Immediate),
        ),
        only(
            Graphics,
            witnessed("written_view_numbers_of_16_bits", WRITTEN_VIEW_MAKE, 63, Immediate),
        ),
        only(
            Graphics,
            witnessed("written_view_depth_of_floats", WRITTEN_VIEW_MAKE, 18, Immediate),
        ),
        only(
            Graphics,
            witnessed("written_view_depth_of_floats_with_stencil", WRITTEN_VIEW_MAKE, 22, Immediate),
        ),
        only(
            Graphics,
            witnessed("written_view_numbers_of_floats", WRITTEN_VIEW_MAKE, 81, Immediate),
        ),
        only(
            Graphics,
            witnessed("written_view_numbers_of_stencil", WRITTEN_VIEW_MAKE, 83, Immediate),
        ),
        // sga's record per tracked resource, as the clear finds a state and a clear value in it.
        only(Graphics, witnessed("tracking_record_count", CLEAR, 36, ReferencedData)),
        only(Graphics, witnessed("tracking_records", CLEAR, 45, ReferencedData)),
        only(
            Graphics,
            witnessed("tracking_records_entry_of_number_zero", CLEAR, 46, MemoryDisplacement),
        ),
        only(Graphics, witnessed("tracking_record_part_count", CLEAR, 49, MemoryDisplacement)),
        only(Graphics, witnessed("tracking_record_states", CLEAR, 129, MemoryDisplacement)),
        only(Graphics, witnessed("tracking_record_states", CLEAR, 245, MemoryDisplacement)),
        // Which records have a clear value: the usages the function that makes a record adds the bytes
        // of one for.
        only(
            Graphics,
            witnessed("tracking_record_usages_with_a_clear_value", RECORD_MAKE, 49, Immediate),
        ),
        // A texture that is plain memory for the CPU: the test where a texture is made, and the kind of
        // plain memory asked of the host for it.
        only(
            Graphics,
            witnessed("texture_usage_for_the_cpu_alone", TEXTURE_CREATE, 31, Immediate),
        ),
        only(Graphics, witnessed("texture_usage_bit_for_the_cpu", TEXTURE_CREATE, 33, Immediate)),
        // Which case the function that makes a texture took (`resources::texture_origin`): a ready
        // resource in what is handed in, and the two flags of the texture it tests on its way.
        only(
            Graphics,
            witnessed("texture_given_ready_resource", TEXTURE_CREATE, 22, MemoryDisplacement),
        ),
        // The memory handed in, where the function takes it to place the texture in.
        only(Graphics, witnessed("texture_given_memory", TEXTURE_CREATE, 208, MemoryDisplacement)),
        only(Graphics, witnessed("texture_flags", TEXTURE_CREATE, 44, MemoryDisplacement)),
        only(Graphics, witnessed("texture_flags", TEXTURE_CREATE, 204, MemoryDisplacement)),
        only(Graphics, witnessed("texture_flag_placed_at_once", TEXTURE_CREATE, 44, Immediate)),
        only(Graphics, witnessed("texture_flag_own_allocation", TEXTURE_CREATE, 204, Immediate)),
        // The textures a texture shares memory with (`resources::texture_sharing`): where the
        // function that builds a barrier finds their node, tells its tag and reads their count,
        // and the bit of the texture at which it does not look for a node at all.
        only(
            Graphics,
            witnessed("texture_sharers_not_asked_byte", BARRIER_BUILD, 125, MemoryDisplacement),
        ),
        only(Graphics, witnessed("texture_sharers_not_asked_bit", BARRIER_BUILD, 125, Immediate)),
        only(
            Graphics,
            witnessed("texture_sharers_node_tag_word", BARRIER_BUILD, 130, MemoryDisplacement),
        ),
        only(Graphics, witnessed("texture_sharers_node", BARRIER_BUILD, 127, MemoryDisplacement)),
        only(Graphics, witnessed("texture_sharers_node_tag_bits", BARRIER_BUILD, 132, Immediate)),
        only(Graphics, witnessed("texture_sharers_node_tag", BARRIER_BUILD, 133, Immediate)),
        only(Graphics, witnessed("texture_sharers_count", BARRIER_BUILD, 135, MemoryDisplacement)),
        // The bits of the usage word said to the console: the control word of the instruction
        // that cuts them out where a texture is described.
        only(
            Graphics,
            witnessed("texture_usage_bits_for_the_gpu", TEXTURE_DESCRIBE, 36, Immediate),
        ),
        only(
            Graphics,
            witnessed("resource_memory_kind_word", TEXTURE_CREATE, 37, MemoryDisplacement),
        ),
        only(Graphics, witnessed("resource_memory_kind_shift", TEXTURE_CREATE, 39, Immediate)),
        // The making of a buffer sets one bit once it has taken memory itself: the resource owns
        // its memory, and sga frees it at the release. Without the bit the memory was given.
        only(
            Graphics,
            witnessed("resource_owns_its_memory_word", BUFFER_CREATE, 53, MemoryDisplacement),
        ),
        only(Graphics, witnessed("resource_owns_its_memory_bit", BUFFER_CREATE, 53, Immediate)),
        only(Graphics, witnessed("resource_memory_kind_bits", TEXTURE_CREATE, 40, Immediate)),
        only(
            Graphics,
            witnessed("texture_memory_kinds_of_the_cpu_after_the_first", TEXTURE_CREATE, 42, Immediate),
        ),
        only(
            Graphics,
            witnessed("resource_memory_kind_bits_in_their_place", TEXTURE_CREATE, 330, Immediate),
        ),
        only(
            Graphics,
            witnessed("resource_memory_kind_the_cpu_reads_in_its_place", TEXTURE_CREATE, 333, Immediate),
        ),
        // The bytes the states of one part take: the game counts the parts this many times and shifts.
        only(
            Graphics,
            witnessed("tracking_record_part_states_multiple", CLEAR, 243, IndexMultiple),
        ),
        only(
            Graphics,
            witnessed("tracking_record_part_states_multiple", CLEAR, 341, IndexMultiple),
        ),
        only(Graphics, witnessed("tracking_record_part_states_shift", CLEAR, 244, Immediate)),
        only(Graphics, witnessed("tracking_record_part_states_shift", CLEAR, 342, Immediate)),
        // The record of one side of a copy.
        // The record the game's function fills with the place of a part: its kind, which
        // is this number for rows in plain memory, their first byte and the bytes of a row.
        only(Graphics, witnessed("copy_part_place_kind", COPY_PART_PLACE, 55, MemoryDisplacement)),
        only(Graphics, witnessed("copy_part_place_kind_of_rows", COPY_PART_PLACE, 55, Immediate)),
        only(
            Graphics,
            witnessed("copy_part_place_row_byte_count", COPY_PART_PLACE, 75, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("copy_part_place_first_byte", COPY_PART_PLACE, 80, MemoryDisplacement),
        ),
        only(Graphics, witnessed("copy_side_kind", COPY_BODY, 22, MemoryDisplacement)),
        only(Graphics, witnessed("copy_side_kind_of_memory", COPY_BODY, 22, Immediate)),
        only(Graphics, witnessed("copy_side_resource", COPY_BODY, 25, MemoryDisplacement)),
        only(Graphics, witnessed("copy_side_texels", COPY_BODY, 94, MemoryDisplacement)),
        only(Graphics, witnessed("copy_side_part", COPY_BODY, 99, MemoryDisplacement)),
        only(Graphics, witnessed("copy_side_every_part", COPY_BODY, 101, Immediate)),
        only(Graphics, witnessed("copy_side_first_byte", COPY_BODY, 197, MemoryDisplacement)),
        only(Graphics, witnessed("copy_side_byte_count", COPY_BODY, 242, MemoryDisplacement)),
        only(Graphics, witnessed("copy_side_every_byte", COPY_BODY, 245, Immediate)),
        // The description of a sampler, as the function that has one made reads it.
        only(Graphics, witnessed("sampler_filter", SAMPLER_MAKE, 10, MemoryDisplacement)),
        only(
            Graphics,
            witnessed("sampler_first_address_mode", SAMPLER_MAKE, 43, MemoryDisplacement),
        ),
        only(
            Graphics,
            witnessed("sampler_last_address_mode", SAMPLER_MAKE, 47, MemoryDisplacement),
        ),
        only(Graphics, witnessed("sampler_level_range", SAMPLER_MAKE, 49, MemoryDisplacement)),
        only(Graphics, witnessed("sampler_level_bias", SAMPLER_MAKE, 51, MemoryDisplacement)),
        only(Graphics, witnessed("sampler_anisotropy", SAMPLER_MAKE, 53, MemoryDisplacement)),
        only(Graphics, witnessed("sampler_anisotropy_bits", SAMPLER_MAKE, 54, Immediate)),
        only(Graphics, witnessed("sampler_comparison", SAMPLER_MAKE, 58, MemoryDisplacement)),
        only(Graphics, witnessed("sampler_border_colour", SAMPLER_MAKE, 61, MemoryDisplacement)),
        // A table object, as the function that builds one reads it: the word that names its layout,
        // the mask that takes the word's other bits off, where its records are.
        only(
            Graphics,
            witnessed("table_object_layout", TABLE_OBJECT_BUILD, 8, MemoryDisplacement),
        ),
        only(Graphics, witnessed("table_object_layout_mask", TABLE_OBJECT_BUILD, 11, Immediate)),
        // The build takes, for each of the two categories of views, the entries of two counts
        // of the layout: the one the fill reads (the next instruction; not witnessed here, see
        // `witnesses_of_their_own_fields_only`) and one only the build reads.
        only(
            Graphics,
            witnessed(
                "layout_read_view_count_only_a_build_takes",
                TABLE_OBJECT_BUILD,
                12,
                MemoryDisplacement,
            ),
        ),
        only(
            Graphics,
            witnessed(
                "layout_written_view_count_only_a_build_takes",
                TABLE_OBJECT_BUILD,
                31,
                MemoryDisplacement,
            ),
        ),
        only(
            Graphics,
            witnessed("table_object_records", TABLE_OBJECT_BUILD, 57, MemoryDisplacement),
        ),
        // sga's table of samplers: how many it holds, as the loop over all of it counts.
        only(Graphics, witnessed("sampler_table_entry_count", SAMPLERS_MAKE_AGAIN, 21, Immediate)),
    ],
    witnesses_of_their_own_fields_only: &["table_object_build"],
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_for_each_kind_is_read_with_the_names_of_each_kind() {
        const STRUCTURE: Structure = Structure {
            reached_function_rules: &[reached("flush", CodeOfKind::Method("draw"), 1, Scope::EachContextKind)],
            witnessed_field_rules: &[witnessed("list", CodeOfKind::Function("flush"), 3, MemoryDisplacement)],
            ..Structure::NONE
        };
        let names: Vec<(String, String)> = STRUCTURE
            .reached_functions()
            .into_iter()
            .map(|reached| (reached.name, reached.from.to_string()))
            .collect();
        assert_eq!(
            names,
            [
                ("flush".to_string(), "graphics.draw".to_string()),
                ("async_flush".to_string(), "async.draw".to_string())
            ]
        );
        let fields: Vec<(String, String)> = STRUCTURE
            .witnessed_fields()
            .into_iter()
            .map(|field| (field.name, field.code.to_string()))
            .collect();
        assert_eq!(
            fields,
            [
                ("list".to_string(), "flush".to_string()),
                ("async_list".to_string(), "async_flush".to_string())
            ]
        );
    }

    #[test]
    fn a_shared_rule_is_read_once() {
        const STRUCTURE: Structure = Structure {
            reached_function_rules: &[reached("meaning", CodeOfKind::Function("barrier"), 0, Scope::SharedByBothKinds)],
            witnessed_field_rules: &[],
            ..Structure::NONE
        };
        assert_eq!(STRUCTURE.reached_functions().len(), 1);
    }
}
