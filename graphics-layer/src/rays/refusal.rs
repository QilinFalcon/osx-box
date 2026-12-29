//! Why a structure is not built. Each is counted by name; none is an error of the game.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Refusal {
    /// A record of the call cannot be read.
    Unreadable,
    /// Descriptions through an array of pointers: the game hands arrays.
    DescriptionsByPointer,
    /// Boxes for a program of the game's to test: the game has none.
    NotTriangles,
    VertexFormatWithNoForm,
    IndexFormatWithNoForm,
    /// A stride smaller than a vertex, or not on the vertex's alignment.
    Stride,
    /// More geometries or instances than one build is allowed here.
    TooMany,
    /// A packed index buffer that names a block or an index outside itself.
    PackedIndicesOutsideTheirBuffer,
    /// The vertices a bottom level is built from are not memory the base holds resident, whole.
    VerticesNotResident,
    /// As `VerticesNotResident`, for the indices.
    IndicesNotResident,
    /// The base gave no structure or no memory of the layer's.
    NoMemory,
    /// The pool of triangles has no free range of the size: its size is the cap on what all
    /// bottom levels together may take.
    PoolFull,
    /// A build that needs more scratch than the layer keeps.
    ScratchTooSmall,
    /// An update where no bottom level of the layer's stands at the target nor at the
    /// source: never built here, or its build was refused.
    NothingToUpdate,
    /// An update with other geometries, or another use, than the structure was built with.
    UpdateOfAnotherShape,
    /// An update of a structure whose build did not allow one, or that does not allow the next.
    UpdateNotAllowed,
    /// A bottom level without a geometry.
    NoGeometry,
    /// A copy of a structure that does not stand, of a top level, or onto itself.
    NothingToCopy,
}

impl Refusal {
    pub const ALL: [Self; 18] = [
        Self::Unreadable,
        Self::DescriptionsByPointer,
        Self::NotTriangles,
        Self::VertexFormatWithNoForm,
        Self::IndexFormatWithNoForm,
        Self::Stride,
        Self::TooMany,
        Self::PackedIndicesOutsideTheirBuffer,
        Self::VerticesNotResident,
        Self::IndicesNotResident,
        Self::NoMemory,
        Self::PoolFull,
        Self::ScratchTooSmall,
        Self::NothingToUpdate,
        Self::UpdateOfAnotherShape,
        Self::UpdateNotAllowed,
        Self::NoGeometry,
        Self::NothingToCopy,
    ];

    pub const fn in_words(self) -> &'static str {
        match self {
            Self::Unreadable => "a record of the call cannot be read",
            Self::DescriptionsByPointer => "descriptions through an array of pointers",
            Self::NotTriangles => "a geometry that is not triangles",
            Self::VertexFormatWithNoForm => "a vertex format the layer has no form for",
            Self::IndexFormatWithNoForm => "an index format the layer has no form for",
            Self::Stride => "a stride below the vertex or off its alignment",
            Self::TooMany => "more geometries or instances than a build is allowed",
            Self::PackedIndicesOutsideTheirBuffer => "packed indices that point outside their buffer",
            Self::VerticesNotResident => "the vertices of a build are not held resident (`ray_inputs_of_the_book` says why)",
            Self::IndicesNotResident => "the indices of a build are not held resident (`ray_inputs_of_the_book` says why)",
            Self::NoMemory => "no structure or memory of the layer's",
            Self::PoolFull => "the pool of triangles is full",
            Self::ScratchTooSmall => "a build that needs more scratch than the layer keeps",
            Self::NothingToUpdate => {
                "an update where no bottom level of the layer's stands at the target or the source (never built, or its build was refused)"
            }
            Self::UpdateOfAnotherShape => "an update with other geometries or another use than the build had",
            Self::UpdateNotAllowed => "an update the build's options do not allow",
            Self::NoGeometry => "a bottom level without a geometry",
            Self::NothingToCopy => "a copy of nothing built, of a top level, or onto itself",
        }
    }

    pub fn index(self) -> usize {
        Self::ALL
            .iter()
            .position(|refusal| *refusal == self)
            .expect("every refusal is in ALL")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_refusal_has_its_own_place_and_words() {
        for (index, refusal) in Refusal::ALL.into_iter().enumerate() {
            assert_eq!(refusal.index(), index);
            assert!(Refusal::ALL.iter().filter(|other| other.in_words() == refusal.in_words()).count() == 1);
        }
    }
}
