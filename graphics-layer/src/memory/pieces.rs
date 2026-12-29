//! Which pages: the runs of the game's addresses that stand, and where in which buffer each
//! lies. No two pieces overlap. A piece is what one commit or one map call made, or what is
//! left of it after the game took part of it away.
use crate::pass::host::BytesOfTheGame;
use graphics_layer_metal::list::BufferHandle;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Piece {
    pub bytes: BytesOfTheGame,
    pub buffer: BufferHandle,
    /// Where the piece's first byte lies in the buffer.
    pub offset: u64,
}

/// Bytes of one buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InABuffer {
    pub buffer: BufferHandle,
    pub offset: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotInOneBuffer {
    /// No piece holds the first byte.
    InNoPiece,
    /// The bytes begin in a piece and do not lie whole in its buffer, each byte after the
    /// one before.
    NotWholeInOne(Break),
}

/// Where bytes stop lying in one buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Break {
    /// How many of the bytes lie in the buffer before the break.
    pub whole_byte_count: u64,
    /// The last piece before the break.
    pub before: Piece,
    /// The piece that stands where the first ends: nothing where no memory stands there,
    /// else a piece of another buffer or of other bytes of the same one.
    pub after: Option<Piece>,
}

/// A piece the game took bytes of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TakenOut {
    /// The piece as it stood.
    pub stood: Piece,
    /// The part of it that went.
    pub gone: Piece,
}

fn end_of(bytes: BytesOfTheGame) -> u64 {
    bytes.address.saturating_add(bytes.byte_count)
}

impl Piece {
    fn end(&self) -> u64 {
        end_of(self.bytes)
    }

    /// The bytes of the piece from `from` up to `to`, both inside it.
    fn part(&self, from: u64, to: u64) -> Piece {
        Piece {
            bytes: BytesOfTheGame {
                address: from,
                byte_count: to - from,
            },
            buffer: self.buffer,
            offset: self.offset + (from - self.bytes.address),
        }
    }
}

#[derive(Debug, Default)]
pub struct Pieces {
    by_address: BTreeMap<u64, Piece>,
}

impl Pieces {
    pub fn count(&self) -> usize {
        self.by_address.len()
    }

    /// The bytes of a buffer that stand at two addresses: each as a part of the one piece and of the other.
    pub fn standing_twice(&self) -> Vec<(Piece, Piece)> {
        let mut pieces: Vec<Piece> = self.by_address.values().copied().collect();
        pieces.sort_unstable_by_key(|piece| (piece.buffer.0, piece.offset));
        let end = |piece: &Piece| piece.offset + piece.bytes.byte_count;
        let mut twice = Vec::new();
        let mut reaching: Option<Piece> = None;
        for piece in pieces {
            let before = reaching.filter(|before| before.buffer == piece.buffer && end(before) > piece.offset);
            if let Some(before) = before {
                let byte_count = end(&before).min(end(&piece)) - piece.offset;
                let part = |of: Piece| of.part(of.bytes.address + (piece.offset - of.offset), of.bytes.address + (piece.offset - of.offset) + byte_count);
                twice.push((part(before), part(piece)));
            }
            if before.is_none_or(|before| end(&before) < end(&piece)) {
                reaching = Some(piece);
            }
        }
        twice
    }

    /// The piece that holds the byte at `address`.
    pub fn holding(&self, address: u64) -> Option<Piece> {
        let (_, piece) = self.by_address.range(..=address).next_back()?;
        (address < piece.end()).then_some(*piece)
    }

    /// The pieces that hold a byte of `bytes`, in the order of their addresses.
    fn meeting(&self, bytes: BytesOfTheGame) -> impl Iterator<Item = Piece> + '_ {
        let first = self.holding(bytes.address).map_or(bytes.address, |piece| piece.bytes.address);
        self.by_address.range(first..end_of(bytes)).map(|(_, piece)| *piece)
    }

    /// The parts of `bytes` no piece holds, in the order of their addresses.
    pub fn not_standing_in(&self, bytes: BytesOfTheGame) -> Vec<BytesOfTheGame> {
        let mut gaps = Vec::new();
        let mut from = bytes.address;
        for piece in self.meeting(bytes) {
            if piece.bytes.address > from {
                gaps.push(BytesOfTheGame {
                    address: from,
                    byte_count: piece.bytes.address - from,
                });
            }
            from = from.max(piece.end());
        }
        if from < end_of(bytes) {
            gaps.push(BytesOfTheGame {
                address: from,
                byte_count: end_of(bytes) - from,
            });
        }
        gaps
    }

    /// The piece stands from now on. False, and nothing changes, if it has no byte or a
    /// piece that stands holds one of its bytes.
    pub fn stand(&mut self, piece: Piece) -> bool {
        let free = piece.bytes.byte_count != 0 && self.meeting(piece.bytes).next().is_none();
        if free {
            self.by_address.insert(piece.bytes.address, piece);
        }
        free
    }

    /// No byte of `bytes` stands any more. What is left of a piece on either side stands on,
    /// in the same buffer.
    pub fn take_out(&mut self, bytes: BytesOfTheGame) -> Vec<TakenOut> {
        let (from, to) = (bytes.address, end_of(bytes));
        let met: Vec<Piece> = self.meeting(bytes).collect();
        let mut taken = Vec::with_capacity(met.len());
        for stood in met {
            self.by_address.remove(&stood.bytes.address);
            let (gone_from, gone_to) = (from.max(stood.bytes.address), to.min(stood.end()));
            if stood.bytes.address < gone_from {
                let before = stood.part(stood.bytes.address, gone_from);
                self.by_address.insert(before.bytes.address, before);
            }
            if gone_to < stood.end() {
                let after = stood.part(gone_to, stood.end());
                self.by_address.insert(after.bytes.address, after);
            }
            taken.push(TakenOut {
                stood,
                gone: stood.part(gone_from, gone_to),
            });
        }
        taken
    }

    /// Every piece that lies in `buffer` stands no more.
    pub fn take_out_all_in(&mut self, buffer: BufferHandle) -> Vec<Piece> {
        let gone: Vec<Piece> = self.by_address.values().filter(|piece| piece.buffer == buffer).copied().collect();
        for piece in &gone {
            self.by_address.remove(&piece.bytes.address);
        }
        gone
    }

    /// The parts of `bytes` that pieces hold, in the order of their addresses.
    pub fn standing_in(&self, bytes: BytesOfTheGame) -> Vec<Piece> {
        self.meeting(bytes)
            .map(|piece| piece.part(piece.bytes.address.max(bytes.address), piece.end().min(end_of(bytes))))
            .collect()
    }

    /// How many of `bytes`, from the first on, stand in pieces one after the other, in
    /// whatever buffers.
    pub fn standing_from(&self, bytes: BytesOfTheGame) -> u64 {
        let end = end_of(bytes);
        let Some(mut last) = self.holding(bytes.address) else { return 0 };
        while last.end() < end {
            match self.by_address.get(&last.end()) {
                Some(next) => last = *next,
                None => return last.end() - bytes.address,
            }
        }
        bytes.byte_count
    }

    /// The parts of `bytes` in the order of their addresses, as few as there can be: pieces that
    /// continue each other in one buffer are one. Nothing where a byte stands in no piece.
    pub fn holding_all(&self, bytes: BytesOfTheGame) -> Option<Vec<Piece>> {
        if self.standing_from(bytes) != bytes.byte_count {
            return None;
        }
        let mut all: Vec<Piece> = Vec::new();
        for piece in self.standing_in(bytes) {
            match all.last_mut() {
                Some(last) if last.buffer == piece.buffer && last.offset + last.bytes.byte_count == piece.offset => {
                    last.bytes.byte_count += piece.bytes.byte_count
                }
                _ => all.push(piece),
            }
        }
        Some(all)
    }

    /// Where `bytes` lie if one buffer holds them whole, each byte after the one before: in
    /// one piece, or in pieces side by side that continue each other in the buffer.
    pub fn in_one_buffer(&self, bytes: BytesOfTheGame) -> Result<InABuffer, NotInOneBuffer> {
        let first = self.holding(bytes.address).ok_or(NotInOneBuffer::InNoPiece)?;
        let found = InABuffer {
            buffer: first.buffer,
            offset: first.offset + (bytes.address - first.bytes.address),
        };
        let mut last = first;
        while last.end() < end_of(bytes) {
            let next = self.by_address.get(&last.end()).copied();
            match next {
                Some(next) if next.buffer == last.buffer && next.offset == last.offset + last.bytes.byte_count => last = next,
                after => {
                    return Err(NotInOneBuffer::NotWholeInOne(Break {
                        whole_byte_count: last.end() - bytes.address,
                        before: last,
                        after,
                    }));
                }
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: u64 = 0x1_0000;
    const A: BufferHandle = BufferHandle(0xA);
    const B: BufferHandle = BufferHandle(0xB);

    fn bytes(address: u64, byte_count: u64) -> BytesOfTheGame {
        BytesOfTheGame { address, byte_count }
    }

    fn piece(address: u64, byte_count: u64, buffer: BufferHandle, offset: u64) -> Piece {
        Piece {
            bytes: bytes(address, byte_count),
            buffer,
            offset,
        }
    }

    #[test]
    fn bytes_in_a_piece_lie_in_its_buffer_at_the_pieces_offset_plus_their_own() {
        let mut pieces = Pieces::default();
        assert!(pieces.stand(piece(4 * PAGE, 2 * PAGE, A, 8 * PAGE)));
        assert_eq!(
            pieces.in_one_buffer(bytes(4 * PAGE, 2 * PAGE)),
            Ok(InABuffer {
                buffer: A,
                offset: 8 * PAGE
            })
        );
        assert_eq!(
            pieces.in_one_buffer(bytes(5 * PAGE + 4, 16)),
            Ok(InABuffer {
                buffer: A,
                offset: 9 * PAGE + 4
            })
        );
        assert_eq!(pieces.in_one_buffer(bytes(4 * PAGE - 1, 2)), Err(NotInOneBuffer::InNoPiece));
        assert_eq!(pieces.in_one_buffer(bytes(6 * PAGE, 1)), Err(NotInOneBuffer::InNoPiece));
        assert_eq!(
            pieces.in_one_buffer(bytes(6 * PAGE - 1, 2)),
            Err(NotInOneBuffer::NotWholeInOne(Break {
                whole_byte_count: 1,
                before: piece(4 * PAGE, 2 * PAGE, A, 8 * PAGE),
                after: None,
            }))
        );
    }

    #[test]
    fn bytes_are_held_in_as_few_parts_as_continue_each_other_and_not_at_all_with_a_hole() {
        let mut pieces = Pieces::default();
        assert!(pieces.stand(piece(PAGE, PAGE, A, 0)));
        assert!(pieces.stand(piece(2 * PAGE, PAGE, A, PAGE)));
        assert!(pieces.stand(piece(3 * PAGE, PAGE, A, 5 * PAGE)));
        assert!(pieces.stand(piece(5 * PAGE, PAGE, A, 6 * PAGE)));
        assert_eq!(
            pieces.holding_all(bytes(PAGE + 8, 2 * PAGE)),
            Some(vec![piece(PAGE + 8, 2 * PAGE - 8, A, 8), piece(3 * PAGE, 8, A, 5 * PAGE)])
        );
        assert_eq!(pieces.holding_all(bytes(3 * PAGE, 3 * PAGE)), None);
    }

    #[test]
    fn views_side_by_side_are_one_range_only_where_they_continue_each_other_in_one_buffer() {
        let mut pieces = Pieces::default();
        // Three views of one section: the second continues the first, the third does not.
        assert!(pieces.stand(piece(PAGE, PAGE, A, 0)));
        assert!(pieces.stand(piece(2 * PAGE, PAGE, A, PAGE)));
        assert!(pieces.stand(piece(3 * PAGE, PAGE, A, 5 * PAGE)));
        // A view of another section that happens to have the next offset.
        assert!(pieces.stand(piece(4 * PAGE, PAGE, B, 6 * PAGE)));
        assert_eq!(
            pieces.in_one_buffer(bytes(PAGE + 8, 2 * PAGE - 8)),
            Ok(InABuffer { buffer: A, offset: 8 })
        );
        // Into other bytes of the same section, from the first view on: the break is after two.
        assert_eq!(
            pieces.in_one_buffer(bytes(PAGE + 8, 2 * PAGE)),
            Err(NotInOneBuffer::NotWholeInOne(Break {
                whole_byte_count: 2 * PAGE - 8,
                before: piece(2 * PAGE, PAGE, A, PAGE),
                after: Some(piece(3 * PAGE, PAGE, A, 5 * PAGE)),
            }))
        );
        // Into the other section.
        assert_eq!(
            pieces.in_one_buffer(bytes(3 * PAGE, 2 * PAGE)),
            Err(NotInOneBuffer::NotWholeInOne(Break {
                whole_byte_count: PAGE,
                before: piece(3 * PAGE, PAGE, A, 5 * PAGE),
                after: Some(piece(4 * PAGE, PAGE, B, 6 * PAGE)),
            }))
        );
    }

    #[test]
    fn bytes_stand_as_far_as_pieces_follow_each_other_in_whatever_buffers() {
        let mut pieces = Pieces::default();
        assert!(pieces.stand(piece(PAGE, PAGE, A, 0)));
        assert!(pieces.stand(piece(2 * PAGE, PAGE, B, 7 * PAGE)));
        assert!(pieces.stand(piece(4 * PAGE, PAGE, B, 0)));
        assert_eq!(pieces.standing_from(bytes(PAGE + 8, 2 * PAGE - 8)), 2 * PAGE - 8);
        assert_eq!(pieces.standing_from(bytes(PAGE + 8, 4 * PAGE)), 2 * PAGE - 8);
        assert_eq!(pieces.standing_from(bytes(3 * PAGE, PAGE)), 0);
    }

    #[test]
    fn bytes_of_a_buffer_at_two_addresses_are_told_with_both() {
        let (one, other) = (BufferHandle(1), BufferHandle(2));
        let mut pieces = Pieces::default();
        for piece in [piece(100, 40, one, 0), piece(300, 20, one, 30), piece(500, 40, other, 0), piece(700, 5, one, 60)] {
            assert!(pieces.stand(piece));
        }
        assert_eq!(pieces.standing_twice(), [(piece(130, 10, one, 30), piece(300, 10, one, 30))]);
    }

    #[test]
    fn a_piece_stands_only_where_none_does() {
        let mut pieces = Pieces::default();
        assert!(pieces.stand(piece(2 * PAGE, 2 * PAGE, A, 0)));
        assert!(!pieces.stand(piece(3 * PAGE, 2 * PAGE, B, 0)));
        assert!(!pieces.stand(piece(PAGE, PAGE + 1, B, 0)));
        assert!(!pieces.stand(piece(PAGE, 0, B, 0)));
        assert!(pieces.stand(piece(PAGE, PAGE, B, 0)));
        assert_eq!(pieces.count(), 2);
    }

    #[test]
    fn the_parts_of_a_range_that_no_piece_holds_are_told_in_order() {
        let mut pieces = Pieces::default();
        assert!(pieces.stand(piece(2 * PAGE, PAGE, A, 0)));
        assert!(pieces.stand(piece(4 * PAGE, PAGE, A, PAGE)));
        assert_eq!(
            pieces.not_standing_in(bytes(PAGE, 5 * PAGE)),
            [bytes(PAGE, PAGE), bytes(3 * PAGE, PAGE), bytes(5 * PAGE, PAGE)]
        );
        assert_eq!(pieces.not_standing_in(bytes(2 * PAGE, PAGE)), []);
        assert_eq!(pieces.not_standing_in(bytes(2 * PAGE + 8, PAGE)), [bytes(3 * PAGE, 8)]);
        assert_eq!(pieces.not_standing_in(bytes(7 * PAGE, PAGE)), [bytes(7 * PAGE, PAGE)]);
    }

    #[test]
    fn what_is_left_of_a_piece_on_either_side_of_what_went_stands_on_in_its_buffer() {
        let mut pieces = Pieces::default();
        let stood = piece(PAGE, 4 * PAGE, A, 16 * PAGE);
        assert!(pieces.stand(stood));
        let taken = pieces.take_out(bytes(2 * PAGE, PAGE));
        assert_eq!(
            taken,
            [TakenOut {
                stood,
                gone: piece(2 * PAGE, PAGE, A, 17 * PAGE)
            }]
        );
        assert_eq!(pieces.holding(PAGE), Some(piece(PAGE, PAGE, A, 16 * PAGE)));
        assert_eq!(pieces.holding(2 * PAGE), None);
        assert_eq!(pieces.holding(4 * PAGE + 1), Some(piece(3 * PAGE, 2 * PAGE, A, 18 * PAGE)));
        // The two that are left do not continue each other across what went.
        assert!(matches!(
            pieces.in_one_buffer(bytes(PAGE, 3 * PAGE)),
            Err(NotInOneBuffer::NotWholeInOne(Break {
                whole_byte_count: PAGE,
                after: None,
                ..
            }))
        ));
        assert_eq!(pieces.take_out(bytes(2 * PAGE, PAGE)), []);
    }

    #[test]
    fn a_range_that_meets_several_pieces_takes_its_part_of_each() {
        let mut pieces = Pieces::default();
        assert!(pieces.stand(piece(PAGE, PAGE, A, 0)));
        assert!(pieces.stand(piece(2 * PAGE, PAGE, B, 0)));
        assert!(pieces.stand(piece(4 * PAGE, PAGE, B, PAGE)));
        let gone: Vec<Piece> = pieces
            .take_out(bytes(PAGE + 8, 4 * PAGE))
            .into_iter()
            .map(|taken| taken.gone)
            .collect();
        assert_eq!(
            gone,
            [
                piece(PAGE + 8, PAGE - 8, A, 8),
                piece(2 * PAGE, PAGE, B, 0),
                piece(4 * PAGE, PAGE, B, PAGE)
            ]
        );
        assert_eq!(pieces.count(), 1);
        assert_eq!(pieces.holding(PAGE), Some(piece(PAGE, 8, A, 0)));
    }

    #[test]
    fn every_piece_of_a_buffer_goes_with_it() {
        let mut pieces = Pieces::default();
        assert!(pieces.stand(piece(PAGE, PAGE, A, 0)));
        assert!(pieces.stand(piece(2 * PAGE, PAGE, B, 0)));
        assert!(pieces.stand(piece(9 * PAGE, PAGE, A, PAGE)));
        assert_eq!(pieces.take_out_all_in(A), [piece(PAGE, PAGE, A, 0), piece(9 * PAGE, PAGE, A, PAGE)]);
        assert_eq!(pieces.count(), 1);
    }
}
