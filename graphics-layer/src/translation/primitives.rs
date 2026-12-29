//! The kind of primitive and the width of an index, from sga's numbers to Metal's.
//!
//! Read in the game's code: the flush of a draw tells its list the context's number as it
//! stands, except the numbers for a polygon and for quads, for which it tells triangles. Only
//! the function that draws vertices without indices looks at those two itself: it binds an
//! index list of the game's own and draws indexed, six indices for every four vertices of
//! quads and three for every vertex of a polygon after the second, with the first vertex as
//! the base. Every other draw function leaves the caller's indices, or the vertices in order,
//! to be read as triangles. Rectangles are told to the list as they are, by every draw
//! function: see [`super::rectangles`].
use super::rectangles::{RectanglesAsked, rectangles_asked};
use crate::pass::bound::AskedDraw;
use graphics_layer_metal::render_pass::{IndexType, PrimitiveType};

// WRITTEN DOWN, NOT DERIVED. sga's numbers for the kinds of primitive: the meaning of its
// enum, not a place in the image. Known from the one build that was mapped: the flush passes
// them to the list unchanged (so they are the list's own numbers), and the key of a pipeline
// sorts them into points, lines, triangles, patches and rectangles, a class of one number.
const POINTS: u8 = 1;
const LINES: u8 = 2;
const LINE_STRIP: u8 = 3;
const TRIANGLES: u8 = 4;
const TRIANGLE_STRIP: u8 = 5;
const POLYGON: u8 = 6;
const FIRST_WITH_ADJACENCY: u8 = 10;
const LAST_WITH_ADJACENCY: u8 = 13;
/// Three corners a rectangle. A class of its own in the key of a pipeline.
const RECTANGLES: u8 = 0x11;
const QUADS: u8 = 0x13;
/// Patches of one control point; each number after it has one point more.
const FIRST_PATCHES: u8 = 0x21;
const LAST_PATCHES: u8 = 0x40;

/// A kind of primitive the layer has no Metal primitive for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrimitiveRefused {
    /// Lines or triangles with their neighbours, for a geometry stage. Metal has none.
    WithAdjacency { number: u8 },
    /// Patches for tessellation; Metal draws them with calls of their own, not as a primitive.
    Patches { control_point_count: u8 },
    /// Rectangles are not a primitive of Metal's: a draw of them is translated whole
    /// ([`draw_translated`]), never by its kind alone.
    Rectangles,
    /// No number the layer knows.
    Unknown { number: u8 },
}

/// What the game's list is told for a kind of primitive, as Metal's primitive: a polygon and
/// quads are triangles there.
pub fn primitive_type(primitive: u8) -> Result<PrimitiveType, PrimitiveRefused> {
    match primitive {
        POINTS => Ok(PrimitiveType::Point),
        LINES => Ok(PrimitiveType::Line),
        LINE_STRIP => Ok(PrimitiveType::LineStrip),
        TRIANGLES | POLYGON | QUADS => Ok(PrimitiveType::Triangle),
        TRIANGLE_STRIP => Ok(PrimitiveType::TriangleStrip),
        FIRST_WITH_ADJACENCY..=LAST_WITH_ADJACENCY => Err(PrimitiveRefused::WithAdjacency { number: primitive }),
        RECTANGLES => Err(PrimitiveRefused::Rectangles),
        FIRST_PATCHES..=LAST_PATCHES => Err(PrimitiveRefused::Patches {
            control_point_count: primitive - FIRST_PATCHES + 1,
        }),
        number => Err(PrimitiveRefused::Unknown { number }),
    }
}

/// An index list the game keeps for drawing what its list has no primitive for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OwnIndexList {
    Quads,
    Polygon,
}

/// Where the indices of a draw come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Indices {
    /// The draw has none.
    None,
    /// The index buffer the context has bound.
    Bound,
    /// A list of the game's own, bound by the game's draw function in place of the context's
    /// for this one draw. The recorder has to take that buffer, as the game's function does.
    GamesOwn(OwnIndexList),
}

/// A draw as Metal is to be asked for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawTranslated {
    /// Threadgroups of a mesh pipeline: no kind of primitive applies.
    Mesh(AskedDraw),
    Primitives {
        primitive: PrimitiveType,
        /// What is asked of Metal; not what the game's function was asked when it draws
        /// through a list of its own.
        asked: AskedDraw,
        indices: Indices,
    },
    /// Metal has no such primitive: the pipeline has to make the fourth corner of each.
    Rectangles(RectanglesAsked),
}

/// How many indices the game's own lists hold for `vertex_count` vertices, by the arithmetic
/// of the game's function (32 bits, wrapping).
fn index_count_of(list: OwnIndexList, vertex_count: u32) -> u32 {
    match list {
        OwnIndexList::Quads => vertex_count.wrapping_mul(6) >> 2,
        OwnIndexList::Polygon => vertex_count.wrapping_mul(3).wrapping_sub(6),
    }
}

/// What Metal is asked for a draw of the game with `primitive` set in the context.
pub fn draw_translated(primitive: u8, asked: AskedDraw) -> Result<DrawTranslated, PrimitiveRefused> {
    let through_own_list = match primitive {
        QUADS => Some(OwnIndexList::Quads),
        POLYGON => Some(OwnIndexList::Polygon),
        _ => None,
    };
    if primitive == RECTANGLES
        && let Some(rectangles) = rectangles_asked(asked)
    {
        return Ok(DrawTranslated::Rectangles(rectangles));
    }
    Ok(match (asked, through_own_list) {
        (AskedDraw::MeshThreadgroups(_) | AskedDraw::MeshThreadgroupsInRecord(_), _) => DrawTranslated::Mesh(asked),
        (
            AskedDraw::Vertices {
                vertex_count,
                instance_count,
                first_vertex,
            },
            Some(list),
        ) => DrawTranslated::Primitives {
            primitive: PrimitiveType::Triangle,
            asked: AskedDraw::Indexed {
                index_count: index_count_of(list, vertex_count),
                instance_count,
                first_index: 0,
                // The game passes the number on as it is, to be read as signed.
                base_vertex: first_vertex as i32,
            },
            indices: Indices::GamesOwn(list),
        },
        (AskedDraw::Vertices { .. } | AskedDraw::VerticesInRecord(_), _) => DrawTranslated::Primitives {
            primitive: primitive_type(primitive)?,
            asked,
            indices: Indices::None,
        },
        (AskedDraw::Indexed { .. } | AskedDraw::IndexedInRecord(_), _) => DrawTranslated::Primitives {
            primitive: primitive_type(primitive)?,
            asked,
            indices: Indices::Bound,
        },
    })
}

/// The byte count of an index that is neither of the two Metal reads. (The game's flush calls
/// everything that is not four bytes a two-byte index; the layer does not follow it there.)
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct IndexByteCountRefused(pub u32);

pub fn index_type(index_byte_count: u32) -> Result<IndexType, IndexByteCountRefused> {
    match index_byte_count {
        2 => Ok(IndexType::Sixteen),
        4 => Ok(IndexType::ThirtyTwo),
        other => Err(IndexByteCountRefused(other)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::compute::dispatch::CountsRecord;

    fn vertices(vertex_count: u32, first_vertex: u32) -> AskedDraw {
        AskedDraw::Vertices {
            vertex_count,
            instance_count: 3,
            first_vertex,
        }
    }

    const INDEXED: AskedDraw = AskedDraw::Indexed {
        index_count: 36,
        instance_count: 2,
        first_index: 6,
        base_vertex: -4,
    };

    #[test]
    fn every_number_is_a_primitive_of_metal_or_a_refusal_that_says_why() {
        for number in 0..=u8::MAX {
            let expected = match number {
                1 => Ok(PrimitiveType::Point),
                2 => Ok(PrimitiveType::Line),
                3 => Ok(PrimitiveType::LineStrip),
                4 | 6 | 0x13 => Ok(PrimitiveType::Triangle),
                5 => Ok(PrimitiveType::TriangleStrip),
                10..=13 => Err(PrimitiveRefused::WithAdjacency { number }),
                0x11 => Err(PrimitiveRefused::Rectangles),
                0x21..=0x40 => Err(PrimitiveRefused::Patches {
                    control_point_count: number - 0x20,
                }),
                _ => Err(PrimitiveRefused::Unknown { number }),
            };
            assert_eq!(primitive_type(number), expected, "number {number:#x}");
        }
    }

    #[test]
    fn patches_count_their_control_points_from_one_to_thirty_two() {
        assert_eq!(primitive_type(0x21), Err(PrimitiveRefused::Patches { control_point_count: 1 }));
        assert_eq!(primitive_type(0x40), Err(PrimitiveRefused::Patches { control_point_count: 32 }));
        assert_eq!(primitive_type(0x20), Err(PrimitiveRefused::Unknown { number: 0x20 }));
        assert_eq!(primitive_type(0x41), Err(PrimitiveRefused::Unknown { number: 0x41 }));
    }

    #[test]
    fn vertices_of_quads_are_drawn_as_triangles_through_the_games_list() {
        assert_eq!(
            draw_translated(QUADS, vertices(8, 100)),
            Ok(DrawTranslated::Primitives {
                primitive: PrimitiveType::Triangle,
                asked: AskedDraw::Indexed {
                    index_count: 12,
                    instance_count: 3,
                    first_index: 0,
                    base_vertex: 100,
                },
                indices: Indices::GamesOwn(OwnIndexList::Quads),
            })
        );
    }

    #[test]
    fn vertices_of_a_polygon_are_a_triangle_for_every_vertex_after_the_second() {
        let index_count = |vertex_count| match draw_translated(POLYGON, vertices(vertex_count, 0)) {
            Ok(DrawTranslated::Primitives {
                primitive: PrimitiveType::Triangle,
                asked: AskedDraw::Indexed { index_count, .. },
                indices: Indices::GamesOwn(OwnIndexList::Polygon),
            }) => index_count,
            other => panic!("{other:?}"),
        };
        assert_eq!(index_count(3), 3);
        assert_eq!(index_count(7), 15);
    }

    #[test]
    fn the_counts_of_the_games_lists_wrap_as_the_games_arithmetic_does() {
        // Fewer than two vertices of a polygon: the game's subtraction wraps, and so does this.
        assert_eq!(index_count_of(OwnIndexList::Polygon, 1), u32::MAX - 2);
        assert_eq!(index_count_of(OwnIndexList::Polygon, 2), 0);
        assert_eq!(index_count_of(OwnIndexList::Quads, 0), 0);
        // Vertices that do not fill a quad give the indices of the part there is.
        assert_eq!(index_count_of(OwnIndexList::Quads, 6), 9);
        assert_eq!(index_count_of(OwnIndexList::Quads, u32::MAX), u32::MAX.wrapping_mul(6) >> 2);
    }

    #[test]
    fn a_first_vertex_past_the_signed_numbers_is_passed_on_as_the_game_passes_it() {
        let Ok(DrawTranslated::Primitives {
            asked: AskedDraw::Indexed { base_vertex, .. },
            ..
        }) = draw_translated(QUADS, vertices(4, u32::MAX))
        else {
            panic!("quads are drawn")
        };
        assert_eq!(base_vertex, -1);
    }

    #[test]
    fn draws_with_indices_of_their_own_read_quads_and_polygons_as_triangles() {
        let record = CountsRecord {
            buffer_object: 0x1000,
            byte_offset: 16,
        };
        for primitive in [QUADS, POLYGON, TRIANGLES] {
            for asked in [INDEXED, AskedDraw::IndexedInRecord(record)] {
                assert_eq!(
                    draw_translated(primitive, asked),
                    Ok(DrawTranslated::Primitives {
                        primitive: PrimitiveType::Triangle,
                        asked,
                        indices: Indices::Bound,
                    })
                );
            }
            // Vertices counted in a record are not rewritten by the game either.
            assert_eq!(
                draw_translated(primitive, AskedDraw::VerticesInRecord(record)),
                Ok(DrawTranslated::Primitives {
                    primitive: PrimitiveType::Triangle,
                    asked: AskedDraw::VerticesInRecord(record),
                    indices: Indices::None,
                })
            );
        }
    }

    #[test]
    fn other_kinds_are_drawn_as_asked() {
        assert_eq!(
            draw_translated(LINE_STRIP, vertices(5, 2)),
            Ok(DrawTranslated::Primitives {
                primitive: PrimitiveType::LineStrip,
                asked: vertices(5, 2),
                indices: Indices::None,
            })
        );
        assert_eq!(
            draw_translated(TRIANGLE_STRIP, INDEXED),
            Ok(DrawTranslated::Primitives {
                primitive: PrimitiveType::TriangleStrip,
                asked: INDEXED,
                indices: Indices::Bound,
            })
        );
    }

    #[test]
    fn rectangles_are_translated_as_rectangles_however_they_are_asked() {
        use crate::translation::rectangles::{CornersFrom, FormOfTheAsk};
        let record = CountsRecord {
            buffer_object: 0x1000,
            byte_offset: 16,
        };
        assert_eq!(
            draw_translated(RECTANGLES, vertices(7, 30)),
            Ok(DrawTranslated::Rectangles(RectanglesAsked::Counted {
                corner_count: 7,
                instance_count: 3,
                corners: CornersFrom::VerticesInOrder { first_corner: 30 },
            }))
        );
        let form = |asked| match draw_translated(RECTANGLES, asked) {
            Ok(DrawTranslated::Rectangles(rectangles)) => rectangles.form(),
            other => panic!("{other:?}"),
        };
        assert_eq!(form(INDEXED), FormOfTheAsk::Indexed);
        assert_eq!(form(AskedDraw::VerticesInRecord(record)), FormOfTheAsk::VerticesInRecord);
        assert_eq!(form(AskedDraw::IndexedInRecord(record)), FormOfTheAsk::IndexedInRecord);
    }

    #[test]
    fn what_metal_lacks_refuses_the_draw() {
        assert_eq!(draw_translated(12, INDEXED), Err(PrimitiveRefused::WithAdjacency { number: 12 }));
        assert_eq!(
            draw_translated(0x23, vertices(9, 0)),
            Err(PrimitiveRefused::Patches { control_point_count: 3 })
        );
        assert_eq!(draw_translated(0, vertices(3, 0)), Err(PrimitiveRefused::Unknown { number: 0 }));
    }

    #[test]
    fn a_mesh_draw_has_no_kind_of_primitive_to_refuse() {
        let record = CountsRecord {
            buffer_object: 0x1000,
            byte_offset: 0,
        };
        for asked in [AskedDraw::MeshThreadgroups([4, 1, 1]), AskedDraw::MeshThreadgroupsInRecord(record)] {
            for primitive in [0, TRIANGLES, QUADS, RECTANGLES, 0x30, u8::MAX] {
                assert_eq!(draw_translated(primitive, asked), Ok(DrawTranslated::Mesh(asked)));
            }
        }
    }

    #[test]
    fn an_index_is_two_or_four_bytes() {
        assert_eq!(index_type(2), Ok(IndexType::Sixteen));
        assert_eq!(index_type(4), Ok(IndexType::ThirtyTwo));
        for other in [0, 1, 3, 8, u32::MAX] {
            assert_eq!(index_type(other), Err(IndexByteCountRefused(other)));
        }
    }
}
