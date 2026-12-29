//! The position and index formats of a geometry description, by the numbers the game hands
//! the builder, as the forms the kernel that makes triangles reads
//! (`graphics_layer_metal::ray_triangles`).
//!
//! Only what this game was seen to hand over (16 and 53) and the plain forms beside them are
//! taken; any other number refuses the structure and is counted, so a run names it.

use graphics_layer_metal::ray_triangles::{IndexForm, PositionForm};

pub fn position_form_of_format(number: u32) -> Option<PositionForm> {
    match number {
        6 => Some(PositionForm::Float3),
        16 => Some(PositionForm::Quantised),
        _ => None,
    }
}

pub fn index_form_of_format(number: u32) -> Option<IndexForm> {
    match number {
        0 => Some(IndexForm::None),
        57 => Some(IndexForm::Bits16),
        42 => Some(IndexForm::Bits32),
        53 => Some(IndexForm::Packed),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_formats_taken_have_a_form() {
        assert_eq!(position_form_of_format(16), Some(PositionForm::Quantised));
        assert_eq!(position_form_of_format(10), None);
        assert_eq!(index_form_of_format(53), Some(IndexForm::Packed));
        assert_eq!(index_form_of_format(41), None);
    }
}
