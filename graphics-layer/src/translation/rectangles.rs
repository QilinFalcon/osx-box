//! Rectangles: a kind of primitive of the game's that Metal does not have.
//!
//! Read in the game's code (the one build that exists; nothing here was compared in the
//! running game):
//!
//! - The game gives three corners for every rectangle. Where it writes the corners itself it
//!   writes three vertices for one rectangle over the whole target: top left, bottom left,
//!   bottom right, with texture coordinates (0, 0), (0, 1), (1, 1). The corner that is not
//!   given is therefore the one opposite the corner with the right angle, and what the vertex
//!   program gives for it continues the other three in a straight line: first + third -
//!   second in that rectangle. One loop writes `3 * n` vertices for `n` rectangles.
//! - The draw functions do nothing for this kind: the flush tells the list the number as it
//!   is, and the count, the instances and the indices go to the list as they were asked. A
//!   rectangle list is drawn with vertices in order, with vertices counted in a record, and
//!   with indices counted in a record; nothing in the code keeps it from the other draw
//!   functions.
//! - A pipeline made for this kind has a class of its own in the game's key of a pipeline: a
//!   pipeline for triangles does not draw rectangles.
//!
//! Not in the game's code, because the console's hardware does it: which of the three corners
//! has the right angle when the corners come in another order, and what an output that is not
//! interpolated gets at the fourth corner. That is the business of the program that makes the
//! corner, not of this module.
//!
//! Metal draws a rectangle as two triangles, so something has to make the fourth corner from
//! what the vertex program gives for the other three. This module says how Metal is asked
//! when the pipeline does that in an object and a mesh stage: the object stage runs the game's
//! vertex program for the corners, a row of corners a threadgroup, and the mesh stage gives
//! four vertices and two triangles for every three. Such a draw is a draw of mesh
//! threadgroups: Metal has no instances and no first vertex for it, so the instances are a
//! second row of threadgroups and the numbers of the draw are told to the object stage.
use super::record_bounds::MOST_MESH_THREADGROUPS;
use crate::compute::dispatch::CountsRecord;
use crate::pass::bound::AskedDraw;

/// Corners the game gives for one rectangle.
pub const CORNERS_GIVEN_FOR_A_RECTANGLE: u32 = 3;

/// Where the corners of the rectangles of a draw are.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CornersFrom {
    /// The vertices in order, from `first_corner`.
    VerticesInOrder { first_corner: u32 },
    /// The vertices the bound index list names from `first_index`, each with `base_vertex`
    /// added.
    BoundIndices { first_index: u32, base_vertex: i32 },
}

/// Rectangles as the game asked for them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RectanglesAsked {
    Counted {
        /// As the game counted them; corners that do not fill a rectangle draw nothing.
        corner_count: u32,
        instance_count: u32,
        corners: CornersFrom,
    },
    /// The count of corners, the instances and the first corner are in a record the GPU
    /// reads.
    CornersInRecord(CountsRecord),
    /// The count of indices, the instances, the first index and the base vertex are in a
    /// record the GPU reads.
    IndicesOfCornersInRecord(CountsRecord),
}

/// The four ways the game's draw functions ask, for counting.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FormOfTheAsk {
    Vertices,
    Indexed,
    VerticesInRecord,
    IndexedInRecord,
}

impl RectanglesAsked {
    pub fn form(&self) -> FormOfTheAsk {
        match self {
            Self::Counted {
                corners: CornersFrom::VerticesInOrder { .. },
                ..
            } => FormOfTheAsk::Vertices,
            Self::Counted {
                corners: CornersFrom::BoundIndices { .. },
                ..
            } => FormOfTheAsk::Indexed,
            Self::CornersInRecord(_) => FormOfTheAsk::VerticesInRecord,
            Self::IndicesOfCornersInRecord(_) => FormOfTheAsk::IndexedInRecord,
        }
    }

    /// No rectangle in any instance, as far as the counts are known here.
    pub fn asks_for_nothing(&self) -> bool {
        match *self {
            Self::Counted {
                corner_count,
                instance_count,
                ..
            } => corner_count < CORNERS_GIVEN_FOR_A_RECTANGLE || instance_count == 0,
            Self::CornersInRecord(_) | Self::IndicesOfCornersInRecord(_) => false,
        }
    }
}

/// The rectangles a draw of vertices or indices asks for; nothing for a mesh draw, which has
/// no kind of primitive.
pub fn rectangles_asked(asked: AskedDraw) -> Option<RectanglesAsked> {
    match asked {
        AskedDraw::Vertices {
            vertex_count,
            instance_count,
            first_vertex,
        } => Some(RectanglesAsked::Counted {
            corner_count: vertex_count,
            instance_count,
            corners: CornersFrom::VerticesInOrder {
                first_corner: first_vertex,
            },
        }),
        AskedDraw::Indexed {
            index_count,
            instance_count,
            first_index,
            base_vertex,
        } => Some(RectanglesAsked::Counted {
            corner_count: index_count,
            instance_count,
            corners: CornersFrom::BoundIndices { first_index, base_vertex },
        }),
        AskedDraw::VerticesInRecord(record) => Some(RectanglesAsked::CornersInRecord(record)),
        AskedDraw::IndexedInRecord(record) => Some(RectanglesAsked::IndicesOfCornersInRecord(record)),
        AskedDraw::MeshThreadgroups(_) | AskedDraw::MeshThreadgroupsInRecord(_) => None,
    }
}

/// The corners an object threadgroup runs the vertex program for: those of whole rectangles,
/// and of one at least, so that no rectangle is cut between two threadgroups.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct CornersOfAnObjectThreadgroup(u32);

impl CornersOfAnObjectThreadgroup {
    /// Nothing for a count that is no rectangle, or cuts one.
    pub const fn of_whole_rectangles(corners: u32) -> Option<Self> {
        if corners == 0 || corners % CORNERS_GIVEN_FOR_A_RECTANGLE != 0 {
            return None;
        }
        Some(Self(corners))
    }

    /// The most whole rectangles in `corners`; nothing where not one is.
    pub const fn the_most_within(corners: u32) -> Option<Self> {
        Self::of_whole_rectangles(corners - corners % CORNERS_GIVEN_FOR_A_RECTANGLE)
    }

    pub const fn count(self) -> u32 {
        self.0
    }
}

/// The threadgroups Metal is asked for rectangles of a pipeline whose object and mesh stage
/// complete them: along the first direction enough object threadgroups for the corners of
/// the whole rectangles, along the second one row for every instance.
///
/// A record of the game's has to become these three counts before Metal reads it, by this
/// same rule, for counts that are only known on the GPU: whoever copies the record in front
/// of the list does that, and keeps the record's own numbers for the object stage
/// ([`numbers_of_corners_in_order`]).
pub fn threadgroups_of_stages_that_complete(
    corner_count: u32,
    instance_count: u32,
    corners_per_object_threadgroup: CornersOfAnObjectThreadgroup,
) -> [u32; 3] {
    let corners_of_whole_rectangles = corner_count - corner_count % CORNERS_GIVEN_FOR_A_RECTANGLE;
    [
        corners_of_whole_rectangles.div_ceil(corners_per_object_threadgroup.count()),
        instance_count,
        1,
    ]
}

/// The parameters of the kernel that makes, on the GPU, the counts of
/// [`threadgroups_of_stages_that_complete`] and the numbers of [`numbers_of_corners_in_order`]
/// from a record of corners in order (`graphics_layer_metal::render_pass::StepKernel`): the corners
/// of an object threadgroup, then the most threadgroups along one direction and in all. A
/// draw that would have more draws nothing and is counted.
///
/// The bound is the guard of `record_bounds` against a record with senseless counts, and no
/// limit of Metal's: Apple's Metal Feature Set Tables (23 October 2026, "Maximum
/// threadgroups per object shader grid") name none for the grid of an object stage, from
/// Apple7 on. One number serves for both, since a direction cannot hold more than the whole.
pub fn parameters_of_the_kernel_for_corners_in_a_record(corners_per_object_threadgroup: CornersOfAnObjectThreadgroup) -> [u32; 3] {
    [
        corners_per_object_threadgroup.count(),
        MOST_MESH_THREADGROUPS,
        MOST_MESH_THREADGROUPS,
    ]
}

/// The same for a record of corners named by indices
/// (`StepKernel::ThreadgroupsOfRectanglesByIndices`), and the indices the bound index list
/// holds: a record that asks for indices beyond them draws nothing and is counted.
pub fn parameters_of_the_kernel_for_indices_of_corners_in_a_record(
    corners_per_object_threadgroup: CornersOfAnObjectThreadgroup,
    indices_in_the_list: u32,
) -> [u32; 4] {
    let [corners, most_in_a_direction, most] = parameters_of_the_kernel_for_corners_in_a_record(corners_per_object_threadgroup);
    [corners, most_in_a_direction, most, indices_in_the_list]
}

/// What the object stage is told of a draw of corners in order: the numbers as a record of a
/// draw holds them (vertex count, instance count, first vertex, first instance), then a word
/// of nothing. The game's draw functions have no first instance: it is nothing.
pub fn numbers_of_corners_in_order(corner_count: u32, instance_count: u32, first_corner: u32) -> [u32; 5] {
    [corner_count, instance_count, first_corner, 0, 0]
}

/// What the object stage is told of a draw of corners named by indices: the numbers as a
/// record of an indexed draw holds them (index count, instance count, first index, base
/// vertex, first instance, which the game's draw functions do not have).
pub fn numbers_of_corners_by_indices(index_count: u32, instance_count: u32, first_index: u32, base_vertex: i32) -> [u32; 5] {
    [index_count, instance_count, first_index, base_vertex.cast_unsigned(), 0]
}

#[cfg(test)]
mod tests {
    use super::*;

    const RECORD: CountsRecord = CountsRecord {
        buffer_object: 0x1000,
        byte_offset: 32,
    };

    #[test]
    fn vertices_are_corners_in_order_counted_as_the_game_counted() {
        let asked = rectangles_asked(AskedDraw::Vertices {
            vertex_count: 8,
            instance_count: 2,
            first_vertex: 9,
        });
        assert_eq!(
            asked,
            Some(RectanglesAsked::Counted {
                corner_count: 8,
                instance_count: 2,
                corners: CornersFrom::VerticesInOrder { first_corner: 9 },
            })
        );
        assert_eq!(asked.map(|asked| asked.form()), Some(FormOfTheAsk::Vertices));
    }

    #[test]
    fn indices_name_the_corners_and_the_base_vertex_stays_with_them() {
        let asked = rectangles_asked(AskedDraw::Indexed {
            index_count: 12,
            instance_count: 1,
            first_index: 6,
            base_vertex: -4,
        });
        assert_eq!(
            asked,
            Some(RectanglesAsked::Counted {
                corner_count: 12,
                instance_count: 1,
                corners: CornersFrom::BoundIndices {
                    first_index: 6,
                    base_vertex: -4,
                },
            })
        );
        assert_eq!(asked.map(|asked| asked.form()), Some(FormOfTheAsk::Indexed));
    }

    #[test]
    fn counts_in_a_record_stay_in_the_record_and_say_what_they_count() {
        let corners = rectangles_asked(AskedDraw::VerticesInRecord(RECORD));
        assert_eq!(corners, Some(RectanglesAsked::CornersInRecord(RECORD)));
        assert_eq!(corners.map(|asked| asked.form()), Some(FormOfTheAsk::VerticesInRecord));
        let indices = rectangles_asked(AskedDraw::IndexedInRecord(RECORD));
        assert_eq!(indices, Some(RectanglesAsked::IndicesOfCornersInRecord(RECORD)));
        assert_eq!(indices.map(|asked| asked.form()), Some(FormOfTheAsk::IndexedInRecord));
    }

    #[test]
    fn a_mesh_draw_asks_for_no_rectangles() {
        assert_eq!(rectangles_asked(AskedDraw::MeshThreadgroups([4, 1, 1])), None);
        assert_eq!(rectangles_asked(AskedDraw::MeshThreadgroupsInRecord(RECORD)), None);
    }

    #[test]
    fn fewer_than_three_corners_or_no_instance_ask_for_nothing_and_a_record_is_not_known() {
        let counted = |corner_count, instance_count| RectanglesAsked::Counted {
            corner_count,
            instance_count,
            corners: CornersFrom::VerticesInOrder { first_corner: 0 },
        };
        assert!(counted(0, 1).asks_for_nothing());
        assert!(counted(2, 1).asks_for_nothing());
        assert!(counted(3, 0).asks_for_nothing());
        assert!(!counted(3, 1).asks_for_nothing());
        assert!(!RectanglesAsked::CornersInRecord(RECORD).asks_for_nothing());
        assert!(!RectanglesAsked::IndicesOfCornersInRecord(RECORD).asks_for_nothing());
    }

    #[test]
    fn threadgroups_cover_the_corners_of_whole_rectangles_and_every_instance_is_a_row() {
        let twelve = CornersOfAnObjectThreadgroup::of_whole_rectangles(12).unwrap();
        let threadgroups = |corner_count, instance_count| threadgroups_of_stages_that_complete(corner_count, instance_count, twelve);
        assert_eq!(threadgroups(3, 1), [1, 1, 1]);
        assert_eq!(threadgroups(12, 5), [1, 5, 1]);
        assert_eq!(threadgroups(15, 2), [2, 2, 1]);
        // The thirteenth and fourteenth corner fill no rectangle and need no threadgroup.
        assert_eq!(threadgroups(14, 1), [1, 1, 1]);
        assert_eq!(threadgroups(u32::MAX, u32::MAX), [u32::MAX.div_ceil(12), u32::MAX, 1]);
        // Nothing asked is no threadgroup in some direction, which draws nothing.
        assert_eq!(threadgroups(2, 4), [0, 4, 1]);
        assert_eq!(threadgroups(9, 0), [1, 0, 1]);
    }

    #[test]
    fn no_object_threadgroup_cuts_a_rectangle_or_holds_none() {
        for corners in [0, 1, 4, 32] {
            assert_eq!(CornersOfAnObjectThreadgroup::of_whole_rectangles(corners), None);
        }
        let three = CornersOfAnObjectThreadgroup::of_whole_rectangles(3).unwrap();
        assert_eq!(threadgroups_of_stages_that_complete(9, 1, three), [3, 1, 1]);
        // What fits of a payload or of Metal's threads is rounded down to whole rectangles.
        assert_eq!(
            CornersOfAnObjectThreadgroup::the_most_within(64).map(CornersOfAnObjectThreadgroup::count),
            Some(63)
        );
        assert_eq!(CornersOfAnObjectThreadgroup::the_most_within(2), None);
    }

    #[test]
    fn the_object_stage_is_told_the_draw_as_a_record_of_a_draw_holds_it() {
        assert_eq!(numbers_of_corners_in_order(8, 2, 30), [8, 2, 30, 0, 0]);
    }
}
