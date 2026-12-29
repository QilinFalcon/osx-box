//! What stands behind the tables of the program a context has bound: for every table the
//! game's flush makes from a layout of the program, every entry with what the context holds
//! in its slot and the resource behind that. One walk for whoever asks what a draw or a
//! dispatch reaches through its tables.
//!
//! A table that other code of the game prepared for a bank is not made from the context's
//! slots: it is counted and not read.
//!
//! Read in the code of the one build, nothing compared in the running game: a slot of
//! constants holds the buffer itself, a slot of views a view (`resources::view`).
use super::arguments::{ArgumentPlaces, TableSource, TableSourcePlaces, table_sources};
use super::tables::{Bound, Category, TablePlaces, Writer, bound_in_slot, entries_of_layout};
use crate::pass::bound::{ResourceObject, ViewObject};
use crate::resources::buffer::{BufferFacts, BufferPlaces, read_buffer};
use crate::resources::resource::{ResourceKind, ResourcePlaces, read_resource};
use crate::resources::view::{ViewPlaces, read_view};

/// Where the game keeps what this walk reads. From discovery.
#[derive(Clone, Copy, Debug)]
pub struct BoundInTablesPlaces {
    bound_program_in_context: usize,
    arguments: ArgumentPlaces,
    sources: TableSourcePlaces,
    tables: TablePlaces,
    views: ViewPlaces,
    resources: ResourcePlaces,
    buffers: BufferPlaces,
}

impl BoundInTablesPlaces {
    /// For a graphics context. `field` gives what discovery read under a name, `draw_field`
    /// the same for the names of the draw flush. An error names what is missing, as text for
    /// a report.
    pub fn of_draws(
        image_base: usize,
        field: impl Fn(&'static str) -> Option<i64> + Copy,
        draw_field: impl Fn(&'static str) -> Option<i64> + Copy,
    ) -> Result<Self, String> {
        fn text<Error: std::fmt::Debug>(error: Error) -> String {
            format!("{error:?}")
        }
        let bound_program = field("draw_bound_program").and_then(|place| usize::try_from(place).ok());
        Ok(Self {
            bound_program_in_context: bound_program.ok_or("draw_bound_program is not known")?,
            arguments: ArgumentPlaces::from_fields(draw_field).map_err(text)?,
            sources: TableSourcePlaces::from_fields(draw_field).map_err(text)?,
            tables: TablePlaces::from_fields(image_base, field).map_err(text)?,
            views: ViewPlaces::of_read_views(field).map_err(text)?,
            resources: ResourcePlaces::from_fields(field).map_err(text)?,
            buffers: BufferPlaces::from_fields(field).map_err(text)?,
        })
    }
}

/// A buffer of the game that stands behind a slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferBehindASlot {
    pub resource: ResourceObject,
    /// Zero while the host has made no object for it.
    pub object_of_the_host: usize,
    /// Where its memory is for the CPU; zero while it has none of its own.
    pub memory_address: usize,
    pub facts: BufferFacts,
}

/// What stands behind the slot of an entry that has something bound.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BehindASlot {
    /// Raw memory the game turns into a view when its flush fills a table with the slot.
    RawMemory {
        address: usize,
        element_count: u16,
    },
    /// A view that is on no resource.
    ViewOnNoResource,
    Texture {
        resource: ResourceObject,
        object_of_the_host: usize,
    },
    Buffer(BufferBehindASlot),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundEntry {
    /// The bank of the program the table is for.
    pub bank: usize,
    pub category: Category,
    /// Which slot of its category in the context the entry takes.
    pub slot_index: usize,
    pub behind: BehindASlot,
}

/// Everything bound behind the tables of one program in one context.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BoundInTables {
    /// In the order of the banks, then of each layout's entries; entries with nothing bound
    /// are left out.
    pub entries: Vec<BoundEntry>,
    pub tables_prepared_by_other_code: u64,
}

/// What stands behind the tables of the program bound in `context`; nothing when no program
/// is bound.
///
/// # Safety
/// `context` must be a live graphics context of the game, laid out as `places` says, read on
/// the thread that records into it at a moment when what stands in its slots is alive (the
/// game's function has just sent a draw with it).
pub unsafe fn bound_in_the_tables(places: &BoundInTablesPlaces, context: usize) -> Option<BoundInTables> {
    // SAFETY: a word of the caller's live context.
    let program = unsafe { ((context + places.bound_program_in_context) as *const usize).read() };
    if program == 0 {
        return None;
    }
    let mut bound = BoundInTables::default();
    // SAFETY: the caller's live context and the program bound in it.
    let sources = unsafe { table_sources(&places.arguments, &places.sources, context, program) };
    for (bank, source) in sources {
        let layout = match source {
            TableSource::Prepared(_) => {
                bound.tables_prepared_by_other_code += 1;
                continue;
            }
            TableSource::OfLayout(0) => continue,
            TableSource::OfLayout(layout) => layout,
        };
        // SAFETY: a layout of the live program.
        for entry in unsafe { entries_of_layout(&places.tables, layout, Writer::Fill) } {
            // SAFETY: a slot of the caller's live context.
            let behind = match unsafe { bound_in_slot(&places.tables, context, &entry) } {
                Bound::Nothing => continue,
                Bound::RawMemory { address, element_count } => BehindASlot::RawMemory { address, element_count },
                // SAFETY: what stands in a slot of the live context.
                Bound::Object(object) => unsafe { behind_an_object(places, entry.category, object) },
            };
            bound.entries.push(BoundEntry {
                bank,
                category: entry.category,
                slot_index: entry.slot_index,
                behind,
            });
        }
    }
    Some(bound)
}

/// # Safety
/// `object` must be what a live context holds in a slot of `category`.
unsafe fn behind_an_object(places: &BoundInTablesPlaces, category: Category, object: usize) -> BehindASlot {
    let resource = match category {
        Category::ConstantBuffer => Some(ResourceObject(object)),
        // SAFETY: a slot of views holds a view.
        Category::ReadView | Category::WrittenView => unsafe { read_view(&places.views, ViewObject(object)) }.map(|view| view.resource),
    };
    let Some(resource) = resource else {
        return BehindASlot::ViewOnNoResource;
    };
    // SAFETY: the resource of a bound view, or a bound buffer of constants.
    let facts = unsafe { read_resource(&places.resources, resource) };
    match facts.kind {
        ResourceKind::Texture => BehindASlot::Texture {
            resource,
            object_of_the_host: facts.object_of_the_host,
        },
        ResourceKind::Buffer => BehindASlot::Buffer(BufferBehindASlot {
            resource,
            object_of_the_host: facts.object_of_the_host,
            memory_address: facts.memory_address,
            // SAFETY: the resource is a buffer.
            facts: unsafe { read_buffer(&places.buffers, resource) },
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::resources::buffer::BufferAddress;
    use crate::resources::places::synthetic::Object;
    use crate::resources::resource::Usage;

    const BOUND_PROGRAM: usize = 0x8;
    const COUNTER_START: i64 = 0x40;
    const MADE_TABLES: i64 = COUNTER_START * 8;
    const TABLE_PARAMETERS: usize = 0x20;
    const NO_TABLE: u8 = 0xff;
    const TABLE_LAYOUTS: usize = 0x40;
    const PREPARED_TABLES: usize = 0x300;
    const CONTEXT_STEP: i64 = 0x1000;
    const READ_SLOTS: usize = 0x400;
    const READ_COUNTS: usize = 0x440;
    const WRITTEN_SLOTS: usize = 0x480;
    const CONSTANT_SLOTS: usize = 0x4c0;
    const CONSTANT_COUNTS: usize = 0x500;
    const VIEW_RESOURCE: usize = 8;
    const KIND_WORD: usize = 2;
    const TEXTURE_KIND: u16 = 0x180;
    const BUFFER_KIND: u16 = 0x200;

    fn field(name: &'static str) -> Option<i64> {
        let stepped = |place: usize| place as i64 - CONTEXT_STEP;
        Some(match name {
            "draw_bound_program" => BOUND_PROGRAM as i64,
            "flush_bank_counter_start" => COUNTER_START,
            "flush_bank_counter_end" => COUNTER_START + 4,
            "flush_table_parameters_biased" => TABLE_PARAMETERS as i64 - COUNTER_START,
            "flush_table_parameter_none" => i64::from(NO_TABLE),
            "flush_table_layouts_biased" => TABLE_LAYOUTS as i64 - MADE_TABLES,
            "flush_prepared_tables_biased" => PREPARED_TABLES as i64 - MADE_TABLES,
            "program_read_buffer_first" => 0x28,
            "program_read_buffer_count" => 0x29,
            "read_buffers" => 0x10,
            "program_written_buffer_first" => 0x2a,
            "program_written_buffer_count" => 0x2b,
            "written_buffers" => 0x20,
            "program_constant_first" => 0x2c,
            "program_constant_count" => 0x2d,
            "constants" => 0x30,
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
            "fill_read_views_stepped" => stepped(READ_SLOTS),
            "fill_read_view_element_counts_stepped" => stepped(READ_COUNTS),
            "fill_written_views_stepped" => stepped(WRITTEN_SLOTS),
            "fill_constant_buffers_stepped" => stepped(CONSTANT_SLOTS),
            "fill_constant_buffer_element_counts_stepped" => stepped(CONSTANT_COUNTS),
            "view_descriptor" => 0x18,
            "constant_buffer_descriptor" => 0x38,
            "empty_read_view_descriptors" => 0x100,
            "empty_written_view_descriptors" => 0x200,
            "empty_constant_buffer_descriptor" => 0x300,
            "read_view_resource" => VIEW_RESOURCE as i64,
            "read_view_parts" => 20,
            "resource_kind_word" => KIND_WORD as i64,
            "resource_kind_bits" => 0x380,
            "resource_kind_bits_of_a_texture" => i64::from(TEXTURE_KIND),
            "resource_usage" => 4,
            "resource_tracking_number" => 6,
            "resource_memory" => 8,
            "resource_object_of_the_host" => 16,
            "buffer_element_count" => 40,
            "buffer_element_size_word" => 44,
            "buffer_element_size_bits" => 0xfff,
            "buffer_usage_of_constants" => 0x4,
            "buffer_address" => 48,
            "counts_buffer_flags" => 2,
            "counts_buffer_part_flags" => 0x40,
            "counts_buffer_part_start" => 56,
            _ => return None,
        })
    }

    fn places() -> BoundInTablesPlaces {
        BoundInTablesPlaces::of_draws(0, field, field).unwrap()
    }

    /// A buffer of `element_count` elements of 16 bytes with its memory at `memory`.
    fn buffer(usage: u16, element_count: u32, memory: usize, object_of_the_host: usize) -> Object {
        Object::new(64)
            .put(KIND_WORD, BUFFER_KIND)
            .put(4, usage)
            .put(8, memory)
            .put(16, object_of_the_host)
            .put(40, element_count)
            .put(44, 16u16)
            .put(48, memory as u64)
    }

    fn view_on(resource: usize) -> Object {
        Object::new(32).put(VIEW_RESOURCE, resource)
    }

    /// A layout whose entries take these slots of each category.
    fn layout(read: &[u32], written: &[u32], constant: &[u32]) -> Object {
        let mut layout = Object::new(0x18 + 4 * (read.len() + written.len() + constant.len()))
            .put(0xb, read.len() as u8)
            .put(0xd, written.len() as u8)
            .put(0xf, constant.len() as u8);
        for (index, slot) in read.iter().chain(written).chain(constant).enumerate() {
            layout = layout.put(0x18 + 4 * index, *slot);
        }
        layout
    }

    fn context() -> Object {
        Object::new(0x600)
    }

    fn program(table_parameters: [u8; 4], layouts: [usize; 4]) -> Object {
        Object::new(0x60)
            .put(TABLE_PARAMETERS, table_parameters)
            .put(TABLE_LAYOUTS, layouts)
    }

    fn read(context: &Object) -> Option<BoundInTables> {
        // SAFETY: the context and all it leads to live in the test and are as long as the places need.
        unsafe { bound_in_the_tables(&places(), context.address()) }
    }

    #[test]
    fn a_context_without_a_program_has_nothing_bound() {
        assert_eq!(read(&context()), None);
    }

    #[test]
    fn every_bound_entry_is_followed_to_what_stands_behind_it() {
        let read_buffer = buffer(0x20, 100, 0x7000, 0);
        let texture = Object::new(40).put(KIND_WORD, TEXTURE_KIND).put(16, 0x9100usize);
        let written_buffer = buffer(0x40, 8, 0x8000, 0x9200);
        let constants = buffer(0x4, 4, 0xa000, 0);
        let views = [
            view_on(read_buffer.address()),
            view_on(texture.address()),
            view_on(0),
            view_on(written_buffer.address()),
        ];
        // Read slots 0 to 4, of which 3 is left empty; written slot 0; constant slots 1 and 2,
        // of which 2 is left empty.
        let made = layout(&[0, 1, 2, 3, 4], &[0], &[1, 2]);
        let never_read = 0xdead_0000usize;
        let program = program([5, NO_TABLE, 6, 7], [made.address(), never_read, never_read, 0]);
        let context = context()
            .put(BOUND_PROGRAM, program.address())
            // Bank 2 has a table other code prepared.
            .put(PREPARED_TABLES + 2 * 8, 0x5555u64)
            .put(READ_SLOTS, views[0].address())
            .put(READ_SLOTS + 8, views[1].address())
            .put(READ_SLOTS + 2 * 8, 0x6000usize)
            .put(READ_COUNTS + 2 * 2, 3u16)
            .put(READ_SLOTS + 4 * 8, views[2].address())
            .put(WRITTEN_SLOTS, views[3].address())
            .put(CONSTANT_SLOTS + 8, constants.address());

        let facts = |usage, element_count, address| BufferFacts {
            element_count,
            element_byte_count: 16,
            usage: Usage(usage),
            address,
            start_in_larger_buffer: None,
        };
        let entry = |category, behind| (category, behind);
        let bound = read(&context).unwrap();
        let slots: Vec<_> = bound.entries.iter().map(|entry| (entry.bank, entry.slot_index)).collect();
        assert_eq!(slots, [(0, 0), (0, 1), (0, 2), (0, 4), (0, 0), (0, 1)]);
        assert_eq!(bound.tables_prepared_by_other_code, 1);
        let entries: Vec<_> = bound.entries.iter().map(|entry| (entry.category, entry.behind)).collect();
        assert_eq!(
            entries,
            vec![
                entry(
                    Category::ReadView,
                    BehindASlot::Buffer(BufferBehindASlot {
                        resource: ResourceObject(read_buffer.address()),
                        object_of_the_host: 0,
                        memory_address: 0x7000,
                        facts: facts(0x20, 100, BufferAddress::OfItsMemory(0x7000)),
                    })
                ),
                entry(
                    Category::ReadView,
                    BehindASlot::Texture {
                        resource: ResourceObject(texture.address()),
                        object_of_the_host: 0x9100,
                    }
                ),
                entry(
                    Category::ReadView,
                    BehindASlot::RawMemory {
                        address: 0x6000,
                        element_count: 3,
                    }
                ),
                entry(Category::ReadView, BehindASlot::ViewOnNoResource),
                entry(
                    Category::WrittenView,
                    BehindASlot::Buffer(BufferBehindASlot {
                        resource: ResourceObject(written_buffer.address()),
                        object_of_the_host: 0x9200,
                        memory_address: 0x8000,
                        facts: facts(0x40, 8, BufferAddress::OfItsMemory(0x8000)),
                    })
                ),
                entry(
                    Category::ConstantBuffer,
                    BehindASlot::Buffer(BufferBehindASlot {
                        resource: ResourceObject(constants.address()),
                        object_of_the_host: 0,
                        memory_address: 0xa000,
                        facts: facts(0x4, 4, BufferAddress::OfItsConstantsEntry(0xa000)),
                    })
                ),
            ]
        );
    }

    #[test]
    fn a_missing_place_is_named() {
        let without = |name: &'static str| if name == "read_view_resource" { None } else { field(name) };
        let error = BoundInTablesPlaces::of_draws(0, without, field).unwrap_err();
        assert!(error.contains("read_view_resource"), "{error}");
    }
}
