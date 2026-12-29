//! The format of a value of a vertex, from the console's number to Metal's.
//!
//! WRITTEN DOWN, NOT DERIVED: number by number from the console's published list of formats
//! on one side and `MTLVertexFormat` of `Metal/MTLVertexDescriptor.h` on the other, where both
//! say the same components, widths, kind of number and order in memory. A number without a
//! line is refused.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexFormat {
    /// `MTLVertexFormat`.
    pub metal_number: u64,
    pub byte_count: u32,
}

/// The console's number, Metal's number, bytes.
const VERTEX_FORMATS: [(u32, u64, u32); 42] = [
    (2, 31, 16),
    (3, 39, 16),
    (4, 35, 16),
    (6, 30, 12),
    (7, 38, 12),
    (8, 34, 12),
    (10, 27, 8),
    (11, 21, 8),
    (12, 15, 8),
    (13, 24, 8),
    (14, 18, 8),
    (16, 29, 8),
    (17, 37, 8),
    (18, 33, 8),
    (24, 41, 4),
    (26, 54, 4),
    (28, 9, 4),
    (30, 3, 4),
    (31, 12, 4),
    (32, 6, 4),
    (34, 25, 4),
    (35, 19, 4),
    (36, 13, 4),
    (37, 22, 4),
    (38, 16, 4),
    (41, 28, 4),
    (42, 36, 4),
    (43, 32, 4),
    (49, 7, 2),
    (50, 1, 2),
    (51, 10, 2),
    (52, 4, 2),
    (54, 53, 2),
    (56, 51, 2),
    (57, 49, 2),
    (58, 52, 2),
    (59, 50, 2),
    (61, 47, 1),
    (62, 45, 1),
    (63, 48, 1),
    (64, 46, 1),
    (87, 42, 4),
];

pub fn vertex_format(number: u32) -> Option<VertexFormat> {
    VERTEX_FORMATS
        .iter()
        .find(|(of_the_console, ..)| *of_the_console == number)
        .map(|&(_, metal_number, byte_count)| VertexFormat { metal_number, byte_count })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_with_a_line_has_metals_format_and_its_bytes() {
        let float3 = VertexFormat {
            metal_number: 30,
            byte_count: 12,
        };
        assert_eq!(vertex_format(6), Some(float3));
        assert_eq!(vertex_format(9), None, "sixteen bits, four times, of no kind of number");
    }

    #[test]
    fn every_number_stands_once() {
        for (place, (number, ..)) in VERTEX_FORMATS.iter().enumerate() {
            assert!(VERTEX_FORMATS[..place].iter().all(|(before, ..)| before != number), "{number}");
        }
    }
}
