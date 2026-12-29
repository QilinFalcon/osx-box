//! Metal's stage sets and barrier options, with the values Metal gives them.
use std::ops::{BitAnd, BitOr, BitOrAssign, Not};

/// A set of `MTLStages`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Stages(u64);

impl Stages {
    pub const NONE: Stages = Stages(0);
    pub const VERTEX: Stages = Stages(1);
    pub const FRAGMENT: Stages = Stages(1 << 1);
    pub const OBJECT: Stages = Stages(1 << 3);
    pub const MESH: Stages = Stages(1 << 4);
    pub const DISPATCH: Stages = Stages(1 << 27);
    pub const BLIT: Stages = Stages(1 << 28);
    pub const ACCELERATION_STRUCTURE: Stages = Stages(1 << 29);
    /// The queue's own changes of what memory a sparse texture has. No stage of an encoder:
    /// a barrier names it only as work of the queue to wait for.
    pub const RESOURCE_STATE: Stages = Stages(1 << 26);
    /// Everything before rasterisation.
    pub const GEOMETRY: Stages = Self::VERTEX.with(Self::OBJECT).with(Self::MESH);
    /// Every stage a shader runs in.
    pub const SHADING: Stages = Self::GEOMETRY.with(Self::FRAGMENT).with(Self::DISPATCH);
    pub const ALL: Stages = Self::SHADING.with(Self::BLIT).with(Self::ACCELERATION_STRUCTURE);

    /// Whether every stage of this set is one of `other`.
    pub fn is_within(self, other: Stages) -> bool {
        self.0 & !other.0 == 0
    }

    /// Both sets together, for constants (`|` does the same elsewhere).
    pub const fn with(self, other: Stages) -> Stages {
        Stages(self.0 | other.0)
    }

    /// The stages a value read from elsewhere names, if it names only stages this crate knows.
    pub fn from_bits(bits: u64) -> Option<Stages> {
        (bits & !(Self::ALL.0 | Self::RESOURCE_STATE.0) == 0).then_some(Stages(bits))
    }

    /// The value Metal takes.
    pub fn bits(self) -> u64 {
        self.0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn intersects(self, other: Stages) -> bool {
        self.0 & other.0 != 0
    }
}

impl BitOr for Stages {
    type Output = Stages;

    fn bitor(self, other: Stages) -> Stages {
        Stages(self.0 | other.0)
    }
}

impl BitOrAssign for Stages {
    fn bitor_assign(&mut self, other: Stages) {
        self.0 |= other.0;
    }
}

impl BitAnd for Stages {
    type Output = Stages;

    fn bitand(self, other: Stages) -> Stages {
        Stages(self.0 & other.0)
    }
}

impl Not for Stages {
    type Output = Stages;

    fn not(self) -> Stages {
        Stages(!self.0 & Self::ALL.0)
    }
}

/// What a barrier makes visible besides ordering the stages (`MTL4VisibilityOptions`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Visibility {
    /// Later work sees what earlier work wrote to the same memory.
    Device = 1,
    /// As `Device`, and the memory may have had another owner (resources placed on one heap).
    DeviceAndResourceAlias = 3,
}

impl Visibility {
    pub fn from_bits(bits: u64) -> Option<Visibility> {
        [Visibility::Device, Visibility::DeviceAndResourceAlias]
            .into_iter()
            .find(|visibility| visibility.bits() == bits)
    }

    /// The value Metal takes.
    pub fn bits(self) -> u64 {
        self as u64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_known_stages_are_read_from_bits() {
        assert_eq!(Stages::from_bits(Stages::DISPATCH.bits()), Some(Stages::DISPATCH));
        assert_eq!(Stages::from_bits(1 << 40), None);
    }

    #[test]
    fn the_complement_stays_inside_the_known_stages() {
        assert_eq!(!Stages::NONE, Stages::ALL);
        assert_eq!(!Stages::ALL, Stages::NONE);
    }

    #[test]
    fn visibility_reads_back_from_its_bits() {
        for visibility in [Visibility::Device, Visibility::DeviceAndResourceAlias] {
            assert_eq!(Visibility::from_bits(visibility.bits()), Some(visibility));
        }
        assert_eq!(Visibility::from_bits(0), None);
    }
}
