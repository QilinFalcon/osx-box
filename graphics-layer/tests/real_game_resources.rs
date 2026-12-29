//! The places this module reads at, taken from the user's own executable. Ignored by default:
//!   GRAPHICS_LAYER_GAME_EXE=<exe> GRAPHICS_LAYER_ANSWER_KEY=<layer/sga_abi.h> cargo test --release -- --ignored
//!
//! The rules stand in `authoring::structure::SGA`; the test makes a description from them and a few
//! rules of its own that only cross-check.
//!
//! What the test shows: in the one build there is, every rule reads a value, rules that read one
//! field in different code agree, and the places fit those the layer already reads for other
//! purposes. It does not show that a value is the right one for its name; only a comparison in
//! the running game can.
use graphics_layer::authoring::structure::{CodeOfKind, ReachedFunctionRule, SGA, Scope, Structure, WitnessedFieldRule};
use graphics_layer::authoring::{answer_key, describe};
use graphics_layer::description::WitnessOperand::{self, Immediate, MemoryDisplacement};
use graphics_layer::discovery::{Discovery, discover};
use graphics_layer::image::{Image, Layout};
use graphics_layer::resources::buffer::BufferPlaces;
use graphics_layer::resources::copy::CopyPlaces;
use graphics_layer::resources::resource::ResourcePlaces;
use graphics_layer::resources::texture::{SampleCountPlaces, TexturePlaces};
use graphics_layer::resources::texture_memory::TextureMemoryPlaces;
use graphics_layer::resources::texture_origin::TextureOriginPlaces;
use graphics_layer::resources::tracking::{RecordingPlaces, TrackingPlaces};
use graphics_layer::resources::view::{TargetViewFormatPlace, ViewPlaces};
use graphics_layer::sga::ContextKind::Graphics;

const TEXTURE_MAKE: CodeOfKind = CodeOfKind::Function("texture_make");
const RECORD_MAKE: CodeOfKind = CodeOfKind::Function("tracking_record_make");
const COPY_BODY: CodeOfKind = CodeOfKind::Function("copy_body");

/// All of this code exists once, for both kinds of context (the two methods have a copy per
/// kind; the graphics one is read).
const fn witnessed(name: &'static str, code: CodeOfKind, instruction_index: usize, operand: WitnessOperand) -> WitnessedFieldRule {
    WitnessedFieldRule {
        name,
        code,
        instruction_index,
        operand,
        scope: Scope::Only(Graphics),
    }
}

/// Only for this test: the format of a texture as the copy reads it, counted from the
/// resource. It must be the format of the description, counted from the description.
const FORMAT_FROM_THE_RESOURCE: WitnessedFieldRule = witnessed("texture_format_from_the_resource", COPY_BODY, 49, MemoryDisplacement);

/// Only for this test: the function the copy asks for the address the CPU finds a resource's
/// bytes at, and what that function reads of a buffer. It adds the start of a part to the
/// buffer's address word, which is the evidence `buffer::BufferFacts::whole` rests on.
const CPU_ADDRESS: CodeOfKind = CodeOfKind::Function("resource_cpu_address");
const CPU_ADDRESS_REACHED: ReachedFunctionRule = ReachedFunctionRule {
    name: "resource_cpu_address",
    from: COPY_BODY,
    outside_target_index: 8,
    scope: Scope::Only(Graphics),
};
const CPU_ADDRESS_OF_A_BUFFER: &[WitnessedFieldRule] = &[
    witnessed("cpu_address_buffer_flags", CPU_ADDRESS, 11, MemoryDisplacement),
    witnessed("cpu_address_buffer_address", CPU_ADDRESS, 21, MemoryDisplacement),
    witnessed("cpu_address_buffer_part_start", CPU_ADDRESS, 29, MemoryDisplacement),
    witnessed("cpu_address_buffer_part_flags", CPU_ADDRESS, 31, Immediate),
];

/// What the function that makes a tracking record reads and writes, and the function that
/// makes a texture hands it. Only for this test: it is the evidence for what a part of a record
/// is (`tracking`): one per mip of every layer, the planes together.
const RECORD_MAKE_READS: &[WitnessedFieldRule] = &[
    witnessed("record_make_volume_kind_place", TEXTURE_MAKE, 37, MemoryDisplacement),
    witnessed("record_make_volume_kind", TEXTURE_MAKE, 37, Immediate),
    witnessed("record_make_layer_count", TEXTURE_MAKE, 38, MemoryDisplacement),
    witnessed("record_make_mip_count", TEXTURE_MAKE, 39, MemoryDisplacement),
    witnessed("record_make_tracking_number", RECORD_MAKE, 38, MemoryDisplacement),
    witnessed("record_make_states", RECORD_MAKE, 45, MemoryDisplacement),
    witnessed("record_make_part_count", RECORD_MAKE, 58, MemoryDisplacement),
];

fn variable(name: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| panic!("set {name} to run this test"))
}

fn discovery_with_the_rules_of_authoring() -> Discovery {
    let file_bytes = std::fs::read(variable("GRAPHICS_LAYER_GAME_EXE")).expect("the game exe");
    let key_text = answer_key::read(&variable("GRAPHICS_LAYER_ANSWER_KEY")).expect("the answer key");
    let known = answer_key::parse(&key_text).expect("answer key");
    let reached = [SGA.reached_function_rules, &[CPU_ADDRESS_REACHED]].concat();
    let only_for_this_test = [&[FORMAT_FROM_THE_RESOURCE], CPU_ADDRESS_OF_A_BUFFER, RECORD_MAKE_READS].concat();
    let witnessed = [SGA.witnessed_field_rules, &only_for_this_test].concat();
    let structure = Structure {
        reached_function_rules: reached.leak(),
        witnessed_field_rules: witnessed.leak(),
        ..SGA
    };
    let image = Image::parse(&file_bytes, Layout::File, None).expect("a PE image");
    let description = describe(&image, &known, &structure).expect("a description");
    discover(&image, &description)
}

fn field(discovery: &Discovery, name: &str) -> i64 {
    *discovery
        .fields
        .get(name)
        .unwrap_or_else(|| panic!("{name} is not described"))
        .as_ref()
        .unwrap_or_else(|reason| panic!("{name} was not read: {reason:?}"))
}

#[test]
#[ignore = "needs the game exe"]
fn every_place_of_the_readers_is_read_from_the_game() {
    let discovery = discovery_with_the_rules_of_authoring();
    let value_of = |name: &'static str| discovery.fields.get(name)?.as_ref().ok().copied();
    assert!(ResourcePlaces::from_fields(value_of).is_ok());
    assert!(BufferPlaces::from_fields(value_of).is_ok());
    assert!(TexturePlaces::from_fields(value_of).is_ok());
    assert!(SampleCountPlaces::from_fields(value_of).is_ok());
    assert!(TextureMemoryPlaces::from_fields(value_of).is_ok());
    assert!(TextureOriginPlaces::from_fields(value_of).is_ok());
    assert!(graphics_layer::resources::texture_sharing::SharersPlaces::from_fields(value_of).is_ok());
    assert!(ViewPlaces::of_target_views(value_of).is_ok());
    assert!(TargetViewFormatPlace::from_fields(value_of).is_ok());
    assert!(ViewPlaces::of_read_views(value_of).is_ok());
    assert!(RecordingPlaces::from_fields(value_of).is_ok());
    assert!(CopyPlaces::from_fields(value_of).is_ok());
    assert!(TrackingPlaces::from_fields(value_of).is_ok());
}

#[test]
#[ignore = "needs the game exe"]
fn places_read_in_different_code_fit_each_other() {
    let discovery = discovery_with_the_rules_of_authoring();
    let of = |name| field(&discovery, name);
    // The copy and the dispatch of counts in a record look at the same word and object.
    assert_eq!(of("resource_kind_word"), of("counts_buffer_flags"));
    assert_eq!(of("resource_object_of_the_host"), of("counts_buffer_object"));
    assert_eq!(
        of("texture_description") + of("texture_description_format"),
        of("texture_format_from_the_resource")
    );
    // The fields of a description are apart, and the texture kind bits are among the kind bits.
    let in_description = [
        "texture_description_width",
        "texture_description_height",
        "texture_description_depth_or_layer_count",
        "texture_description_kind",
        "texture_description_format",
        "texture_description_sample_mode",
        "texture_description_mip_count",
    ];
    let mut places: Vec<i64> = in_description.iter().map(|name| of(name)).collect();
    places.sort_unstable();
    places.dedup();
    assert_eq!(places.len(), in_description.len());
    assert_eq!(
        of("resource_kind_bits_of_a_texture") & !of("resource_kind_bits"),
        0,
        "a texture's kind bits are kind bits"
    );
    assert_ne!(of("target_view_parts"), of("read_view_parts"));
    // The function that gives the CPU's address of a buffer adds the start of a part to the
    // word this module reads as the buffer's address, under the flags the dispatch tests.
    assert_eq!(of("cpu_address_buffer_address"), of("buffer_address"));
    assert_eq!(of("cpu_address_buffer_flags"), of("counts_buffer_flags"));
    assert_eq!(of("cpu_address_buffer_part_flags"), of("counts_buffer_part_flags"));
    assert_eq!(of("cpu_address_buffer_part_start"), of("counts_buffer_part_start"));
    // The function that makes a tracking record is given the mips times the layers of the
    // texture, one layer for a volume, and writes that count and the states where this module
    // reads them.
    assert_eq!(of("record_make_volume_kind_place"), of("texture_description_kind"));
    assert_eq!(of("record_make_volume_kind"), of("texture_kind_of_a_volume"));
    assert_eq!(of("record_make_layer_count"), of("texture_description_depth_or_layer_count"));
    assert_eq!(of("record_make_mip_count"), of("texture_description_mip_count"));
    assert_eq!(of("record_make_tracking_number"), of("resource_tracking_number"));
    assert_eq!(of("record_make_states"), of("tracking_record_states"));
    assert_eq!(of("record_make_part_count"), of("tracking_record_part_count"));
    // The memory kind is in the word that holds the kind bits, apart from them.
    assert_eq!(of("resource_memory_kind_word"), of("resource_kind_word"));
    assert_eq!(of("resource_memory_kind_bits_in_their_place") & of("resource_kind_bits"), 0);
}
