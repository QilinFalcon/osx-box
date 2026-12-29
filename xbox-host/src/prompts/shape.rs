//! A drawing in one colour as the bytes of a movie's shape (`DefineShape3` of the public SWF
//! format), in twips.
use super::outline::{Edge, Outline, Point};

pub type Colour = [u8; 4];

/// The widest signed number the format has for a place, and for the way of an edge.
const WIDEST_PLACE: u32 = 31;
const WIDEST_EDGE: u32 = 17;
const STARTS_ELSEWHERE: u32 = 0b00001;
const NAMES_ITS_FILL: u32 = 0b00010;

/// Written from the highest bit of each byte.
#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    free: u32,
}

impl Bits {
    fn put(&mut self, value: u32, count: u32) {
        for bit in (0..count).rev() {
            if self.free == 0 {
                self.bytes.push(0);
                self.free = 8;
            }
            self.free -= 1;
            if let Some(last) = self.bytes.last_mut() {
                *last |= ((value >> bit & 1) as u8) << self.free;
            }
        }
    }

    fn put_all(&mut self, values: &[i32], count: u32) {
        values.iter().for_each(|value| self.put(value.cast_unsigned(), count));
    }

    /// The next bits begin a new byte.
    fn put_bytes(&mut self, bytes: &[u8]) {
        self.bytes.extend(bytes);
        self.free = 0;
    }
}

/// The bits that hold each of the values and its sign.
fn width(values: &[i32]) -> u32 {
    values.iter().map(|value| 33 - (value ^ (value >> 31)).leading_zeros()).max().unwrap_or(1)
}

fn whole([x, y]: Point) -> [i32; 2] {
    [x.round() as i32, y.round() as i32]
}

fn way(from: [i32; 2], to: [i32; 2]) -> [i32; 2] {
    [to[0].wrapping_sub(from[0]), to[1].wrapping_sub(from[1])]
}

/// What follows the shape's number; nothing where a coordinate is too large for the format.
/// Every edge has the colour as its fill 0, as the game's own shapes do.
pub fn shape(colour: Colour, outlines: &[Outline]) -> Option<Vec<u8>> {
    let points: Vec<[i32; 2]> = outlines.iter().flat_map(Outline::points).map(whole).collect();
    let ends = |axis: usize| {
        let values = points.iter().map(|point| point[axis]);
        [values.clone().min().unwrap_or(0), values.max().unwrap_or(0)]
    };
    let bounds = [ends(0), ends(1)].concat();
    let mut bits = Bits::default();
    let count = width(&bounds);
    if count > WIDEST_PLACE {
        return None;
    }
    bits.put(count, 5);
    bits.put_all(&bounds, count);
    // One plain fill, no lines, one bit for the number of a fill and none for that of a line.
    bits.free = 0;
    bits.put_bytes(&[1, 0]);
    bits.put_bytes(&colour);
    bits.put_bytes(&[0, 0x10]);
    for (index, outline) in outlines.iter().enumerate() {
        let start = whole(outline.start);
        bits.put(0, 1);
        bits.put(if index == 0 { NAMES_ITS_FILL | STARTS_ELSEWHERE } else { STARTS_ELSEWHERE }, 5);
        let count = width(&start);
        bits.put(count, 5);
        bits.put_all(&start, count);
        if index == 0 {
            bits.put(1, 1);
        }
        let mut at = start;
        for edge in &outline.edges {
            let to = whole(edge.to());
            let (is_line, ways) = match edge {
                Edge::Line(_) if to == at => continue,
                Edge::Line(_) => (true, way(at, to).to_vec()),
                Edge::Curve { control, .. } => (false, [way(at, whole(*control)), way(whole(*control), to)].concat()),
            };
            let count = width(&ways).max(2);
            if count > WIDEST_EDGE {
                return None;
            }
            // An edge, a line or a curve; a line in its general form, which names both ways.
            bits.put(if is_line { 0b11 } else { 0b10 }, 2);
            bits.put(count - 2, 4);
            if is_line {
                bits.put(1, 1);
            }
            bits.put_all(&ways, count);
            at = to;
        }
    }
    bits.put(0, 6);
    Some(bits.bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_square_is_written_as_the_format_says() {
        let square = Outline::closed([0.0, 0.0], [[2.0, 0.0], [2.0, 2.0], [0.0, 2.0], [0.0, 0.0]].map(Edge::Line).to_vec());
        let written = shape([1, 2, 3, 4], &[square]).unwrap();
        // 5 bits for the width 3, then 0, 2, 0, 2 in 3 bits each.
        assert_eq!(written[..3], [0b00011_000, 0b010_000_01, 0b0_0000000]);
        assert_eq!(written[3..11], [1, 0, 1, 2, 3, 4, 0, 0x10]);
        // A move with a fill to 0, 0 in 1 bit; fill 1; then a line of 3 bits, general, by 2, 0.
        assert_eq!(written[11..15], [0b0_00011_00, 0b001_0_0_1_11, 0b0001_1_010, 0b000_11_000]);
    }

    #[test]
    fn what_is_too_large_is_refused() {
        let far = Outline::closed([0.0; 2], vec![Edge::Line([70_000.0, 0.0]), Edge::Line([0.0; 2])]);
        assert_eq!(shape([0; 4], &[far]), None);
        assert!(shape([0; 4], &[]).is_some());
    }
}
