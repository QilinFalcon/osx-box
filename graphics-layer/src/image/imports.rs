//! The functions an image imports by name: for each, the slot of the import address table the
//! loader writes the function's address into.
//!
//! Read from the import directory: one descriptor per module the image imports from, each with
//! a table of what is imported (a name, or a number) and, entry for entry, the table of slots.
//! The names stay as the file has them when the image is loaded; only the slots are written.
use super::{Image, Rva};

const DESCRIPTOR_BYTE_COUNT: usize = 20;
const DESCRIPTOR_NAMES_TABLE_FIELD: usize = 0;
const DESCRIPTOR_MODULE_NAME_FIELD: usize = 12;
const DESCRIPTOR_SLOTS_TABLE_FIELD: usize = 16;
const ENTRY_BYTE_COUNT: usize = 8;
/// An entry with this bit imports by number, not by name.
const ENTRY_BY_NUMBER: u64 = 1 << 63;
/// In front of an imported name: a hint for the loader.
const HINT_BYTE_COUNT: Rva = 2;

fn field(descriptor: &[u8], at: usize) -> Rva {
    Rva::from_le_bytes([descriptor[at], descriptor[at + 1], descriptor[at + 2], descriptor[at + 3]])
}

impl Image<'_> {
    /// Whether the text that ends with a zero byte at `rva` is `name`.
    fn names_at(&self, rva: Rva, name: &str) -> bool {
        self.read(rva, name.len() + 1)
            .is_some_and(|bytes| &bytes[..name.len()] == name.as_bytes() && bytes[name.len()] == 0)
    }

    /// The slots of one module's imports named `name`.
    fn import_slots_of_a_module<'a>(&'a self, descriptor: &'a [u8], name: &'a str) -> impl Iterator<Item = Rva> + 'a {
        let slots = field(descriptor, DESCRIPTOR_SLOTS_TABLE_FIELD);
        // A module bound without a table of names keeps them in the slots until it is loaded.
        let names = match field(descriptor, DESCRIPTOR_NAMES_TABLE_FIELD) {
            0 => slots,
            names => names,
        };
        (0..)
            .map_while(move |index: Rva| {
                let entry = self.read(names.checked_add(index.checked_mul(ENTRY_BYTE_COUNT as Rva)?)?, ENTRY_BYTE_COUNT)?;
                let entry = u64::from_le_bytes(entry.try_into().ok()?);
                (entry != 0).then_some((index, entry))
            })
            .filter(move |(_, entry)| {
                entry & ENTRY_BY_NUMBER == 0
                    && Rva::try_from(*entry).is_ok_and(|hint_and_name| self.names_at(hint_and_name.saturating_add(HINT_BYTE_COUNT), name))
            })
            .map(move |(index, _)| slots + index * ENTRY_BYTE_COUNT as Rva)
    }

    /// The slot the loader writes the address of the function imported by `name` into, from
    /// whichever module. Nothing if the image imports no function by that name, or imports
    /// the name from two modules.
    pub fn import_slot(&self, name: &str) -> Option<Rva> {
        self.import_slot_of_the_directory_at(self.import_directory?, name)
    }

    /// The same, of the import directory at `directory`: a loader that binds the imports
    /// itself may have moved what the headers say, and then it gives where the directory is.
    pub fn import_slot_of_the_directory_at(&self, directory: Rva, name: &str) -> Option<Rva> {
        let mut found = (0..)
            .map_while(|index: Rva| {
                let descriptor = self.read(
                    directory.checked_add(index.checked_mul(DESCRIPTOR_BYTE_COUNT as Rva)?)?,
                    DESCRIPTOR_BYTE_COUNT,
                )?;
                (field(descriptor, DESCRIPTOR_MODULE_NAME_FIELD) != 0).then_some(descriptor)
            })
            .flat_map(|descriptor| self.import_slots_of_a_module(descriptor, name));
        let slot = found.next()?;
        found.next().is_none().then_some(slot)
    }
}

#[cfg(test)]
mod tests {
    use crate::image::test_image::{TestImageBuilder, imports};
    use crate::image::{Image, Layout};

    #[test]
    fn an_import_is_found_by_its_name_in_both_layouts_and_only_if_one_module_gives_it() {
        let builder = TestImageBuilder::new().code(&[0xc3]);
        let (data, [first_slots, second_slots]) = imports(
            builder.read_only_data_start(),
            &[Some("MakeThing"), None, Some("MakeThingElse")],
            &[Some("Shared"), Some("Make")],
        );
        let built = builder
            .read_only_data(&data)
            .import_directory_at_the_start_of_read_only_data()
            .build();
        for (bytes, layout) in [(&built.file_bytes, Layout::File), (&built.memory_bytes, Layout::Memory)] {
            let image = Image::parse(bytes, layout, None).unwrap();
            assert_eq!(image.import_slot("MakeThing"), Some(first_slots));
            assert_eq!(image.import_slot("MakeThingElse"), Some(first_slots + 16));
            assert_eq!(image.import_slot("Make"), Some(second_slots + 8));
            assert_eq!(image.import_slot("MakeNothing"), None);
            assert_eq!(image.import_slot(""), None);
        }

        let builder = TestImageBuilder::new().code(&[0xc3]);
        let (data, _) = imports(builder.read_only_data_start(), &[Some("Shared")], &[Some("Shared")]);
        let built = builder
            .read_only_data(&data)
            .import_directory_at_the_start_of_read_only_data()
            .build();
        let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
        assert_eq!(image.import_slot("Shared"), None);

        let without = TestImageBuilder::new().code(&[0xc3]).build();
        assert_eq!(
            Image::parse(&without.file_bytes, Layout::File, None)
                .unwrap()
                .import_slot("MakeThing"),
            None
        );
    }

    #[test]
    fn an_import_is_found_from_the_place_the_loader_gives_when_the_headers_say_the_end_of_the_directory() {
        let builder = TestImageBuilder::new().code(&[0xc3]);
        let directory = builder.read_only_data_start();
        let (data, [first_slots, second_slots]) = imports(directory, &[Some("MakeThing")], &[Some("Make")]);
        let built = builder.read_only_data(&data).import_directory_moved_behind_its_modules(2).build();
        let image = Image::parse(&built.memory_bytes, Layout::Memory, None).unwrap();
        assert_eq!(image.import_slot("MakeThing"), None);
        assert_eq!(image.import_slot_of_the_directory_at(directory, "MakeThing"), Some(first_slots));
        assert_eq!(image.import_slot_of_the_directory_at(directory, "Make"), Some(second_slots));
        assert_eq!(image.import_slot_of_the_directory_at(directory, "MakeNothing"), None);
    }
}
