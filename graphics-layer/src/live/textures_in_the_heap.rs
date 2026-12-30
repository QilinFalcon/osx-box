//! Which slots of the layer's heap of views show a texture, and what each texture shows
//! now. An entry of a texture is its owner's to give: the heap asks whose the texture of a
//! record is where the record is made, and the owner says each time what a program is to
//! find for it changes (`the_entry_of_a_texture_is_now`). Every slot that shows the texture,
//! the view's own and every copy a fill or a call made of it, holds the new entry before
//! that call returns: so an owner may let levels or the whole texture go right after it.
//!
//! One lock stands for what is known here. A copy of a slot is made without it, with only the
//! own slot held (`super::heap_of_views`): the game copies views at almost every draw.
use graphics_layer_metal::heap::HeapEntry;
use graphics_layer_metal::streamed_textures_of_the_layer::HearsTheEntries;
use graphics_layer_metal::view_heap::{KindOfNumbers, TextureShape};
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::sync::{Mutex, MutexGuard, PoisonError};

/// Who has textures of the layer.
pub struct OwnerOfTextures {
    pub name: &'static str,
    /// The owner's number of the texture whose view has its record at the address `record`;
    /// nothing where the texture is not the owner's.
    pub texture_of_the_record: fn(record: u64) -> Option<u64>,
}

pub const STREAMED: &str = "the streamed textures";

/// The owners, asked in this order. An owner that comes to have textures gets a line here
/// and says its changes with `the_entry_of_a_texture_is_now`.
const OWNERS: &[OwnerOfTextures] = &[
    OwnerOfTextures {
        name: STREAMED,
        texture_of_the_record: super::streamed_textures_of_the_layer::texture_of_the_record,
    },
    // The textures of numbers that stand for a plane of depth while programs write it: no
    // pass draws into them (the plane they are copied from and to is another texture).
    OwnerOfTextures {
        name: super::written_depth_planes::OWNER,
        texture_of_the_record: super::written_depth_planes::texture_of_the_record,
    },
    // The textures the GPU writes, each view of one by a number of its own.
    OwnerOfTextures {
        name: super::views_of_target_textures::OWNER,
        texture_of_the_record: super::views_of_target_textures::texture_of_the_record,
    },
];

/// A texture by its owner's place in `OWNERS` and the owner's number of it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct TextureOfAnOwner {
    owner: usize,
    number: u64,
}

/// What a view's own slot shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ShownInASlot {
    pub texture: TextureOfAnOwner,
    /// What a program reads there, for the entry of nothing while the texture shows none.
    pub shape: TextureShape,
    pub numbers: KindOfNumbers,
}

#[derive(Default)]
pub(super) struct TexturesShown {
    by_slot: HashMap<u32, ShownInASlot>,
    slots_of: HashMap<TextureOfAnOwner, Vec<u32>>,
    entries: HashMap<TextureOfAnOwner, HeapEntry>,
}

static SHOWN: Mutex<Option<TexturesShown>> = Mutex::new(None);

pub(super) struct Locked(MutexGuard<'static, Option<TexturesShown>>);

pub(super) fn locked() -> Locked {
    let mut shown = SHOWN.lock().unwrap_or_else(PoisonError::into_inner);
    shown.get_or_insert_with(TexturesShown::default);
    Locked(shown)
}

impl std::ops::Deref for Locked {
    type Target = TexturesShown;
    fn deref(&self) -> &TexturesShown {
        self.0.as_ref().expect("made when locked")
    }
}

impl std::ops::DerefMut for Locked {
    fn deref_mut(&mut self) -> &mut TexturesShown {
        self.0.as_mut().expect("made when locked")
    }
}

/// Whose the texture is that the record at `record` is a view of.
pub(super) fn owner_of_the_record(record: u64) -> Option<TextureOfAnOwner> {
    OWNERS
        .iter()
        .enumerate()
        .find_map(|(owner, of)| (of.texture_of_the_record)(record).map(|number| TextureOfAnOwner { owner, number }))
}

impl TexturesShown {
    /// The view's own slot `slot` shows `shown` from now on. What its texture shows now;
    /// nothing while it shows none.
    pub(super) fn a_slot_shows(&mut self, slot: u32, shown: ShownInASlot) -> Option<HeapEntry> {
        self.a_slot_shows_no_texture(slot);
        self.by_slot.insert(slot, shown);
        self.slots_of.entry(shown.texture).or_default().push(slot);
        self.entries.get(&shown.texture).copied()
    }

    /// Whose texture the view's own slot `slot` shows, by the owner's name, and the owner's
    /// number of it.
    pub(super) fn texture_shown_in_its_own_slot(&self, slot: u32) -> Option<(&'static str, u64)> {
        let texture = self.by_slot.get(&slot)?.texture;
        Some((OWNERS[texture.owner].name, texture.number))
    }

    /// Whether the texture the view's own slot `slot` shows has an entry now.
    pub(super) fn its_texture_has_an_entry(&self, slot: u32) -> bool {
        self.by_slot
            .get(&slot)
            .is_some_and(|shown| self.entries.contains_key(&shown.texture))
    }

    /// What the view's own slot `slot` shows.
    pub(super) fn shown_in_its_own_slot(&self, slot: u32) -> Option<ShownInASlot> {
        self.by_slot.get(&slot).copied()
    }

    /// The views' own slots that show the texture `number` of the owner named `owner`.
    pub(super) fn own_slots_showing(&self, owner: &str, number: u64) -> &[u32] {
        let owner = OWNERS.iter().position(|of| of.name == owner);
        owner
            .and_then(|owner| self.slots_of.get(&TextureOfAnOwner { owner, number }))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    /// Something else was written at `slot`.
    pub(super) fn a_slot_shows_no_texture(&mut self, slot: u32) {
        if let Some(before) = self.by_slot.remove(&slot)
            && let Some(slots) = self.slots_of.get_mut(&before.texture)
        {
            slots.retain(|of| *of != slot);
            if slots.is_empty() {
                self.slots_of.remove(&before.texture);
            }
        }
    }

    fn the_entry_is_now(&mut self, texture: TextureOfAnOwner, entry: Option<HeapEntry>) -> Vec<(u32, ShownInASlot)> {
        // An entry without an id shows nothing: the id 0 in a slot ends the GPU's work.
        match entry.filter(|entry| entry.texture_id != 0) {
            Some(entry) => self.entries.insert(texture, entry),
            None => self.entries.remove(&texture),
        };
        let slots = self.slots_of.get(&texture).map(Vec::as_slice).unwrap_or_default();
        slots.iter().filter_map(|slot| Some((*slot, *self.by_slot.get(slot)?))).collect()
    }

    /// The texture of the id `texture_id` goes: the slots to write if `texture` still shows
    /// it. Nothing where the owner has said another entry meanwhile, which stays.
    fn shows_no_longer(&mut self, texture: TextureOfAnOwner, texture_id: u64) -> Option<Vec<(u32, ShownInASlot)>> {
        let shows_it = self.entries.get(&texture).is_some_and(|entry| entry.texture_id == texture_id);
        shows_it.then(|| self.the_entry_is_now(texture, None))
    }

    pub(super) fn counts(&self) -> [u64; 3] {
        [self.by_slot.len() as u64, self.slots_of.len() as u64, self.entries.len() as u64]
    }
}

/// What a program is to find for the texture `number` of the owner named `owner`, from now
/// on: nothing where it shows none or is given back. Every slot that shows it is written
/// before this returns.
pub fn the_entry_of_a_texture_is_now(owner: &'static str, number: u64, entry: Option<HeapEntry>) {
    let Some(owner) = OWNERS.iter().position(|of| of.name == owner) else {
        return;
    };
    let mut shown = locked();
    let slots = shown.the_entry_is_now(TextureOfAnOwner { owner, number }, entry);
    let entry = entry.filter(|entry| entry.texture_id != 0);
    super::heap_of_views::write_again_the_slots_showing(&shown, &slots, entry);
}

/// The texture of the id `texture_id`, which the owner named `owner` showed for its `number`,
/// goes: every slot that still shows it shows nothing before this returns. For an owner
/// whose number can come to show another texture before the first is hidden; that one stays.
pub fn a_texture_is_shown_no_longer(owner: &'static str, number: u64, texture_id: u64) {
    let Some(owner) = OWNERS.iter().position(|of| of.name == owner) else {
        return;
    };
    let mut shown = locked();
    if let Some(slots) = shown.shows_no_longer(TextureOfAnOwner { owner, number }, texture_id) {
        super::heap_of_views::write_again_the_slots_showing(&shown, &slots, None);
    }
}

/// The streamed textures say their changes here.
pub struct StreamedTexturesInTheHeap;

impl HearsTheEntries for StreamedTexturesInTheHeap {
    fn the_entry_of_a_texture_is_now(&self, texture: u64, entry: Option<HeapEntry>) {
        the_entry_of_a_texture_is_now(STREAMED, texture, entry);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEXTURE: TextureOfAnOwner = TextureOfAnOwner { owner: 0, number: 7 };
    const OTHER: TextureOfAnOwner = TextureOfAnOwner { owner: 0, number: 8 };

    fn shown(texture: TextureOfAnOwner) -> ShownInASlot {
        ShownInASlot {
            texture,
            shape: TextureShape::Flat,
            numbers: KindOfNumbers::Fractions,
        }
    }

    fn entry(texture_id: u64) -> HeapEntry {
        HeapEntry {
            address: 0,
            texture_id,
            metadata: 0,
        }
    }

    #[test]
    fn a_change_names_every_own_slot_of_the_texture_and_none_of_another() {
        let mut textures = TexturesShown::default();
        assert_eq!(textures.a_slot_shows(3, shown(TEXTURE)), None, "the texture shows nothing yet");
        textures.a_slot_shows(9, shown(TEXTURE));
        textures.a_slot_shows(4, shown(OTHER));
        let slots: Vec<u32> = textures
            .the_entry_is_now(TEXTURE, Some(entry(0x51)))
            .into_iter()
            .map(|(slot, _)| slot)
            .collect();
        assert_eq!(slots, [3, 9]);
        assert_eq!(
            textures.a_slot_shows(12, shown(TEXTURE)),
            Some(entry(0x51)),
            "a later view finds what it shows now"
        );
        assert_eq!(textures.counts(), [4, 2, 1]);
    }

    #[test]
    fn a_views_own_slot_says_whose_texture_it_shows_until_something_else_is_written_there() {
        let mut textures = TexturesShown::default();
        let of_the_planes = OWNERS
            .iter()
            .position(|owner| owner.name == super::super::written_depth_planes::OWNER)
            .unwrap();
        textures.a_slot_shows(
            3,
            shown(TextureOfAnOwner {
                owner: of_the_planes,
                number: 0x7700,
            }),
        );
        textures.a_slot_shows(4, shown(TEXTURE));
        assert_eq!(
            textures.texture_shown_in_its_own_slot(3),
            Some((super::super::written_depth_planes::OWNER, 0x7700))
        );
        assert_eq!(textures.texture_shown_in_its_own_slot(4), Some((STREAMED, 7)));
        assert_eq!(textures.texture_shown_in_its_own_slot(5), None);
        textures.a_slot_shows_no_texture(3);
        assert_eq!(textures.texture_shown_in_its_own_slot(3), None);
    }

    #[test]
    fn a_slot_written_with_something_else_is_no_longer_the_textures() {
        let mut textures = TexturesShown::default();
        textures.a_slot_shows(3, shown(TEXTURE));
        textures.a_slot_shows(3, shown(OTHER));
        assert!(textures.the_entry_is_now(TEXTURE, Some(entry(1))).is_empty());
        textures.a_slot_shows_no_texture(3);
        assert!(textures.the_entry_is_now(OTHER, Some(entry(2))).is_empty());
        assert_eq!(textures.counts()[..2], [0, 0]);
    }

    #[test]
    fn a_texture_that_goes_late_takes_the_slots_that_still_show_it_and_not_what_the_owner_said_since() {
        let mut textures = TexturesShown::default();
        textures.a_slot_shows(3, shown(TEXTURE));
        textures.the_entry_is_now(TEXTURE, Some(entry(0x51)));
        let slots = textures.shows_no_longer(TEXTURE, 0x51).expect("it still shows it");
        assert_eq!(slots.iter().map(|(slot, _)| *slot).collect::<Vec<u32>>(), [3]);
        assert_eq!(textures.a_slot_shows(4, shown(TEXTURE)), None);
        // The owner shows another texture for the number before the first is hidden.
        textures.the_entry_is_now(TEXTURE, Some(entry(0x51)));
        textures.the_entry_is_now(TEXTURE, Some(entry(0x52)));
        assert_eq!(textures.shows_no_longer(TEXTURE, 0x51), None);
        assert_eq!(textures.a_slot_shows(5, shown(TEXTURE)), Some(entry(0x52)));
    }

    #[test]
    fn an_entry_without_an_id_and_a_texture_given_back_show_nothing() {
        let mut textures = TexturesShown::default();
        textures.the_entry_is_now(TEXTURE, Some(entry(5)));
        textures.the_entry_is_now(TEXTURE, Some(entry(0)));
        assert_eq!(textures.a_slot_shows(3, shown(TEXTURE)), None);
        textures.the_entry_is_now(TEXTURE, Some(entry(5)));
        textures.the_entry_is_now(TEXTURE, None);
        assert_eq!(textures.a_slot_shows(4, shown(TEXTURE)), None);
    }
}
