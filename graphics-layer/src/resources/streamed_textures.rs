//! The game's own tables of the textures whose levels it streams, read without following any
//! texture: which are alive, what their class says they are, and how much of each is shown.
//!
//! Read in the code of the one build; nothing compared in the running game. The game keeps:
//!
//! - **files**: a count and a row of pointers, each to a file's record; a file's record holds
//!   how many **records** of textures it has and where they stand;
//! - a **record** per texture: a key, whose low bits number the texture's class, and the number
//!   of its slot;
//! - **slots**: one row for all files. A slot holds the texture (nothing while the texture is
//!   not there) and two counts; the game shows the lesser of the two;
//! - **classes**: a row in the image. A class holds the description its textures are made
//!   from, into how many pieces their levels are cut, and the pages of each piece.
//!
//! The pieces: what the game loads and lets go as one. A count of pieces shown starts at the
//! coarsest, which is the last one; the view of a texture showing `shown` of `pieces` starts
//! at level `pieces - shown`. So every piece but the last is one level, and the last holds the
//! rest. (The last sentence is inferred from the counts: a class has at most eight pieces and
//! textures have more levels than that.)
//!
//! The tables stand from the game's start to the function that lets every streamed texture
//! go; the counts in a slot change while the game streams. A reading from another thread
//! than the game's is therefore a look at numbers that may be a moment old, never at memory
//! that has gone, as long as the game has not begun to end.
use super::places::{Fields, PlacesError, read_at};
use super::texture::{TextureFacts, TexturePlaces, read_description};
use crate::pass::bound::ResourceObject;

/// Where the game keeps what is read here. From discovery.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamedTexturePlaces {
    file_count_in_image: usize,
    files_in_image: usize,
    record_count_in_file: usize,
    records_in_file: usize,
    record_byte_count: usize,
    key_in_record: usize,
    slot_in_record: usize,
    class_bits_of_a_key: u32,
    slots_in_image: usize,
    slot_byte_count_power: u32,
    texture_in_slot: usize,
    level_counts_in_slot: [usize; 2],
    classes_in_image: usize,
    class_byte_count: usize,
    description_in_class: usize,
    key_in_class: usize,
    key_with_a_piece_more: u32,
    piece_word_in_class: usize,
    piece_count_bits: u32,
    piece_pages_in_class: usize,
    page_byte_count_power: u32,
}

impl StreamedTexturePlaces {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let fields = Fields(value_of);
        // What this module reads as a pointer and as a word of 16 bits, the game's code has to
        // step over in the same widths.
        let of_width = |field: &'static str, byte_count: usize| match fields.place(field)? {
            width if width == byte_count => Ok(()),
            width => Err(PlacesError::FieldOutOfRange {
                field,
                value: width as i64,
            }),
        };
        of_width("streamed_file_pointer_byte_count", size_of::<usize>())?;
        of_width("streamed_class_level_pages_byte_count", size_of::<u16>())?;
        Ok(Self {
            file_count_in_image: fields.place("streamed_file_count")?,
            files_in_image: fields.place("streamed_files")?,
            record_count_in_file: fields.place("streamed_file_record_count")?,
            records_in_file: fields.place("streamed_file_records")?,
            record_byte_count: fields.place("streamed_record_byte_count")?,
            key_in_record: fields.place("streamed_record_key")?,
            slot_in_record: fields.place("streamed_record_slot")?,
            class_bits_of_a_key: fields.bits32("streamed_class_of_a_key")?,
            slots_in_image: fields.place("streamed_slots")?,
            slot_byte_count_power: fields.number("streamed_slot_byte_count_power")?,
            texture_in_slot: fields.place("streamed_slot_texture")?,
            level_counts_in_slot: [
                fields.place("streamed_slot_level_count_first")?,
                fields.place("streamed_slot_level_count_second")?,
            ],
            classes_in_image: fields.place("streamed_classes")?,
            class_byte_count: fields.place("streamed_class_byte_count")?,
            description_in_class: fields.place("streamed_class_description")?,
            key_in_class: fields.place("streamed_class_key")?,
            key_with_a_piece_more: fields.bits32("streamed_class_key_with_a_level_more")?,
            piece_word_in_class: fields.place("streamed_class_level_word")?,
            piece_count_bits: fields.bits32("streamed_class_level_count_bits")?,
            piece_pages_in_class: fields.place("streamed_class_level_pages")?,
            page_byte_count_power: fields.number("streamed_page_byte_count_power")?,
        })
    }
}

/// A streamed texture that is there now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StreamedTexture {
    /// The texture its slot holds. Only named here, not followed.
    pub texture: ResourceObject,
    /// What its class makes its textures from: the whole texture, all levels.
    pub whole: TextureFacts,
    /// Into how many pieces the class cuts the levels.
    pub piece_count: u32,
    /// How many of them the game shows, from the coarsest.
    pub pieces_shown: u32,
    /// The bytes of the pieces shown, by the class's pages.
    pub bytes_shown: u64,
}

impl StreamedTexture {
    /// How many of the texture's levels its view shows: none without a piece.
    pub fn levels_shown(&self) -> u32 {
        match self.pieces_shown {
            0 => 0,
            shown => self.whole.mip_count.saturating_sub(self.piece_count - shown),
        }
    }
}

/// The texture in the slot of `record`, if the slot holds one now.
///
/// # Safety
/// `image_base` must be where the running game's image is mapped, with `places` read from
/// it, and `record` a record of a file of the game's, as the game hands it to its own
/// functions.
pub unsafe fn texture_in_the_slot_of(places: &StreamedTexturePlaces, image_base: usize, record: usize) -> Option<ResourceObject> {
    // SAFETY: the row of slots stands while the game runs, and a record names a slot in it.
    let texture = unsafe {
        let slots = read_at::<usize>(image_base, places.slots_in_image);
        let slot_number = read_at::<u16>(record, places.slot_in_record);
        read_at::<usize>(
            slots + (usize::from(slot_number) << places.slot_byte_count_power),
            places.texture_in_slot,
        )
    };
    (texture != 0).then_some(ResourceObject(texture))
}

/// Tells `each` every streamed texture that is there at this moment.
///
/// # Safety
/// `image_base` must be where the running game's image is mapped, with `places` and
/// `texture_places` read from it, and the game must not have begun to let its streamed
/// textures go for good.
pub unsafe fn streamed_textures(
    places: &StreamedTexturePlaces,
    texture_places: &TexturePlaces,
    image_base: usize,
    mut each: impl FnMut(StreamedTexture),
) {
    // SAFETY: two words of the mapped image's data.
    let (file_count, slots) = unsafe {
        (
            read_at::<u32>(image_base, places.file_count_in_image),
            read_at::<usize>(image_base, places.slots_in_image),
        )
    };
    if slots == 0 {
        return;
    }
    for file_number in 0..file_count as usize {
        // SAFETY: the row of file pointers in the image, inside the count the game keeps to.
        let file = unsafe { read_at::<usize>(image_base + places.files_in_image, file_number * size_of::<usize>()) };
        if file == 0 {
            continue;
        }
        // SAFETY: a file's record, which stands until the game lets the streamed textures go.
        let (record_count, records) = unsafe {
            (
                read_at::<u32>(file, places.record_count_in_file),
                read_at::<usize>(file, places.records_in_file),
            )
        };
        if records == 0 {
            continue;
        }
        for record_number in 0..record_count as usize {
            let record = records + record_number * places.record_byte_count;
            // SAFETY: a record inside the count its file keeps to.
            let (key, slot_number) = unsafe {
                (
                    read_at::<u32>(record, places.key_in_record),
                    read_at::<u16>(record, places.slot_in_record),
                )
            };
            let slot = slots + (usize::from(slot_number) << places.slot_byte_count_power);
            // SAFETY: the slot a record names is inside the row of slots, as in the game's own
            // walk. The texture is only asked for, never followed.
            let (texture, counts) = unsafe {
                (
                    read_at::<usize>(slot, places.texture_in_slot),
                    places.level_counts_in_slot.map(|place| read_at::<u8>(slot, place)),
                )
            };
            if texture == 0 {
                continue;
            }
            let class = image_base + places.classes_in_image + (key & places.class_bits_of_a_key) as usize * places.class_byte_count;
            // SAFETY: a class of the row in the image, numbered by the bits the game numbers it by.
            let (class_key, piece_word, whole) = unsafe {
                (
                    read_at::<u32>(class, places.key_in_class),
                    read_at::<u32>(class, places.piece_word_in_class),
                    read_description(texture_places, class + places.description_in_class),
                )
            };
            let piece_count = (piece_word & places.piece_count_bits) + u32::from(class_key >= places.key_with_a_piece_more);
            let pieces_shown = u32::from(counts[0].min(counts[1])).min(piece_count);
            let bytes_shown = (piece_count - pieces_shown..piece_count)
                .map(|piece| {
                    // SAFETY: the pages of a piece the class has.
                    let pages = unsafe { read_at::<u16>(class + places.piece_pages_in_class, piece as usize * size_of::<u16>()) };
                    u64::from(pages) << places.page_byte_count_power
                })
                .sum();
            each(StreamedTexture {
                texture: ResourceObject(texture),
                whole,
                piece_count,
                pieces_shown,
                bytes_shown,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::places::synthetic::{Object, value_of, value_of_without};
    use super::super::texture::Format;
    use super::*;

    const TEXTURE_FIELDS: &[(&str, i64)] = &[
        ("texture_description", 0x38),
        ("texture_description_width", 0),
        ("texture_description_height", 2),
        ("texture_description_depth_or_layer_count", 4),
        ("texture_description_kind", 6),
        ("texture_description_format", 7),
        ("texture_description_sample_mode", 8),
        ("texture_description_mip_count", 10),
        ("texture_kind_of_a_volume", 5),
        ("format_with_stencil_first", 0x33),
        ("format_with_stencil_second", 0x44),
    ];
    const FILE_COUNT: usize = 0x10;
    const FILES: usize = 0x20;
    const SLOTS: usize = 0x40;
    const CLASSES: usize = 0x80;
    const CLASS_BYTE_COUNT: usize = 0x30;
    const DESCRIPTION: usize = 8;
    const PIECE_PAGES: usize = 0x20;
    const FIELDS: &[(&str, i64)] = &[
        ("streamed_file_count", FILE_COUNT as i64),
        ("streamed_files", FILES as i64),
        ("streamed_file_pointer_byte_count", 8),
        ("streamed_file_record_count", 0x10),
        ("streamed_file_records", 0),
        ("streamed_record_byte_count", 8),
        ("streamed_record_key", 0),
        ("streamed_record_slot", 6),
        ("streamed_class_of_a_key", 0xff),
        ("streamed_slots", SLOTS as i64),
        ("streamed_slot_byte_count_power", 4),
        ("streamed_slot_texture", 0),
        ("streamed_slot_level_count_first", 0xc),
        ("streamed_slot_level_count_second", 0xe),
        ("streamed_classes", CLASSES as i64),
        ("streamed_class_byte_count", CLASS_BYTE_COUNT as i64),
        ("streamed_class_description", DESCRIPTION as i64),
        ("streamed_class_key", 0),
        ("streamed_class_key_with_a_level_more", 0x1000_0000),
        ("streamed_class_level_word", 4),
        ("streamed_class_level_count_bits", 7),
        ("streamed_class_level_pages", PIECE_PAGES as i64),
        ("streamed_class_level_pages_byte_count", 2),
        ("streamed_page_byte_count_power", 12),
    ];
    const ANY_TEXTURE: usize = 0x1234_5678;

    /// A slot with a texture and the two counts the game keeps beside it.
    fn slot(slots: Object, number: usize, texture: usize, counts: [u8; 2]) -> Object {
        slots
            .put(number * 16, texture)
            .put(number * 16 + 0xc, counts[0])
            .put(number * 16 + 0xe, counts[1])
    }

    /// The image with class 0 (1024 by 512, format 9, 11 levels, three pieces of 64, 16 and 5
    /// pages) and class 1 (four pieces by its key, 4 pages each).
    fn image(file: &Object, slots: &Object) -> Object {
        let second = CLASSES + CLASS_BYTE_COUNT;
        Object::new(CLASSES + 2 * CLASS_BYTE_COUNT)
            .put(FILE_COUNT, 2u32)
            .put(FILES + 8, file.address())
            .put(SLOTS, slots.address())
            .put(CLASSES + 4, 3u32)
            .put(CLASSES + DESCRIPTION, 1024u16)
            .put(CLASSES + DESCRIPTION + 2, 512u16)
            .put(CLASSES + DESCRIPTION + 4, 1u16)
            .put(CLASSES + DESCRIPTION + 6, 1u8)
            .put(CLASSES + DESCRIPTION + 7, 9u8)
            .put(CLASSES + DESCRIPTION + 10, 11u8)
            .put(CLASSES + PIECE_PAGES, [64u16, 16, 5])
            .put(second, 0x1000_0001u32)
            .put(second + 4, 3u32)
            .put(second + DESCRIPTION, 256u16)
            .put(second + DESCRIPTION + 2, 256u16)
            .put(second + DESCRIPTION + 10, 9u8)
            .put(second + PIECE_PAGES, [4u16, 4, 4, 4])
    }

    #[test]
    fn the_texture_of_a_record_is_the_one_in_the_slot_it_names() {
        let slots = slot(slot(Object::new(0x40), 1, 0, [0, 0]), 2, ANY_TEXTURE, [1, 1]);
        let file = Object::new(0x18);
        let image = image(&file, &slots);
        let places = StreamedTexturePlaces::from_fields(value_of(FIELDS)).unwrap();
        let record = |slot_number: u16| Object::new(8).put(6, slot_number);
        // SAFETY: the image, its slots and the records live here.
        unsafe {
            assert_eq!(texture_in_the_slot_of(&places, image.address(), record(1).address()), None);
            assert_eq!(
                texture_in_the_slot_of(&places, image.address(), record(2).address()),
                Some(ResourceObject(ANY_TEXTURE))
            );
        }
    }

    fn read(records: &[(u32, u16)], slots: Object) -> Vec<StreamedTexture> {
        let mut record_bytes = Object::new(records.len() * 8);
        for (at, (key, slot_number)) in records.iter().enumerate() {
            record_bytes = record_bytes.put(at * 8, *key).put(at * 8 + 6, *slot_number);
        }
        let file = Object::new(0x18).put(0, record_bytes.address()).put(0x10, records.len() as u32);
        let image = image(&file, &slots);
        let places = StreamedTexturePlaces::from_fields(value_of(FIELDS)).unwrap();
        let texture_places = TexturePlaces::from_fields(value_of(TEXTURE_FIELDS)).unwrap();
        let mut seen = Vec::new();
        // SAFETY: every table the places name is laid out above and lives to the end of this call.
        unsafe { streamed_textures(&places, &texture_places, image.address(), |texture| seen.push(texture)) };
        seen
    }

    #[test]
    fn a_texture_is_told_with_its_class_and_the_pieces_its_slot_shows() {
        let slots = slot(Object::new(4 * 16), 2, ANY_TEXTURE, [2, 3]);
        let seen = read(&[(0x4500, 2)], slots);
        assert_eq!(seen.len(), 1);
        assert_eq!((seen[0].whole.width, seen[0].whole.height), (1024, 512));
        assert_eq!(seen[0].whole.format, Format(9));
        assert_eq!((seen[0].piece_count, seen[0].pieces_shown), (3, 2));
        assert_eq!(seen[0].bytes_shown, (16 + 5) << 12);
        // The view starts at level 3 - 2, so ten of the eleven levels show.
        assert_eq!(seen[0].levels_shown(), 10);
    }

    #[test]
    fn a_slot_without_a_texture_is_no_texture() {
        let slots = slot(Object::new(4 * 16), 1, 0, [3, 3]);
        assert_eq!(read(&[(0, 1), (0, 3)], slots), []);
    }

    #[test]
    fn a_key_of_the_larger_kind_has_a_piece_more_and_no_piece_shows_no_level() {
        let slots = slot(slot(Object::new(4 * 16), 1, ANY_TEXTURE, [4, 9]), 3, ANY_TEXTURE, [0, 2]);
        let seen = read(&[(0x1000_0001, 1), (0x1000_0001, 3)], slots);
        assert_eq!((seen[0].piece_count, seen[0].pieces_shown), (4, 4));
        assert_eq!(seen[0].bytes_shown, 16 << 12);
        assert_eq!(seen[0].levels_shown(), 9);
        assert_eq!((seen[1].pieces_shown, seen[1].bytes_shown, seen[1].levels_shown()), (0, 0, 0));
    }

    #[test]
    fn no_row_of_slots_yet_is_no_texture() {
        let image = Object::new(CLASSES).put(FILE_COUNT, 3u32);
        let places = StreamedTexturePlaces::from_fields(value_of(FIELDS)).unwrap();
        let texture_places = TexturePlaces::from_fields(value_of(TEXTURE_FIELDS)).unwrap();
        // SAFETY: the image's words are there; nothing else is read without a row of slots.
        unsafe { streamed_textures(&places, &texture_places, image.address(), |_| panic!("nothing is there")) };
    }

    #[test]
    fn places_are_refused_where_the_game_steps_in_another_width_or_a_field_is_not_known() {
        const WIDER: &[(&str, i64)] = &[("streamed_class_level_pages_byte_count", 4)];
        let wider = |name: &'static str| value_of(WIDER)(name).or_else(|| value_of(FIELDS)(name));
        assert_eq!(
            StreamedTexturePlaces::from_fields(wider),
            Err(PlacesError::FieldOutOfRange {
                field: "streamed_class_level_pages_byte_count",
                value: 4
            })
        );
        assert_eq!(
            StreamedTexturePlaces::from_fields(value_of_without(FIELDS, "streamed_slots")),
            Err(PlacesError::FieldNotKnown { field: "streamed_slots" })
        );
    }
}
