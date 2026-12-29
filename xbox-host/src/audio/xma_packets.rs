//! How a stream of XMA2 lies in its packets, by Microsoft's public description of the format
//! and the game's own search for a place in it. A packet is 2,048 bytes; its first 32 bits
//! say how many frames begin in it, how many bits of the frame before lie in front of the
//! first of them, and how many packets of other streams lie before the stream's next one.
//! Each frame begins with its length in bits and ends with whether another one that ends in
//! the same packet follows.

pub const PACKET_BYTE_COUNT: usize = 2048;
const PACKET_BIT_COUNT: usize = PACKET_BYTE_COUNT * 8;
const HEADER_BIT_COUNT: usize = 32;
const LENGTH_BIT_COUNT: usize = 15;

/// A frame's bits, from the first bit of `bytes`, and where the next frame begins; nothing
/// where this is the last.
#[derive(Debug, PartialEq, Eq)]
pub struct Frame {
    pub bytes: Vec<u8>,
    pub bit_count: usize,
    pub next: Option<usize>,
}

pub struct Packets<'a>(pub &'a [u8]);

impl Packets<'_> {
    fn packet(&self, index: usize) -> Option<&[u8]> {
        self.0.get(index * PACKET_BYTE_COUNT..(index + 1) * PACKET_BYTE_COUNT)
    }

    /// The stream's next packet behind this one.
    fn behind(&self, index: usize) -> Option<usize> {
        let next = index + 1 + usize::from(self.packet(index)?[3]);
        self.packet(next).map(|_| next)
    }

    /// Bits of the frame before in front of the packet's first.
    fn left_of_the_frame_before(&self, index: usize) -> Option<usize> {
        let header = self.packet(index)?;
        Some((usize::from(header[0]) & 3) << 13 | usize::from(header[1]) << 5 | usize::from(header[2]) >> 3)
    }

    /// `bit_count` bits from `at` on, over the headers of the packets they reach into, and
    /// where they end.
    fn bits(&self, mut at: usize, bit_count: usize) -> Option<(Vec<u8>, usize)> {
        let mut bytes = Vec::with_capacity(bit_count.div_ceil(8));
        let (mut gathered, mut gathered_count) = (0_u32, 0);
        let mut left = bit_count;
        while left > 0 {
            if at.is_multiple_of(PACKET_BIT_COUNT) {
                at = self.behind(at / PACKET_BIT_COUNT - 1)? * PACKET_BIT_COUNT + HEADER_BIT_COUNT;
            }
            let count = (8 - at % 8).min(left);
            let byte = u32::from(*self.0.get(at / 8)?);
            gathered = gathered << count | byte >> (8 - at % 8 - count) & ((1 << count) - 1);
            gathered_count += count;
            if gathered_count >= 8 {
                gathered_count -= 8;
                bytes.push((gathered >> gathered_count) as u8);
            }
            at += count;
            left -= count;
        }
        if gathered_count > 0 {
            bytes.push((gathered << (8 - gathered_count)) as u8);
        }
        Some((bytes, at))
    }

    /// The frame that begins at bit `at`; nothing where it is not whole.
    pub fn frame(&self, at: usize) -> Option<Frame> {
        let (length, _) = self.bits(at, LENGTH_BIT_COUNT)?;
        let bit_count = usize::from(u16::from_be_bytes([length[0], length[1]]) >> 1);
        if bit_count <= LENGTH_BIT_COUNT {
            return None;
        }
        let (bytes, end) = self.bits(at, bit_count)?;
        let another_ends_here = bytes[(bit_count - 1) / 8] >> (7 - (bit_count - 1) % 8) & 1 == 1;
        let next = if another_ends_here {
            Some(end)
        } else {
            // What is left of the packet is the next frame's where the next packet goes on
            // with it, and nothing where it does not.
            let packet = self.behind((end - 1) / PACKET_BIT_COUNT);
            packet.and_then(|packet| match self.left_of_the_frame_before(packet)? {
                0 => Some(packet * PACKET_BIT_COUNT + HEADER_BIT_COUNT),
                _ => Some(end),
            })
        };
        Some(Frame { bytes, bit_count, next })
    }

    /// Where the first frame that begins in the first packet does.
    pub fn first(&self) -> Option<usize> {
        Some(HEADER_BIT_COUNT + self.left_of_the_frame_before(0)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes numbers bit by bit.
    fn put(packets: &mut [u8], at: usize, count: usize, value: usize) {
        for bit in 0..count {
            packets[(at + bit) / 8] |= ((value >> (count - 1 - bit) & 1) as u8) << (7 - (at + bit) % 8);
        }
    }

    #[test]
    fn frames_go_on_in_the_streams_next_packet_and_end_with_the_last() {
        // Three packets, the second another stream's. The first frame has 100 bits, the second
        // 16,384, of which 116 less than a packet's lie in the first; the third is alone.
        let mut packets = vec![0; 3 * PACKET_BYTE_COUNT];
        packets[3] = 1;
        let in_the_first = PACKET_BIT_COUNT - 132;
        let in_the_third = 16_384 - in_the_first;
        put(&mut packets, 32, 15, 100);
        put(&mut packets, 132, 15, 16_384);
        let third = 2 * PACKET_BIT_COUNT;
        put(&mut packets, third + 6, 15, in_the_third);
        put(&mut packets, third + 32, 8, 0xa5);
        put(&mut packets, third + 32 + in_the_third - 1, 1, 1);
        put(&mut packets, third + 32 + in_the_third, 15, 20);

        let packets = Packets(&packets);
        assert_eq!(packets.first(), Some(32));
        let first = packets.frame(32).unwrap();
        assert_eq!((first.bit_count, first.next), (100, Some(132)));
        let second = packets.frame(132).unwrap();
        assert_eq!((second.bytes.len(), second.next), (2048, Some(third + 32 + in_the_third)));
        let (place, shift) = (in_the_first / 8, in_the_first % 8);
        assert_eq!((second.bytes[place] << shift) | (second.bytes[place + 1].unbounded_shr(8 - shift as u32)), 0xa5);
        assert_eq!(packets.frame(second.next.unwrap()).unwrap().next, None);
        assert_eq!(packets.frame(third + 32 + in_the_third + 20), None);
    }
}
