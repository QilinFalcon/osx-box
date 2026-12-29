//! A descriptor table as the game fills it. A program has one table layout per bank; a layout
//! lists entries of three categories (views read, views written, constant buffers), and each
//! entry names a slot of the context where the bound object stands and the place in the table
//! where the object's descriptor record goes. A slot with nothing bound takes one of a few
//! ready-made empty records.
//!
//! The places come from the game's table fill. Its entry moves the context on by a fixed step
//! before the body runs, so the body holds the context's places less that step;
//! `TablePlaces::from_fields` puts the step back.
//!
//! The game writes a table in two ways, and the two do not take the same entries of a layout.
//! Its fill (of a flush) takes one run of entries of each category. Its build of a table
//! object takes, for each of the two categories of views, the sum of two counts from the same
//! first entry: the count the fill reads and one that stands a byte before it
//! (`CountsOnlyABuildTakes`). Whoever reads a table says which of the two wrote it (`Writer`).
//!
//! Reading a table here never makes anything: a slot that still holds raw memory (the game makes
//! its view on first use, inside its fill) is reported as such.

/// The bit of an entry's low word that marks it as taking the last kind of empty record. The
/// fill tests the sign of that word; this is the one fact here that no operand of the code
/// spells out.
const ENTRY_EMPTY_KIND_MARK: u32 = 1 << 15;
/// The fill takes the empty kind out of an entry with one bit-field instruction, whose control
/// word holds the first bit in its low byte and the bit count in the next (x86 BEXTR).
const BIT_FIELD_FIRST_BIT_MASK: i64 = 0xff;
const BIT_FIELD_BIT_COUNT_SHIFT: u32 = 8;
const SLOT_ADDRESS_BYTE_COUNT: usize = size_of::<usize>();
const ELEMENT_COUNT_BYTE_COUNT: usize = size_of::<u16>();

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    ReadView,
    WrittenView,
    ConstantBuffer,
}

impl Category {
    pub const ALL: [Category; 3] = [Category::ReadView, Category::WrittenView, Category::ConstantBuffer];

    pub fn name(self) -> &'static str {
        match self {
            Category::ReadView => "read view",
            Category::WrittenView => "written view",
            Category::ConstantBuffer => "constant buffer",
        }
    }
}

/// Where one category lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct CategoryPlaces {
    /// One byte in a layout: how many entries of this category it has.
    entry_count_in_layout: usize,
    /// One address per slot in a context: the bound object, or raw memory, or zero.
    slots_in_context: usize,
    /// One 16-bit count per slot in a context: not zero while the slot holds raw memory. The
    /// category of written views has none.
    element_counts_in_context: Option<usize>,
    /// In a bound object: the address of its descriptor record.
    descriptor_in_object: usize,
    /// In the image: the addresses of the empty records, one per empty kind.
    empty_descriptors_in_image: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TablePlaces {
    first_entry_in_layout: usize,
    slot_index_mask: u32,
    place_shift: u32,
    place_byte_mask: u32,
    empty_kind_first_bit: u32,
    empty_kind_mask: u32,
    empty_kind_when_marked: u32,
    categories: [CategoryPlaces; 3],
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacesError {
    FieldNotKnown { field: &'static str },
    FieldOutOfRange { field: &'static str, value: i64 },
}

/// The names of one category's fields.
struct CategoryFields {
    entry_count: &'static str,
    slots_stepped: &'static str,
    element_counts_stepped: Option<&'static str>,
    descriptor: &'static str,
    empty_descriptors: &'static str,
}

const CATEGORY_FIELDS: [CategoryFields; 3] = [
    CategoryFields {
        entry_count: "layout_read_view_count",
        slots_stepped: "fill_read_views_stepped",
        element_counts_stepped: Some("fill_read_view_element_counts_stepped"),
        descriptor: "view_descriptor",
        empty_descriptors: "empty_read_view_descriptors",
    },
    CategoryFields {
        entry_count: "layout_written_view_count",
        slots_stepped: "fill_written_views_stepped",
        element_counts_stepped: None,
        descriptor: "view_descriptor",
        empty_descriptors: "empty_written_view_descriptors",
    },
    CategoryFields {
        entry_count: "layout_constant_buffer_count",
        slots_stepped: "fill_constant_buffers_stepped",
        element_counts_stepped: Some("fill_constant_buffer_element_counts_stepped"),
        descriptor: "constant_buffer_descriptor",
        empty_descriptors: "empty_constant_buffer_descriptor",
    },
];

impl TablePlaces {
    /// `value_of` gives the value of a field by its name, or nothing when discovery could not
    /// read it for sure. `image_base` is where the game's image stands.
    pub fn from_fields(image_base: usize, value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let known = |field| value_of(field).ok_or(PlacesError::FieldNotKnown { field });
        let place = |field, value: i64| usize::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value });
        let bits = |field| -> Result<u32, PlacesError> {
            let value = known(field)?;
            u32::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value })
        };
        let context_step = known("fill_context_step")?;
        let in_context = |field| place(field, known(field)? + context_step);
        let category = |fields: &CategoryFields| -> Result<CategoryPlaces, PlacesError> {
            Ok(CategoryPlaces {
                entry_count_in_layout: place(fields.entry_count, known(fields.entry_count)?)?,
                slots_in_context: in_context(fields.slots_stepped)?,
                element_counts_in_context: fields.element_counts_stepped.map(in_context).transpose()?,
                descriptor_in_object: place(fields.descriptor, known(fields.descriptor)?)?,
                empty_descriptors_in_image: image_base + place(fields.empty_descriptors, known(fields.empty_descriptors)?)?,
            })
        };
        let empty_kind_bit_field = known("entry_empty_kind_bit_field")?;
        let empty_kind_bit_count = empty_kind_bit_field >> BIT_FIELD_BIT_COUNT_SHIFT;
        if !(1..u32::BITS as i64).contains(&empty_kind_bit_count) {
            return Err(PlacesError::FieldOutOfRange {
                field: "entry_empty_kind_bit_field",
                value: empty_kind_bit_field,
            });
        }
        let place_byte_mask = bits("entry_place_byte_mask")?;
        if place_byte_mask == 0 {
            return Err(PlacesError::FieldOutOfRange {
                field: "entry_place_byte_mask",
                value: 0,
            });
        }
        Ok(Self {
            first_entry_in_layout: place("layout_first_entry", known("layout_first_entry")?)?,
            slot_index_mask: bits("entry_shadow_index_mask")?,
            place_shift: bits("entry_place_shift")?,
            place_byte_mask,
            empty_kind_first_bit: (empty_kind_bit_field & BIT_FIELD_FIRST_BIT_MASK) as u32,
            empty_kind_mask: (1 << empty_kind_bit_count) - 1,
            empty_kind_when_marked: bits("entry_empty_kind_when_marked")?,
            categories: [
                category(&CATEGORY_FIELDS[0])?,
                category(&CATEGORY_FIELDS[1])?,
                category(&CATEGORY_FIELDS[2])?,
            ],
        })
    }

    /// The bytes of one descriptor record: places in a table are whole multiples of it.
    pub fn descriptor_record_byte_count(&self) -> usize {
        1 << self.place_byte_mask.trailing_zeros()
    }

    /// Everything that does not lie in a context: the same for every kind of context.
    pub fn places_outside_a_context(&self) -> impl PartialEq + std::fmt::Debug + use<> {
        let of_category = |category: &CategoryPlaces| {
            (
                category.entry_count_in_layout,
                category.descriptor_in_object,
                category.empty_descriptors_in_image,
            )
        };
        (
            self.first_entry_in_layout,
            [self.slot_index_mask, self.place_shift, self.place_byte_mask],
            [self.empty_kind_first_bit, self.empty_kind_mask, self.empty_kind_when_marked],
            self.categories.each_ref().map(of_category),
        )
    }

    fn of(&self, category: Category) -> &CategoryPlaces {
        &self.categories[category as usize]
    }
}

/// In a layout: for each of the two categories of views, the byte with the count of entries
/// that the build of a table object takes besides the ones a fill takes (read in the build:
/// it adds the two counts of a category). Constant buffers have the one count.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CountsOnlyABuildTakes {
    read_view_count_in_layout: usize,
    written_view_count_in_layout: usize,
}

impl CountsOnlyABuildTakes {
    pub fn from_fields(value_of: impl Fn(&'static str) -> Option<i64>) -> Result<Self, PlacesError> {
        let place = |field| {
            let value = value_of(field).ok_or(PlacesError::FieldNotKnown { field })?;
            usize::try_from(value).map_err(|_| PlacesError::FieldOutOfRange { field, value })
        };
        Ok(Self {
            read_view_count_in_layout: place("layout_read_view_count_only_a_build_takes")?,
            written_view_count_in_layout: place("layout_written_view_count_only_a_build_takes")?,
        })
    }

    fn of(&self, category: Category) -> Option<usize> {
        match category {
            Category::ReadView => Some(self.read_view_count_in_layout),
            Category::WrittenView => Some(self.written_view_count_in_layout),
            Category::ConstantBuffer => None,
        }
    }
}

/// Which of the game's two ways wrote a table, and so which entries of its layout it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Writer<'a> {
    Fill,
    Build(&'a CountsOnlyABuildTakes),
}

/// One entry of a layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TableEntry {
    pub category: Category,
    /// Which slot of its category in the context it takes.
    pub slot_index: usize,
    /// Where its descriptor record goes, in bytes from the start of the table.
    pub byte_place_in_table: usize,
    /// Which empty record it takes when nothing is bound.
    pub empty_kind: usize,
}

/// What a slot of a context holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bound {
    Nothing,
    Object(usize),
    /// Raw memory the game turns into a view when it next fills a table with this slot.
    RawMemory {
        address: usize,
        element_count: u16,
    },
}

fn entry_of(places: &TablePlaces, category: Category, word: u32) -> TableEntry {
    let marked = word & ENTRY_EMPTY_KIND_MARK != 0;
    let empty_kind = match category {
        // There is one empty constant buffer.
        Category::ConstantBuffer => 0,
        _ if marked => places.empty_kind_when_marked,
        _ => (word >> places.empty_kind_first_bit) & places.empty_kind_mask,
    };
    TableEntry {
        category,
        slot_index: (word & places.slot_index_mask) as usize,
        byte_place_in_table: ((word >> places.place_shift) & places.place_byte_mask) as usize,
        empty_kind: empty_kind as usize,
    }
}

/// The entries of `layout` that `writer` takes, in the order it takes them.
///
/// # Safety
/// `layout` must be a live table layout of the game, laid out as `places` says.
pub unsafe fn entries_of_layout<'a>(places: &'a TablePlaces, layout: usize, writer: Writer<'a>) -> impl Iterator<Item = TableEntry> + 'a {
    // SAFETY (the reads): inside the caller's live layout, whose counts say how many entries follow.
    let count_at = move |place: usize| usize::from(unsafe { ((layout + place) as *const u8).read() });
    let count_of = move |category: Category| {
        let only_a_build_takes = match writer {
            Writer::Fill => None,
            Writer::Build(counts) => counts.of(category),
        };
        count_at(places.of(category).entry_count_in_layout) + only_a_build_takes.map_or(0, count_at)
    };
    let word_at = move |index: usize| unsafe { ((layout + places.first_entry_in_layout) as *const u32).add(index).read_unaligned() };
    let mut first_index_of_category = 0;
    Category::ALL.into_iter().flat_map(move |category| {
        let first_index = first_index_of_category;
        first_index_of_category += count_of(category);
        (first_index..first_index_of_category).map(move |index| entry_of(places, category, word_at(index)))
    })
}

/// What stands in the context's slot of `entry`.
///
/// # Safety
/// `context` must be a live context of the game, laid out as `places` says, read on the thread
/// that records into it.
pub unsafe fn bound_in_slot(places: &TablePlaces, context: usize, entry: &TableEntry) -> Bound {
    let category = places.of(entry.category);
    // SAFETY (both reads): slots of the caller's live context; the index was cut by the game's own mask.
    let address = unsafe { ((context + category.slots_in_context + entry.slot_index * SLOT_ADDRESS_BYTE_COUNT) as *const usize).read() };
    let element_count = category.element_counts_in_context.map_or(0, |counts| unsafe {
        ((context + counts + entry.slot_index * ELEMENT_COUNT_BYTE_COUNT) as *const u16).read()
    });
    match (address, element_count) {
        (_, 1..) => Bound::RawMemory { address, element_count },
        (0, 0) => Bound::Nothing,
        (object, 0) => Bound::Object(object),
    }
}

/// The address of the descriptor record `entry` takes for `bound`, or nothing while the slot
/// holds raw memory, which has no record yet.
///
/// # Safety
/// `bound` must have been read for `entry` from a live context, and the image must be mapped.
pub unsafe fn descriptor_record_of(places: &TablePlaces, entry: &TableEntry, bound: Bound) -> Option<usize> {
    let category = places.of(entry.category);
    let holder_of_the_address = match bound {
        Bound::RawMemory { .. } => return None,
        Bound::Object(object) => object + category.descriptor_in_object,
        Bound::Nothing => category.empty_descriptors_in_image + entry.empty_kind * SLOT_ADDRESS_BYTE_COUNT,
    };
    // SAFETY: a pointer field of a live object, or of the image's own array of empty records.
    Some(unsafe { (holder_of_the_address as *const usize).read() })
}

/// The addresses of the records a fill for `layout` would copy from `context` now, each with
/// its place in the table; nothing for a slot that holds raw memory.
///
/// # Safety
/// As `entries_of_layout`, `bound_in_slot` and `descriptor_record_of`.
unsafe fn records_bound(places: &TablePlaces, context: usize, layout: usize) -> impl Iterator<Item = Option<(usize, usize)>> + '_ {
    // SAFETY (all three): passed on from the caller; `bound` was read for its entry.
    unsafe { entries_of_layout(places, layout, Writer::Fill) }.map(move |entry| {
        let bound = unsafe { bound_in_slot(places, context, &entry) };
        let record = unsafe { descriptor_record_of(places, &entry, bound) }?;
        Some((record, entry.byte_place_in_table))
    })
}

/// A number of the bytes of all records bound for `layout`: the same for the same records, and
/// as good as always another for others. Nothing while a slot holds raw memory.
///
/// # Safety
/// As `entries_of_layout`, `bound_in_slot` and `descriptor_record_of`.
pub unsafe fn mark_of_the_records_bound(places: &TablePlaces, context: usize, layout: usize) -> Option<u64> {
    /// An odd number with its bits spread: the golden ratio's, as hashes of words take it.
    const SPREAD: u64 = 0x9e37_79b9_7f4a_7c15;
    let words = places.descriptor_record_byte_count() / size_of::<u64>();
    // SAFETY: passed on from the caller.
    unsafe { records_bound(places, context, layout) }.try_fold(0u64, |mark, record| {
        let (record, _) = record?;
        // SAFETY: a whole record, as the caller vouches.
        Some((0..words).fold(mark, |mark, word| {
            let word = unsafe { (record as *const u64).add(word).read_unaligned() };
            (mark.rotate_left(23) ^ word).wrapping_mul(SPREAD)
        }))
    })
}

/// Whether `table`, filled for `layout`, holds the records `context` has bound for it now.
///
/// # Safety
/// As `entries_of_layout`, `bound_in_slot` and `descriptor_record_of`; `table` must hold a
/// record for every entry of the layout.
pub unsafe fn table_holds_what_is_bound(places: &TablePlaces, context: usize, layout: usize, table: usize) -> bool {
    let record_byte_count = places.descriptor_record_byte_count();
    // SAFETY: a whole record at an address the caller vouches for.
    let record_at = |address: usize| unsafe { std::slice::from_raw_parts(address as *const u8, record_byte_count) };
    // SAFETY: passed on from the caller.
    unsafe { records_bound(places, context, layout) }
        .all(|record| record.is_some_and(|(record, place)| record_at(record) == record_at(table + place)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CONTEXT_STEP: i64 = 0x1000;
    const READ_SLOTS: i64 = 0x40;
    const READ_COUNTS: i64 = 0x80;
    const WRITTEN_SLOTS: i64 = 0xa0;
    const CONSTANT_SLOTS: i64 = 0xc0;
    const CONSTANT_COUNTS: i64 = 0xe0;

    fn field(name: &str) -> Option<i64> {
        Some(match name {
            "fill_context_step" => CONTEXT_STEP,
            "layout_read_view_count" => 0xb,
            "layout_written_view_count" => 0xd,
            "layout_constant_buffer_count" => 0xf,
            "layout_first_entry" => 0x18,
            "entry_shadow_index_mask" => 0x7ff,
            "entry_place_shift" => 0xb,
            "entry_place_byte_mask" => 0x7fe0,
            "entry_empty_kind_bit_field" => 0x20c,
            "entry_empty_kind_when_marked" => 4,
            "fill_read_views_stepped" => READ_SLOTS - CONTEXT_STEP,
            "fill_read_view_element_counts_stepped" => READ_COUNTS - CONTEXT_STEP,
            "fill_written_views_stepped" => WRITTEN_SLOTS - CONTEXT_STEP,
            "fill_constant_buffers_stepped" => CONSTANT_SLOTS - CONTEXT_STEP,
            "fill_constant_buffer_element_counts_stepped" => CONSTANT_COUNTS - CONTEXT_STEP,
            "view_descriptor" => 0x18,
            "constant_buffer_descriptor" => 0x38,
            "empty_read_view_descriptors" => 0x100,
            "empty_written_view_descriptors" => 0x200,
            "empty_constant_buffer_descriptor" => 0x300,
            _ => return None,
        })
    }

    fn places_at(image_base: usize) -> TablePlaces {
        TablePlaces::from_fields(image_base, field).unwrap()
    }

    /// An entry word as the game packs it: slot, empty kind, place counted in records.
    fn word(slot_index: u32, empty_kind: u32, record_place: u32) -> u32 {
        slot_index | empty_kind << 12 | record_place << 16
    }

    fn layout(read: &[u32], written: &[u32], constant: &[u32]) -> Vec<u8> {
        let mut bytes = vec![0u8; 0x18];
        bytes[0xb] = read.len() as u8;
        bytes[0xd] = written.len() as u8;
        bytes[0xf] = constant.len() as u8;
        for word in read.iter().chain(written).chain(constant) {
            bytes.extend(word.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn the_record_size_and_the_steps_come_from_the_fields() {
        let places = places_at(0);
        assert_eq!(places.descriptor_record_byte_count(), 32);
        assert_eq!(places.of(Category::ReadView).slots_in_context, READ_SLOTS as usize);
        assert_eq!(places.of(Category::WrittenView).element_counts_in_context, None);
        assert_eq!(
            places.of(Category::ConstantBuffer).element_counts_in_context,
            Some(CONSTANT_COUNTS as usize)
        );
    }

    #[test]
    fn entries_come_in_the_order_of_the_categories() {
        let places = places_at(0);
        let layout = layout(
            &[word(3, 1, 2), word(5, 0, 0) | ENTRY_EMPTY_KIND_MARK],
            &[word(1, 2, 1)],
            &[word(2, 3, 4)],
        );
        // SAFETY: the layout lives here and holds the entries its counts say.
        let entries: Vec<TableEntry> = unsafe { entries_of_layout(&places, layout.as_ptr() as usize, Writer::Fill) }.collect();
        let entry = |category, slot_index, record_place: usize, empty_kind| TableEntry {
            category,
            slot_index,
            byte_place_in_table: record_place * 32,
            empty_kind,
        };
        assert_eq!(
            entries,
            vec![
                entry(Category::ReadView, 3, 2, 1),
                entry(Category::ReadView, 5, 0, 4),
                entry(Category::WrittenView, 1, 1, 2),
                entry(Category::ConstantBuffer, 2, 4, 0),
            ]
        );
    }

    #[test]
    fn a_build_takes_the_entries_of_both_counts_of_a_category_of_views_and_a_fill_those_of_one() {
        let places = places_at(0);
        let counts = CountsOnlyABuildTakes::from_fields(|field| match field {
            "layout_read_view_count_only_a_build_takes" => Some(0xa),
            "layout_written_view_count_only_a_build_takes" => Some(0xc),
            _ => None,
        })
        .unwrap();
        // Three read views, two written, one constant buffer; a fill would take one read
        // view, one written and the constant buffer, from the same first entry.
        let mut layout = layout(&[word(1, 0, 0)], &[word(2, 0, 1)], &[word(3, 0, 2)]);
        layout[0xa] = 2;
        layout[0xc] = 1;
        for word in [word(4, 0, 3), word(5, 0, 4), word(6, 0, 5)] {
            layout.extend(word.to_le_bytes());
        }
        let slots_of = |writer| -> Vec<(Category, usize)> {
            // SAFETY: the layout lives here and holds the entries its counts say.
            unsafe { entries_of_layout(&places, layout.as_ptr() as usize, writer) }
                .map(|entry| (entry.category, entry.slot_index))
                .collect()
        };
        assert_eq!(
            slots_of(Writer::Build(&counts)),
            vec![
                (Category::ReadView, 1),
                (Category::ReadView, 2),
                (Category::ReadView, 3),
                (Category::WrittenView, 4),
                (Category::WrittenView, 5),
                (Category::ConstantBuffer, 6),
            ]
        );
        assert_eq!(
            slots_of(Writer::Fill),
            vec![(Category::ReadView, 1), (Category::WrittenView, 2), (Category::ConstantBuffer, 3)]
        );
        assert_eq!(
            CountsOnlyABuildTakes::from_fields(|_| None),
            Err(PlacesError::FieldNotKnown {
                field: "layout_read_view_count_only_a_build_takes"
            })
        );
    }

    #[test]
    fn a_slot_holds_nothing_an_object_or_raw_memory() {
        let places = places_at(0);
        let mut context = vec![0u64; 0x20];
        context[READ_SLOTS as usize / 8 + 1] = 0x5000;
        context[READ_SLOTS as usize / 8 + 2] = 0x6000;
        // The element count of read slot 2.
        context[READ_COUNTS as usize / 8] = 7 << 32;
        let slot = |slot_index| TableEntry {
            category: Category::ReadView,
            slot_index,
            byte_place_in_table: 0,
            empty_kind: 0,
        };
        // SAFETY: the context lives here and is as long as the places need.
        let bound = |slot_index| unsafe { bound_in_slot(&places, context.as_ptr() as usize, &slot(slot_index)) };
        assert_eq!(bound(0), Bound::Nothing);
        assert_eq!(bound(1), Bound::Object(0x5000));
        assert_eq!(
            bound(2),
            Bound::RawMemory {
                address: 0x6000,
                element_count: 7
            }
        );
    }

    #[test]
    fn the_record_is_the_objects_or_the_empty_one_of_the_entrys_kind() {
        // An "image" of empty record addresses, and an object with its record address.
        let mut image = vec![0usize; 0x80];
        image[0x100 / 8 + 4] = 0xeeee;
        image[0x300 / 8] = 0xcccc;
        let places = places_at(image.as_ptr() as usize);
        let mut object = [0usize; 8];
        object[0x18 / 8] = 0x1111;
        object[0x38 / 8] = 0x2222;
        let entry = |category, empty_kind| TableEntry {
            category,
            slot_index: 0,
            byte_place_in_table: 0,
            empty_kind,
        };
        // SAFETY: the object and the image live here.
        let record = |category, empty_kind, bound| unsafe { descriptor_record_of(&places, &entry(category, empty_kind), bound) };
        let bound_object = Bound::Object(object.as_ptr() as usize);
        assert_eq!(record(Category::ReadView, 0, bound_object), Some(0x1111));
        assert_eq!(record(Category::ConstantBuffer, 0, bound_object), Some(0x2222));
        assert_eq!(record(Category::ReadView, 4, Bound::Nothing), Some(0xeeee));
        assert_eq!(record(Category::ConstantBuffer, 0, Bound::Nothing), Some(0xcccc));
        let raw = Bound::RawMemory {
            address: 1,
            element_count: 1,
        };
        assert_eq!(record(Category::ReadView, 0, raw), None);
    }

    #[test]
    fn a_missing_field_is_named() {
        let without = |name: &'static str| if name == "view_descriptor" { None } else { field(name) };
        assert_eq!(
            TablePlaces::from_fields(0, without),
            Err(PlacesError::FieldNotKnown { field: "view_descriptor" })
        );
    }

    /// A context with one object bound for reading, its record, the image's empty records, and
    /// a layout that takes the object at record place 1 and an empty constant buffer at place 0.
    struct FilledGame {
        image: Vec<usize>,
        context: Vec<usize>,
        layout: Vec<u8>,
        records: Vec<[u8; 32]>,
        object: Vec<usize>,
    }

    fn filled_game() -> FilledGame {
        let records = vec![[0x11u8; 32], [0xcc; 32]];
        let mut object = vec![0usize; 8];
        object[0x18 / 8] = records[0].as_ptr() as usize;
        let mut image = vec![0usize; 0x80];
        image[0x300 / 8] = records[1].as_ptr() as usize;
        let mut context = vec![0usize; 0x20];
        context[READ_SLOTS as usize / 8 + 3] = object.as_ptr() as usize;
        FilledGame {
            image,
            context,
            layout: layout(&[word(3, 0, 1)], &[], &[word(2, 0, 0)]),
            records,
            object,
        }
    }

    /// Whether `table` holds what the game has bound, and the mark of that.
    fn asked(game: &FilledGame, table: &[[u8; 32]; 2]) -> (bool, Option<u64>) {
        let places = places_at(game.image.as_ptr() as usize);
        assert_eq!(game.object.len(), 8);
        let (context, layout) = (game.context.as_ptr() as usize, game.layout.as_ptr() as usize);
        // SAFETY: everything the places lead to lives in `game`, and the table holds both records.
        unsafe {
            (
                table_holds_what_is_bound(&places, context, layout, table.as_ptr() as usize),
                mark_of_the_records_bound(&places, context, layout),
            )
        }
    }

    #[test]
    fn a_table_filled_from_the_slots_holds_what_is_bound_until_a_record_is_another() {
        let mut game = filled_game();
        let table = [game.records[1], game.records[0]];
        let (holds, mark) = asked(&game, &table);
        assert!(holds && mark.is_some());
        assert_eq!(asked(&game, &table).1, mark);
        // The same object with its record written over.
        game.records[0][31] = 0x22;
        let (holds, another) = asked(&game, &table);
        assert!(!holds && another.is_some() && another != mark);
    }

    #[test]
    fn raw_memory_in_a_slot_has_no_mark_and_is_in_no_table() {
        let mut game = filled_game();
        // The element count of read slot 3.
        game.context[READ_COUNTS as usize / 8] = 5 << 48;
        assert_eq!(asked(&game, &[game.records[1], game.records[0]]), (false, None));
    }
}
