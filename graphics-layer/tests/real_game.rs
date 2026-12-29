//! Discovery against the real game, and against copies of it altered in memory.
//! Ignored by default: see `common` for what they need.

mod common;

use common::{laid_out_as_in_memory, real_game};
use graphics_layer::authoring::KnownBuild;
use graphics_layer::description::Description;
use graphics_layer::discovery::{Discovery, discover};
use graphics_layer::image::{Image, Layout, Rva};

const POINTER_BYTE_COUNT: usize = 8;

#[derive(Debug, Default, PartialEq, Eq)]
struct Score {
    right: usize,
    wrong: usize,
    not_located: usize,
}

impl Score {
    fn count<Value: PartialEq>(&mut self, found: Option<Result<Value, graphics_layer::discovery::NotLocated>>, known: Value) {
        match found {
            Some(Ok(value)) if value == known => self.right += 1,
            Some(Ok(_)) => self.wrong += 1,
            _ => self.not_located += 1,
        }
    }
}

fn method_score(discovery: &Discovery, known: &KnownBuild) -> Score {
    let mut score = Score::default();
    for interface in &known.interfaces {
        for method in &interface.methods {
            let found = discovery
                .interface(&interface.name)
                .and_then(|located| located.method(&method.name))
                .cloned();
            score.count(found.map(|location| location.map(|location| location.code)), method.code);
        }
    }
    score
}

fn function_score(discovery: &Discovery, known: &KnownBuild) -> Score {
    let mut score = Score::default();
    let is_place_of = |other: &str, place: Rva| known.functions.iter().any(|(name, code)| name == other && *code == place);
    for (name, code) in &known.functions {
        // Look-alikes are right at any place the known build has one of their set.
        let expected = discovery.agreed_place(name, *code, is_place_of).unwrap_or(*code);
        score.count(discovery.functions.get(name).cloned(), expected);
    }
    score
}

fn discover_in(bytes: &[u8], layout: Layout, description: &Description) -> Discovery {
    let image = Image::parse(bytes, layout, None).expect("a PE image");
    discover(&image, description)
}

fn known_function(known: &KnownBuild, name: &str) -> Rva {
    known
        .functions
        .iter()
        .find(|(function, _)| function == name)
        .expect("a known function")
        .1
}

#[test]
#[ignore = "needs the game exe"]
fn the_unaltered_game_has_no_wrong_answer_and_few_gaps() {
    let game = real_game();
    let discovery = discover_in(&game.file_bytes, Layout::File, &game.description);
    assert_eq!(
        method_score(&discovery, &game.known),
        Score {
            right: 190,
            wrong: 0,
            not_located: 0
        }
    );
    let functions = function_score(&discovery, &game.known);
    assert_eq!(functions.wrong, 0);
    assert!(functions.right >= 50, "{functions:?}");
    for (name, value) in &game.known.fields {
        if let Some(Ok(found)) = discovery.fields.get(name) {
            assert_eq!(found, value, "field {name}");
        }
    }
}

#[test]
#[ignore = "needs the game exe"]
fn the_image_laid_out_as_in_memory_gives_the_same_answers() {
    let game = real_game();
    let from_file = Image::parse(&game.file_bytes, Layout::File, None).unwrap();
    let memory_bytes = laid_out_as_in_memory(&game.file_bytes);
    let in_memory = discover_in(&memory_bytes, Layout::Memory, &game.description);
    assert_eq!(in_memory, discover(&from_file, &game.description));
}

#[test]
#[ignore = "needs the game exe"]
fn a_method_inserted_into_the_table_moves_the_later_ones_and_nothing_goes_wrong() {
    let game = real_game();
    let original = discover_in(&game.file_bytes, Layout::File, &game.description);
    let graphics = original.interface("graphics").unwrap();
    let entries: Vec<Rva> = graphics
        .methods
        .iter()
        .map(|method| method.location.clone().unwrap().table_entry)
        .collect();
    let insert_at = entries.len() / 2;

    let mut altered = game.file_bytes.clone();
    let image = Image::parse(&game.file_bytes, Layout::File, None).unwrap();
    let offset_of = |index: usize| image.buffer_offset_of(entries[index]).unwrap();
    // Everything from `insert_at` moves one entry down (the last method falls out), and the
    // freed entry gets a pointer to code that is no method here: a direct function.
    for index in (insert_at + 1..entries.len()).rev() {
        altered.copy_within(offset_of(index - 1)..offset_of(index - 1) + POINTER_BYTE_COUNT, offset_of(index));
    }
    let stranger = image.address_of(known_function(&game.known, "clear"));
    altered[offset_of(insert_at)..offset_of(insert_at) + POINTER_BYTE_COUNT].copy_from_slice(&stranger.to_le_bytes());

    let discovery = discover_in(&altered, Layout::File, &game.description);
    let found = discovery.interface("graphics").unwrap();
    for (index, method) in found.methods.iter().enumerate().take(entries.len() - 1) {
        let location = method
            .location
            .clone()
            .unwrap_or_else(|reason| panic!("{}: {reason:?}", method.name));
        let expected_entry = if index < insert_at { entries[index] } else { entries[index + 1] };
        assert_eq!(location.table_entry, expected_entry, "{}", method.name);
        assert_eq!(location.code, graphics.methods[index].location.clone().unwrap().code);
    }
    assert!(found.methods.last().unwrap().location.is_err());
    assert_eq!(method_score(&discovery, &game.known).wrong, 0);
}

#[test]
#[ignore = "needs the game exe"]
fn a_function_with_other_code_is_not_located_and_nothing_else_goes_wrong() {
    let game = real_game();
    let image = Image::parse(&game.file_bytes, Layout::File, None).unwrap();
    let target = known_function(&game.known, "barrier_build");
    let mut altered = game.file_bytes.clone();
    let offset = image.buffer_offset_of(target).unwrap();
    // `xor eax, eax; ret` in place of the function's first instructions.
    altered[offset..offset + 3].copy_from_slice(&[0x31, 0xc0, 0xc3]);

    let discovery = discover_in(&altered, Layout::File, &game.description);
    assert!(discovery.functions["barrier_build"].is_err());
    assert_eq!(function_score(&discovery, &game.known).wrong, 0);
    assert_eq!(method_score(&discovery, &game.known).wrong, 0);
    let unaltered = function_score(&discover(&image, &game.description), &game.known);
    assert!(function_score(&discovery, &game.known).right < unaltered.right);
}

#[test]
#[ignore = "needs the game exe"]
fn a_field_moved_in_the_code_that_witnesses_it_is_read_at_its_new_place() {
    const FIELD: &str = "context_type";
    const SHIFT: i64 = 0x10;
    let game = real_game();
    let image = Image::parse(&game.file_bytes, Layout::File, None).unwrap();
    let original = discover(&image, &game.description);
    let known_value = game.known.fields.iter().find(|(name, _)| name == FIELD).unwrap().1;
    assert_eq!(original.fields[FIELD], Ok(known_value));

    let mut altered = game.file_bytes.clone();
    let field = game.description.fields.iter().find(|field| field.name == FIELD).unwrap();
    let mut shapes = graphics_layer::shape::ShapeReader::new(&image);
    for witness in &field.witnesses {
        let code = match &witness.code {
            graphics_layer::description::CodeName::Function(name) => original.functions[name].clone().unwrap(),
            graphics_layer::description::CodeName::Method { interface, method } => {
                original.interface(interface).unwrap().method(method).unwrap().clone().unwrap().code
            }
        };
        let shape = shapes.shape(code).unwrap();
        let instruction = &shape.instructions[witness.instruction_index];
        let start = image.buffer_offset_of(instruction.rva).unwrap();
        let bytes = &mut altered[start..start + usize::from(instruction.byte_count)];
        let old = (known_value as u32).to_le_bytes();
        let position = bytes
            .windows(old.len())
            .position(|window| window == old)
            .expect("the value inside the instruction");
        bytes[position..position + old.len()].copy_from_slice(&((known_value + SHIFT) as u32).to_le_bytes());
    }
    let discovery = discover_in(&altered, Layout::File, &game.description);
    assert_eq!(discovery.fields[FIELD], Ok(known_value + SHIFT));
    assert_eq!(method_score(&discovery, &game.known).wrong, 0);
    assert_eq!(function_score(&discovery, &game.known).wrong, 0);
}

/// A seam at a function's entry needs the function's length. Every located function that is
/// to get one must have a certain length, the stubs the unwinder does not list included.
#[test]
#[ignore = "needs the game exe"]
fn every_located_direct_function_has_a_certain_length() {
    let game = real_game();
    let image = Image::parse(&game.file_bytes, Layout::File, None).unwrap();
    let discovery = discover(&image, &game.description);
    let mut located_count = 0;
    for function in graphics_layer::sga::direct_functions::DIRECT_FUNCTIONS {
        let Some(Ok(code)) = discovery.functions.get(function.name) else {
            continue;
        };
        located_count += 1;
        assert!(
            graphics_layer::shape::certain_extent_of_function(&image, *code).is_some(),
            "{} has no certain length",
            function.name
        );
    }
    assert!(located_count > 50, "only {located_count} located");
}

/// A seam that cannot be installed ends the start, so the file is asked here what the entry
/// asks of the mapped image: for every seam the layer installs a place, a function of
/// certain length, and first instructions the take-over can move. Asked of both layouts:
/// the entry meets the image as it is mapped.
#[test]
#[ignore = "needs the game exe"]
fn every_seam_the_layer_installs_has_a_place_the_take_over_accepts() {
    use graphics_layer::live::needed_of_the_game::{names_of_every_seam, places_of_every_seam};
    use graphics_layer::takeover::SeamPlace;
    let game = real_game();
    let memory_bytes = laid_out_as_in_memory(&game.file_bytes);
    for (bytes, layout) in [(&game.file_bytes, Layout::File), (&memory_bytes, Layout::Memory)] {
        let image = Image::parse(bytes, layout, None).expect("a PE image");
        let discovery = discover(&image, &game.description);
        let places = places_of_every_seam(&image, &discovery).unwrap_or_else(|error| panic!("{layout:?}: {error:?}"));
        let names: Vec<&str> = places.iter().map(|(name, _)| name.as_str()).collect();
        assert_eq!(names, names_of_every_seam());
        assert_eq!(names.len(), 56);
        // Every one is a direct function of sga: its first instructions are what is replaced.
        assert!(places.iter().all(|(_, place)| matches!(place, SeamPlace::FunctionEntry { .. })));
    }
}

/// Both kinds of context bind the same kind of program, so the two kinds' flush code must read
/// the program's pipeline at the same place. Each kind witnesses it in code of its own.
#[test]
#[ignore = "needs the game exe"]
fn both_kinds_of_context_read_a_programs_compute_pipeline_at_the_same_place() {
    let game = real_game();
    let discovery = discover_in(&game.file_bytes, Layout::File, &game.description);
    let graphics = discovery.fields["program_compute_pipeline"].clone();
    assert!(graphics.is_ok(), "{graphics:?}");
    assert_eq!(graphics, discovery.fields["async_program_compute_pipeline"]);
    for bound_program in ["bound_program", "async_bound_program"] {
        assert!(discovery.fields[bound_program].is_ok(), "{bound_program}");
    }
}

/// The compute path's places are worked out from witnessed fields for each kind of context. What
/// belongs to a program or to a table layout is shared by both kinds, so both must read it at
/// the same place, each from code of its own; and both must hold as many table banks.
#[test]
#[ignore = "needs the game exe"]
fn both_kinds_of_context_agree_on_programs_and_table_layouts() {
    use graphics_layer::reading::arguments::ArgumentPlaces;
    use graphics_layer::reading::tables::TablePlaces;
    use graphics_layer::sga::ContextKind;
    const IMAGE_BASE: usize = 0;
    let game = real_game();
    let discovery = discover_in(&game.file_bytes, Layout::File, &game.description);
    let field_of = |kind: ContextKind| {
        let fields = &discovery.fields;
        move |field: &'static str| fields.get(&kind.name_of_its_own(field))?.as_ref().ok().copied()
    };
    let argument_places = ContextKind::ALL.map(|kind| ArgumentPlaces::from_fields(field_of(kind)).unwrap());
    assert_eq!(argument_places[0].places_in_a_program(), argument_places[1].places_in_a_program());
    let table_places = ContextKind::ALL.map(|kind| TablePlaces::from_fields(IMAGE_BASE, field_of(kind)).unwrap());
    assert_eq!(
        table_places[0].places_outside_a_context(),
        table_places[1].places_outside_a_context()
    );
}

/// The functions of the upscaler's library whose slots the layer stands in
/// (`live/upscaling.rs`), as the game's import table names them.
const UPSCALER_IMPORTS: [&str; 2] = ["ffxCreateContext", "ffxDispatch"];

#[test]
#[ignore = "needs the game exe"]
fn the_game_imports_the_upscaler_by_name_and_goes_through_its_slots() {
    let game = real_game();
    let memory_bytes = laid_out_as_in_memory(&game.file_bytes);
    let from_file = Image::parse(&game.file_bytes, Layout::File, None).expect("a PE image");
    let from_memory = Image::parse(&memory_bytes, Layout::Memory, None).expect("a PE image");
    for name in UPSCALER_IMPORTS {
        let slot = from_file.import_slot(name).expect("imported by name from one module");
        assert_eq!(from_memory.import_slot(name), Some(slot));
        assert!(!from_file.is_code(slot));
        assert!(goes_through_the_slot(&from_file, slot), "no code goes through the slot of {name}");
    }
}

/// Whether code jumps `jmp [rip + distance]` or calls `call [rip + distance]` with a distance
/// that ends at `slot`.
fn goes_through_the_slot(image: &Image, slot: graphics_layer::image::Rva) -> bool {
    const THROUGH_A_SLOT: [[u8; 2]; 2] = [[0xff, 0x25], [0xff, 0x15]];
    const INSTRUCTION_BYTE_COUNT: usize = 6;
    let through_the_slot: usize = image
        .sections()
        .iter()
        .filter(|section| section.executable)
        .map(|section| {
            section
                .bytes
                .windows(INSTRUCTION_BYTE_COUNT)
                .enumerate()
                .filter(|(offset, bytes)| {
                    let distance = i32::from_le_bytes([bytes[2], bytes[3], bytes[4], bytes[5]]);
                    let next = i64::from(section.start) + *offset as i64 + INSTRUCTION_BYTE_COUNT as i64;
                    THROUGH_A_SLOT.contains(&[bytes[0], bytes[1]]) && next + i64::from(distance) == i64::from(slot)
                })
                .count()
        })
        .sum();
    through_the_slot >= 1
}
