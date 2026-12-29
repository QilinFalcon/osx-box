//! The bounds a record of counts is held against before anything runs by it.
//!
//! A record is written by the GPU, so it can hold anything, and one command with senseless
//! counts stalls the GPU. The bounds are a guard against that and nothing else: every record
//! the game means passes through unchanged. A record beyond a bound runs nothing at all and is
//! counted (`graphics_layer_metal::render_pass::StepKernel::BoundedCopyOfARecord`).
//!
//! WRITTEN DOWN, NOT DERIVED: the two guards of ours below are numbers nobody derived (README,
//! "Still written down"). If a run counts a record beyond one, the number is looked at.
//!
//! WRITTEN DOWN, NOT DERIVED: what the record of a mesh draw holds (`MESH_RECORD`).
use graphics_layer_metal::list::BoundsOfADispatchRecord;
use graphics_layer_metal::render_pass::RecordForm;

/// The record of a mesh draw of the game: its first number counts threadgroups in a row, as
/// the one number of the mesh draw without a record does. The two numbers behind it are not
/// counts: the game writes records of (n, 0, 0) and means n threadgroups.
///
/// Not derived from the game image. Known from two sides: this host runs such a record as
/// (n, 1, 1), found by its authors from a picture; and read as three counts multiplied, 53 of
/// 253 compared passes of one place drew less than the host's, where read by the host's rule
/// no pass ever differed (README, "Still written down").
///
/// NO WITNESS IN THE GAME'S CODE CAN GIVE THIS. The game makes the signature of its mesh
/// records from a description that names a kind of record and a size; what the console does
/// with the numbers of that kind is the console's rule, and the game's code only writes
/// them. So this stays written down, and marked, until the layer's own draws from records
/// are compared without the host (the kept frames): a record read wrongly draws less or
/// nothing, which a picture shows.
pub const MESH_RECORD: RecordForm = RecordForm::ARowOfThreadgroups;

/// The most threadgroups of one mesh draw: what Metal allows one
/// mesh grid on an M4 (`docs/graphics-layer/hardware.md`). Newer chips allow more; the layer is built for M4 and
/// newer.
pub const MOST_MESH_THREADGROUPS: u32 = 1_048_575;

/// The most vertices (or indices) times instances of one draw. A guard of ours: about eight
/// vertices for every pixel of a target of 3840 by 2160 in a single draw. Metal names no
/// limit for it and the device has none to ask (asked of C's reading of Apple's tables, 24
/// Dec), and it is not taken from the host. It stays because a
/// record is written by the GPU and one senseless count stalls it.
pub const MOST_VERTICES_TIMES_INSTANCES: u32 = 1 << 26;

/// The most threadgroups of one dispatch, the three counts multiplied. A guard of ours, for
/// the same reason and as little Metal's or the host's: a kernel of 8 by 8 threads over
/// 3840 by 2160 is 129,600 threadgroups.
pub const MOST_DISPATCH_THREADGROUPS: u32 = 1 << 20;

/// The most threads the dispatches from records of one list of the layer may run together.
/// THE HOST'S NUMBER, not derived: this host gives the indirect work of one command buffer a
/// budget of 2^27 vertex instances or threads, and has run the game with it for months without
/// a stall and without emptying a record. Here it is of one list and of the dispatches from
/// records alone. A record that would take its list past it runs nothing and is counted
/// apart ("records beyond the budget of their list", expected 0).
pub const MOST_THREADS_OF_A_LIST: u32 = 1 << 27;

/// What the record of a dispatch is held against by the step of the list that copies it.
pub const BOUNDS_OF_A_DISPATCH_RECORD: BoundsOfADispatchRecord = BoundsOfADispatchRecord {
    most_threadgroups: MOST_DISPATCH_THREADGROUPS,
    most_threads_of_the_list: MOST_THREADS_OF_A_LIST,
};

/// FOR THE CHECK, AND THE HOST'S NUMBER: this host cuts the count of a row to 65,535 where
/// the layer lets up to `MOST_MESH_THREADGROUPS` through. A row above it would be drawn
/// longer by the layer than by the host, so such rows are counted ("rows above the watched
/// count", expected 0) and drawn as they are. Leaves with the host's own drawing.
pub const MESH_ROW_THE_HOST_CUTS_TO: u32 = 65_535;

/// The parameters of the kernel that copies a record of mesh threadgroups.
pub fn parameters_for_mesh_threadgroups() -> [u32; 3] {
    [MESH_RECORD as u32, MOST_MESH_THREADGROUPS, MESH_ROW_THE_HOST_CUTS_TO]
}

/// The parameters of the kernel that copies the record of a draw of vertices in order.
pub fn parameters_for_a_draw() -> [u32; 3] {
    [RecordForm::Draw as u32, MOST_VERTICES_TIMES_INSTANCES, 0]
}

/// The same for the record of an indexed draw, whose index buffer holds `indices_held`
/// indices: the record's first index and index count stay inside them.
pub fn parameters_for_an_indexed_draw(indices_held: u32) -> [u32; 3] {
    [RecordForm::IndexedDraw as u32, MOST_VERTICES_TIMES_INSTANCES, indices_held]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_of_a_draw_is_held_against_our_guard_and_an_indexed_one_against_its_indices_too() {
        assert_eq!(parameters_for_a_draw(), [1, 1 << 26, 0]);
        assert_eq!(parameters_for_an_indexed_draw(600), [2, 1 << 26, 600]);
    }

    #[test]
    fn a_record_of_mesh_threadgroups_is_held_against_what_an_m4_takes() {
        assert_eq!(parameters_for_mesh_threadgroups(), [3, (1 << 20) - 1, 65_535]);
    }
}
