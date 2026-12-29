//! One entry of a descriptor heap as a translated shader reads it: three 64-bit words per
//! descriptor slot, in the slot order of the title's own heap (docs/graphics-interface/layer-spec.md section 63).

/// What a shader finds in one descriptor slot.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeapEntry {
    /// For a buffer view: the address of its first byte. Zero for a texture.
    pub address: u64,
    /// The resource ID of the Metal texture (for a buffer view: of its texture buffer).
    pub texture_id: u64,
    /// For a buffer view: its length in bytes. For a texture view: the least level, as a float.
    pub metadata: u64,
}

pub const HEAP_ENTRY_BYTE_COUNT: usize = std::mem::size_of::<HeapEntry>();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_three_words() {
        assert_eq!(HEAP_ENTRY_BYTE_COUNT, 24);
        assert_eq!(std::mem::align_of::<HeapEntry>(), 8);
    }
}
