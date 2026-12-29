//! A list's wait for a value in the game's memory, which a list of another queue writes at its
//! end.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Comparison {
    Never,
    Less,
    Equal,
    LessOrEqual,
    Greater,
    NotEqual,
    GreaterOrEqual,
    Always,
}

impl Comparison {
    /// By the number the console's interface gives a comparison (1 to 8).
    pub const fn of_number(number: u32) -> Option<Self> {
        Some(match number {
            1 => Self::Never,
            2 => Self::Less,
            3 => Self::Equal,
            4 => Self::LessOrEqual,
            5 => Self::Greater,
            6 => Self::NotEqual,
            7 => Self::GreaterOrEqual,
            8 => Self::Always,
            _ => return None,
        })
    }

    pub const fn holds(self, value: u64, reference: u64) -> bool {
        match self {
            Self::Never => false,
            Self::Less => value < reference,
            Self::Equal => value == reference,
            Self::LessOrEqual => value <= reference,
            Self::Greater => value > reference,
            Self::NotEqual => value != reference,
            Self::GreaterOrEqual => value >= reference,
            Self::Always => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ValueSize {
    FourBytes,
    EightBytes,
}

impl ValueSize {
    pub const fn byte_count(self) -> u64 {
        match self {
            Self::FourBytes => 4,
            Self::EightBytes => 8,
        }
    }
}

/// A value of the game's memory by its place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValuePlace {
    pub address: u64,
    pub size: ValueSize,
}

impl ValuePlace {
    pub const fn overlaps(self, other: Self) -> bool {
        self.address < other.address.saturating_add(other.size.byte_count())
            && other.address < self.address.saturating_add(self.size.byte_count())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueWait {
    pub place: ValuePlace,
    pub comparison: Comparison,
    pub mask: u64,
    pub reference: u64,
}

impl ValueWait {
    pub const fn holds_for(&self, value: u64) -> bool {
        self.comparison.holds(value & self.mask, self.reference)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WrittenValue {
    Known(u64),
    /// The clock of the GPU when the work has run.
    TimeOfTheGpu,
    /// The game's own clock, the processor's counter, when the work has run.
    TimeOfTheProcessor,
}

/// A value a list writes once all its work has run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ValueWrite {
    pub place: ValuePlace,
    pub value: WrittenValue,
}

impl ValueWrite {
    /// Whether the wait holds once this is written, as far as that is known before: the write
    /// covers all the wait reads and its value is known.
    pub fn is_known_to_meet(&self, wait: &ValueWait) -> bool {
        let covers = self.place.address == wait.place.address && self.place.size.byte_count() >= wait.place.size.byte_count();
        let WrittenValue::Known(value) = self.value else { return false };
        let read = match wait.place.size {
            ValueSize::FourBytes => value & u64::from(u32::MAX),
            ValueSize::EightBytes => value,
        };
        covers && wait.holds_for(read)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_comparison_outside_the_eight_has_no_meaning() {
        assert_eq!(Comparison::of_number(0), None);
        assert_eq!(Comparison::of_number(9), None);
        assert_eq!(Comparison::of_number(7), Some(Comparison::GreaterOrEqual));
    }

    #[test]
    fn the_mask_is_laid_on_the_memory_and_not_on_the_reference() {
        let place = ValuePlace {
            address: 0x1000,
            size: ValueSize::FourBytes,
        };
        let wait = ValueWait {
            place,
            comparison: Comparison::Equal,
            mask: 0xff,
            reference: 0x12,
        };
        assert!(wait.holds_for(0xab12));
        assert!(!ValueWait { reference: 0xab12, ..wait }.holds_for(0xab12));
    }

    #[test]
    fn a_write_meets_a_wait_only_by_what_is_known_of_it() {
        let eight = ValuePlace {
            address: 0x1000,
            size: ValueSize::EightBytes,
        };
        let four = ValuePlace {
            address: 0x1000,
            size: ValueSize::FourBytes,
        };
        let wait = ValueWait {
            place: four,
            comparison: Comparison::Equal,
            mask: u64::MAX,
            reference: 5,
        };
        let write = ValueWrite {
            place: eight,
            value: WrittenValue::Known(0x1_0000_0005),
        };
        assert!(write.is_known_to_meet(&wait));
        assert!(
            !ValueWrite {
                value: WrittenValue::TimeOfTheGpu,
                ..write
            }
            .is_known_to_meet(&wait)
        );
        assert!(!ValueWrite { place: four, ..write }.is_known_to_meet(&ValueWait { place: eight, ..wait }));
    }

    #[test]
    fn places_overlap_by_their_bytes() {
        let eight = ValuePlace {
            address: 0x1000,
            size: ValueSize::EightBytes,
        };
        let last_four = ValuePlace {
            address: 0x1004,
            size: ValueSize::FourBytes,
        };
        let behind = ValuePlace {
            address: 0x1008,
            size: ValueSize::FourBytes,
        };
        assert!(eight.overlaps(last_four) && last_four.overlaps(eight));
        assert!(!eight.overlaps(behind) && !behind.overlaps(eight));
    }
}
