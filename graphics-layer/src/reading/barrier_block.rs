//! The barriers a context of the game has gathered and not sent: read from its barrier block,
//! counted, and nothing more. The layer writes nothing there and translates none of them (a
//! list of the layer's waits for all work before it); the count says whether the game's own
//! function has something to send, and how much of each kind went that way.
//!
//! The block's layout comes from discovery. WRITTEN DOWN, NOT DERIVED: a group is two words
//! of 32 bits, its kind and how many barriers it has, and an address, sixteen bytes; and the
//! kinds are 0 for all resources, 1 for textures, 2 for buffers, as the game writes them for
//! the console. Read in the one build that was mapped.

const GROUP_BYTE_COUNT: usize = 16;
const KIND_OF_ALL_RESOURCES: u32 = 0;
const KIND_OF_TEXTURES: u32 = 1;
const KIND_OF_BUFFERS: u32 = 2;

/// Where the groups stand, counted from the start of the block.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BarrierBlockLayout {
    groups: isize,
    group_count: isize,
    /// The count of groups stays below this.
    group_count_limit: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LayoutError {
    FieldNotKnown { field: &'static str },
    FieldOutOfRange { field: &'static str, value: i64 },
}

impl BarrierBlockLayout {
    /// The layout from the fields discovery read. `value_of` gives the value of a field by its
    /// name, or nothing when discovery could not read it for sure.
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, LayoutError> {
        let known = |field| value_of(field).ok_or(LayoutError::FieldNotKnown { field });
        let offset = |field| -> Result<isize, LayoutError> {
            let value = known(field)?;
            isize::try_from(value).map_err(|_| LayoutError::FieldOutOfRange { field, value })
        };
        let limit_field = "barrier_block_group_count_limit";
        let limit = known(limit_field)?;
        Ok(Self {
            groups: offset("barrier_block_groups")?,
            group_count: offset("barrier_block_group_count")?,
            group_count_limit: u32::try_from(limit).map_err(|_| LayoutError::FieldOutOfRange {
                field: limit_field,
                value: limit,
            })?,
        })
    }
}

/// The barriers a block has gathered and not sent: how many groups, and how many barriers by
/// the kind of their group. For the decision whether anything is to send, and for reports.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GatheredBarriers {
    pub groups: u32,
    pub global: u32,
    pub of_textures: u32,
    pub of_buffers: u32,
    pub of_a_type_not_known: u32,
}

impl GatheredBarriers {
    pub fn is_none(&self) -> bool {
        self.groups == 0
    }
}

/// What the block at `address` has gathered. A group the block has no room for is not
/// counted: the game gathers none there.
///
/// # Safety
/// `address` must be the barrier block of a live context whose layout is `layout`, on the
/// thread that records into that context.
pub unsafe fn gathered(address: usize, layout: &BarrierBlockLayout) -> GatheredBarriers {
    let word = |offset: isize| -> u32 {
        // SAFETY: the caller's live block; every offset is one of the layout, or of a group
        // below the limit of the groups.
        unsafe { (address.wrapping_add_signed(offset) as *const u32).read_unaligned() }
    };
    let mut gathered = GatheredBarriers::default();
    // A count stays below its limit.
    let group_count = word(layout.group_count).min(layout.group_count_limit.saturating_sub(1));
    for index in 0..group_count as usize {
        let group = layout.groups + (index * GROUP_BYTE_COUNT) as isize;
        let (kind, barrier_count) = (word(group), word(group + 4));
        gathered.groups += 1;
        *match kind {
            KIND_OF_ALL_RESOURCES => &mut gathered.global,
            KIND_OF_TEXTURES => &mut gathered.of_textures,
            KIND_OF_BUFFERS => &mut gathered.of_buffers,
            _ => &mut gathered.of_a_type_not_known,
        } += barrier_count;
    }
    gathered
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAYOUT: BarrierBlockLayout = BarrierBlockLayout {
        groups: 8,
        group_count: 0,
        group_count_limit: 4,
    };

    /// A block of the test's own: the count, then room for three groups.
    fn block(group_count: u32, groups: &[(u32, u32)]) -> Vec<u32> {
        let mut words = vec![0u32; 2 + 3 * GROUP_BYTE_COUNT / 4];
        words[0] = group_count;
        for (index, (kind, barrier_count)) in groups.iter().enumerate() {
            words[2 + index * 4] = *kind;
            words[3 + index * 4] = *barrier_count;
        }
        words
    }

    fn gathered_in(words: &[u32]) -> GatheredBarriers {
        // SAFETY: the test's own memory, laid out as `LAYOUT` says.
        unsafe { gathered(words.as_ptr() as usize, &LAYOUT) }
    }

    #[test]
    fn the_gathered_barriers_are_counted_by_the_kind_of_their_group() {
        assert!(gathered_in(&block(0, &[(1, 2)])).is_none());
        assert_eq!(
            gathered_in(&block(3, &[(1, 2), (2, 5), (9, 4)])),
            GatheredBarriers {
                groups: 3,
                global: 0,
                of_textures: 2,
                of_buffers: 5,
                of_a_type_not_known: 4,
            }
        );
        assert_eq!(gathered_in(&block(1, &[(0, 7), (2, 5)])).global, 7);
    }

    #[test]
    fn no_group_is_read_past_the_room_the_block_has() {
        let said = gathered_in(&block(u32::MAX, &[(1, 1), (1, 1), (1, 1)]));
        assert_eq!((said.groups, said.of_textures), (3, 3));
    }

    #[test]
    fn a_layout_needs_every_field_and_a_limit_that_is_a_count() {
        let all_but_one = |field: &'static str| (field != "barrier_block_groups").then_some(8);
        assert_eq!(
            BarrierBlockLayout::from_fields(all_but_one),
            Err(LayoutError::FieldNotKnown {
                field: "barrier_block_groups"
            })
        );
        let negative_limit = |field: &'static str| Some(if field == "barrier_block_group_count_limit" { -1 } else { 8 });
        assert_eq!(
            BarrierBlockLayout::from_fields(negative_limit),
            Err(LayoutError::FieldOutOfRange {
                field: "barrier_block_group_count_limit",
                value: -1
            })
        );
        assert!(BarrierBlockLayout::from_fields(|_| Some(8)).is_ok());
    }
}
