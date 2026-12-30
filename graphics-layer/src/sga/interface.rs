//! The sga interface: every method a context offers, in the order the interface declares them.
//!
//! This is the one typed description of the interface. The order is that of the declaration,
//! as in a C++ class; where each method sits in a build's table is found by discovery, which
//! lines this list up with the table it finds (so a method added or removed in another build
//! moves the others without breaking them).
//!
//! Source of the meanings: docs/graphics-interface/layer-spec.md section 4.

use super::Handling;
use super::Handling::{Forwarded, Missing};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MethodDeclaration {
    pub name: &'static str,
    pub handling: Handling,
    pub summary: &'static str,
}

const fn method(name: &'static str, handling: Handling, summary: &'static str) -> MethodDeclaration {
    MethodDeclaration { name, handling, summary }
}

const STATE_CHANGE: &str = "change a resource's state; a barrier only if the state really changes";
const ORDERED_WRITE: &str = "change state and always emit: orders two writers even when the state stays";
const SHARED_BARRIER: &str = "barrier on the one shared GPU buffer, from state to state; merged into one pending record";
const HAND_OVER: &str = "hand a resource to another queue";
const TAKE_OVER: &str = "take a resource over from another queue";
const READ_ONLY_DATA: &str = "copy data to upload memory and bind it as a read-only view";

pub const METHODS: &[MethodDeclaration] = &[
    method("destroy", Forwarded, "destructor"),
    method(
        "try_allocate_upload",
        Forwarded,
        "allocate from the current upload page only; null when it does not fit",
    ),
    method("allocate_upload_first", Forwarded, "allocate upload memory"),
    method("allocate_upload_second", Forwarded, "allocate upload memory"),
    method("allocate_upload_third", Forwarded, "allocate upload memory"),
    method("attach_upload_block", Forwarded, "tie an upload block to this context by address"),
    method("is_list_large", Forwarded, "is this list big enough to split?"),
    method(
        "split_list",
        Missing,
        "submit what is recorded and go on in a new list: a command buffer boundary",
    ),
    method(
        "hold_list",
        Missing,
        "turn automatic splitting off or on: a pass that must stay in one list",
    ),
    method("set_state_tracking", Forwarded, "state tracking on or off"),
    method("bind_prepared_table", Forwarded, "bind a ready-made descriptor table for one bank"),
    method(
        "clear_prepared_table",
        Forwarded,
        "clear the ready-made descriptor table of one bank",
    ),
    method("bind_program", Forwarded, "bind a program"),
    method(
        "set_root_constants",
        Forwarded,
        "root constants, any number; unchanged values cost nothing",
    ),
    method("set_root_constants_4", Forwarded, "four root constants"),
    method("set_root_constants_3", Forwarded, "three root constants"),
    method("set_root_constants_2", Forwarded, "two root constants"),
    method("set_root_constants_1", Forwarded, "one root constant"),
    method("bind_writable_view", Forwarded, "bind a writable view, only when it changes"),
    method("bind_buffers_first", Forwarded, "bind or clear buffers and views in one bank"),
    method("bind_buffers_second", Forwarded, "bind or clear buffers and views in one bank"),
    method("bind_buffers_third", Forwarded, "bind or clear buffers and views in one bank"),
    method(
        "constants_from_callback",
        Forwarded,
        "constants: upload memory filled through a callback, then bound",
    ),
    method("constants_from_memory", Forwarded, "constants: copy to upload memory and bind"),
    method(
        "constants_from_memory_deferred",
        Forwarded,
        "constants: copy to upload memory, descriptor made later",
    ),
    method("bind_read_only_view_first", Forwarded, "bind or clear a read-only view"),
    method("bind_read_only_view_second", Forwarded, "bind or clear a read-only view"),
    method("read_only_data_first", Forwarded, READ_ONLY_DATA),
    method("read_only_data_second", Forwarded, READ_ONLY_DATA),
    method("read_only_data_third", Forwarded, READ_ONLY_DATA),
    method("read_only_structured_data_first", Forwarded, READ_ONLY_DATA),
    method("read_only_structured_data_second", Forwarded, READ_ONLY_DATA),
    method("read_only_raw_data_first", Forwarded, READ_ONLY_DATA),
    method("read_only_formatted_data_first", Forwarded, READ_ONLY_DATA),
    method("read_only_structured_data_third", Forwarded, READ_ONLY_DATA),
    method("read_only_raw_data_second", Forwarded, READ_ONLY_DATA),
    method("read_only_formatted_data_second", Forwarded, READ_ONLY_DATA),
    method(
        "bind_raw_constants",
        Forwarded,
        "bind raw GPU memory as constants; the view is made at the draw",
    ),
    method(
        "bind_raw_read_only",
        Forwarded,
        "bind raw GPU memory as read-only data; the view is made at the draw",
    ),
    method(
        "bind_views_from_object_first",
        Forwarded,
        "bind or clear views from an object that holds them",
    ),
    method(
        "bind_views_from_object_second",
        Forwarded,
        "bind or clear views from an object that holds them",
    ),
    method("bind_read_only_view_third", Forwarded, "bind or clear a read-only view"),
    method(
        "note_object_use_first",
        Forwarded,
        "mark the list as used for an object that is not ready; never seen called",
    ),
    method(
        "note_object_use_second",
        Forwarded,
        "the same, and calls the object when it is ready; never seen called",
    ),
    method("dispatch", Missing, "dispatch; the work itself is in the direct function it calls"),
    method(
        "dispatch_indirect",
        Missing,
        "indirect dispatch; the work itself is in the direct function it calls",
    ),
    method("shared_buffer_barrier_first", Missing, SHARED_BARRIER),
    method("change_state_on_queue_by_read_view", Missing, STATE_CHANGE),
    method("change_state_on_queue_by_target_view", Missing, STATE_CHANGE),
    method("change_state_on_queue_of_resource", Missing, STATE_CHANGE),
    method("change_state_on_queue_of_parts", Missing, STATE_CHANGE),
    method("shared_buffer_barrier_second", Missing, SHARED_BARRIER),
    method("change_state_by_read_view", Missing, STATE_CHANGE),
    method("change_state_by_target_view", Missing, STATE_CHANGE),
    method("change_state_of_resource", Missing, STATE_CHANGE),
    method("change_state_of_parts", Missing, STATE_CHANGE),
    method("shared_buffer_barrier_third", Missing, SHARED_BARRIER),
    method("order_writes_on_queue_by_read_view", Missing, ORDERED_WRITE),
    method("order_writes_on_queue_by_target_view", Missing, ORDERED_WRITE),
    method("order_writes_on_queue_of_resource", Missing, ORDERED_WRITE),
    method("order_writes_on_queue_of_parts", Missing, ORDERED_WRITE),
    method("shared_buffer_barrier_fourth", Missing, SHARED_BARRIER),
    method("order_writes_by_read_view", Missing, ORDERED_WRITE),
    method("order_writes_by_target_view", Missing, ORDERED_WRITE),
    method("order_writes_of_resource", Missing, ORDERED_WRITE),
    method("order_writes_of_parts", Missing, ORDERED_WRITE),
    method("shared_buffer_barrier_between_states", Missing, SHARED_BARRIER),
    method("hand_over_by_read_view", Missing, HAND_OVER),
    method("hand_over_by_target_view", Missing, HAND_OVER),
    method("hand_over_resource", Missing, HAND_OVER),
    method("hand_over_parts", Missing, HAND_OVER),
    method(
        "signal_queue_first",
        Missing,
        "signal for another queue: a command buffer must end here",
    ),
    method(
        "signal_queue_second",
        Missing,
        "signal for another queue: a command buffer must end here",
    ),
    method(
        "wait_for_queue_first",
        Missing,
        "wait for another queue: a command buffer must end before it",
    ),
    method(
        "wait_for_queue_second",
        Missing,
        "wait for another queue: a command buffer must end before it",
    ),
    method("nothing", Forwarded, "does nothing"),
    method("take_over_by_read_view", Missing, TAKE_OVER),
    method("take_over_by_target_view", Missing, TAKE_OVER),
    method("take_over_resource", Missing, TAKE_OVER),
    method("take_over_parts", Missing, TAKE_OVER),
    method("make_readable_first", Missing, "make readable in shaders"),
    method("make_readable_second", Missing, "make readable in shaders"),
    method("make_readable_third", Missing, "make readable in shaders"),
    method("make_readable_fourth", Missing, "make readable in shaders"),
    method("make_readable_fifth", Missing, "make readable in shaders"),
    method("make_readable_sixth", Missing, "make readable in shaders"),
    method("make_writable_first", Missing, "make writable; always emits"),
    method("make_writable_second", Missing, "make writable; always emits"),
    method("make_writable_third", Missing, "make writable; always emits"),
    method("make_writable_fourth", Missing, "make writable; always emits"),
    method("copy_resource", Missing, "copy a whole resource"),
    method("mark_pass", Missing, "pass marker"),
    method("build_ray_structure", Missing, "build an acceleration structure"),
    method("copy_ray_structure", Missing, "copy an acceleration structure"),
    method("rehydrate_ray_structure", Missing, "rehydrate an acceleration structure"),
];

pub fn method_named(name: &str) -> Option<&'static MethodDeclaration> {
    METHODS.iter().find(|method| method.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer_metal::fast_hash::{Set as HashSet};

    #[test]
    fn method_names_are_unique() {
        let names: HashSet<&str> = METHODS.iter().map(|method| method.name).collect();
        assert_eq!(names.len(), METHODS.len());
    }

    #[test]
    fn a_method_is_found_by_name() {
        assert_eq!(method_named("dispatch").map(|method| method.handling), Some(Missing));
        assert_eq!(method_named("no_such_method"), None);
    }
}
