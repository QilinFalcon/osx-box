//! A bottom level's triangles in the pool, as a tracing program finds them.
//!
//! The translated programs fix this: dword 0 is the count of geometries G, dwords 1 to G the
//! first triangle of each, dword G + 1 the count of all triangles; from byte 4 (G + 2) on, 36
//! bytes a triangle, three corners of three floats in the order of its indices, placed by the
//! geometry's transform. The bottom level itself is built from the same triangles.
//!
//! A geometry without a triangle holds one at the origin, which no ray meets: Metal takes no
//! empty geometry, and every geometry keeps its number.

use graphics_layer_metal::ray_structures::GeometryTriangles;
use graphics_layer_metal::ray_triangles::TRIANGLE_BYTE_COUNT;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriangleCopy {
    pub geometries: Vec<GeometryTriangles>,
}

impl TriangleCopy {
    /// From the triangles of each geometry and whether it is opaque, in the game's order.
    pub fn of(geometries: impl IntoIterator<Item = (u32, bool)>) -> Self {
        let mut first_triangle = 0;
        let geometries = geometries
            .into_iter()
            .map(|(triangle_count, is_opaque)| {
                let geometry = GeometryTriangles {
                    first_triangle,
                    triangle_count: triangle_count.max(1),
                    is_opaque,
                };
                first_triangle += geometry.triangle_count;
                geometry
            })
            .collect();
        Self { geometries }
    }

    pub fn triangle_count(&self) -> u64 {
        self.geometries.iter().map(|geometry| u64::from(geometry.triangle_count)).sum()
    }

    pub fn triangles_at(&self) -> u64 {
        4 * (self.geometries.len() as u64 + 2)
    }

    pub fn byte_count(&self) -> u64 {
        self.triangles_at() + TRIANGLE_BYTE_COUNT * self.triangle_count()
    }

    /// Where the triangles of geometry `index` begin, from the start of the copy.
    pub fn triangles_of_geometry_at(&self, index: usize) -> u64 {
        self.triangles_at() + TRIANGLE_BYTE_COUNT * u64::from(self.geometries[index].first_triangle)
    }

    /// The dwords in front of the triangles.
    pub fn leading_bytes(&self) -> Vec<u8> {
        let first_triangles = self.geometries.iter().map(|geometry| geometry.first_triangle);
        [self.geometries.len() as u32]
            .into_iter()
            .chain(first_triangles)
            .chain([self.triangle_count() as u32])
            .flat_map(u32::to_le_bytes)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_finds_each_geometrys_triangles_by_the_leading_dwords() {
        let copy = TriangleCopy::of([(5, true), (0, false), (2, true)]);
        let words: Vec<u32> = copy
            .leading_bytes()
            .as_chunks::<4>()
            .0
            .iter()
            .map(|word| u32::from_le_bytes(*word))
            .collect();
        assert_eq!(words, vec![3, 0, 5, 6, 8]);
        assert_eq!((copy.triangles_at(), copy.byte_count()), (20, 20 + 36 * 8));
        assert_eq!(copy.triangles_of_geometry_at(2), 20 + 36 * 6);
        assert_eq!(
            copy.geometries[1].triangle_count, 1,
            "an empty geometry holds one triangle no ray meets"
        );
    }
}
