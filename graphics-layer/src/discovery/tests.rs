use super::*;
use crate::authoring::structure::Structure;
use crate::authoring::{KnownBuild, KnownInterface, KnownMethod, describe};
use crate::image::Layout;
use crate::image::test_image::{BuiltImage, PREFERRED_BASE, TestImageBuilder};

const FUNCTION_SPACING: u32 = 16;
const INTERFACE_NAME: &str = "graphics";
const FIELD_VALUE: u32 = 0x12780;

/// A small game: functions of at most sixteen bytes each, and one table of pointers to some of them.
#[derive(Clone, Default)]
struct SyntheticGame {
    functions: Vec<Vec<u8>>,
    /// Indices into `functions`; `None` is a word that is not a pointer.
    table: Vec<Option<usize>>,
}

/// `mov eax, value; ret`
fn returns(value: u8) -> Vec<u8> {
    vec![0xb8, value, 0, 0, 0, 0xc3]
}

/// `mov eax, [rcx + displacement]; ret`
fn reads_field(displacement: u32) -> Vec<u8> {
    let mut code = vec![0x8b, 0x81];
    code.extend(displacement.to_le_bytes());
    code.push(0xc3);
    code
}

impl SyntheticGame {
    fn add(&mut self, code: Vec<u8>) -> usize {
        self.functions.push(code);
        self.functions.len() - 1
    }

    /// `call <function>; ...; ret`, one call per callee
    fn add_caller_of_all(&mut self, callees: &[usize]) -> usize {
        const CALL_BYTE_COUNT: i64 = 5;
        let own_start = self.functions.len() as i64 * i64::from(FUNCTION_SPACING);
        let mut code = Vec::new();
        for (call_index, callee) in callees.iter().enumerate() {
            let after_the_call = own_start + (call_index as i64 + 1) * CALL_BYTE_COUNT;
            let distance = *callee as i64 * i64::from(FUNCTION_SPACING) - after_the_call;
            code.push(0xe8);
            code.extend((distance as i32).to_le_bytes());
        }
        code.push(0xc3);
        self.add(code)
    }

    fn add_caller_of(&mut self, callee: usize) -> usize {
        self.add_caller_of_all(&[callee])
    }

    fn build(&self) -> BuiltImage {
        let mut code = Vec::new();
        let mut builder = TestImageBuilder::new();
        for (index, function) in self.functions.iter().enumerate() {
            let start = index as u32 * FUNCTION_SPACING;
            builder = builder.function_chunk(start, start + function.len() as u32);
            code.extend(function);
            code.resize((index + 1) * FUNCTION_SPACING as usize, 0xcc);
        }
        let code_start = builder.code_start();
        let word =
            |entry: &Option<usize>| entry.map_or(0, |index| PREFERRED_BASE + u64::from(code_start + index as u32 * FUNCTION_SPACING));
        let table: Vec<u8> = self.table.iter().flat_map(|entry| word(entry).to_le_bytes()).collect();
        builder.code(&code).read_only_data(&table).build()
    }
}

fn rva_of(built: &BuiltImage, function: usize) -> Rva {
    built.code_start + function as u32 * FUNCTION_SPACING
}

/// Eight methods; the fourth calls `helper`, the fifth reads a field. `helper` is a direct function.
struct Original {
    game: SyntheticGame,
    methods: Vec<usize>,
    helper: usize,
    description: Description,
}

fn original() -> Original {
    let mut game = SyntheticGame::default();
    let helper = game.add(returns(0x7f));
    let mut methods: Vec<usize> = (0..3).map(|value| game.add(returns(value))).collect();
    methods.push(game.add_caller_of(helper));
    methods.push(game.add(reads_field(FIELD_VALUE)));
    methods.extend((5..8).map(|value| game.add(returns(value))));
    game.table = methods.iter().copied().map(Some).collect();

    let built = game.build();
    let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
    let known_methods = methods.iter().enumerate().map(|(index, function)| KnownMethod {
        name: format!("method_{index}"),
        code: rva_of(&built, *function),
    });
    let known = KnownBuild {
        interfaces: vec![KnownInterface {
            name: INTERFACE_NAME.into(),
            methods: known_methods.collect(),
        }],
        functions: vec![("helper".into(), rva_of(&built, helper))],
        fields: vec![("field".into(), i64::from(FIELD_VALUE))],
    };
    let description = describe(&image, &known, &Structure::NONE).unwrap();
    Original {
        game,
        methods,
        helper,
        description,
    }
}

fn discover_in(game: &SyntheticGame, description: &Description) -> (Discovery, BuiltImage) {
    let built = game.build();
    let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
    (discover(&image, description), built)
}

fn method_code(discovery: &Discovery, index: usize) -> Located<Rva> {
    discovery
        .interface(INTERFACE_NAME)
        .unwrap()
        .method(&format!("method_{index}"))
        .unwrap()
        .clone()
        .map(|location| location.code)
}

#[test]
fn the_build_the_description_was_made_from_is_found_whole() {
    let original = original();
    let (discovery, built) = discover_in(&original.game, &original.description);
    for (index, function) in original.methods.iter().enumerate() {
        assert_eq!(method_code(&discovery, index), Ok(rva_of(&built, *function)));
    }
    let third = discovery
        .interface(INTERFACE_NAME)
        .unwrap()
        .method("method_2")
        .unwrap()
        .clone()
        .unwrap();
    assert_eq!(third.table_entry, built.read_only_data_start + 16);
    assert_eq!(discovery.functions["helper"], Ok(rva_of(&built, original.helper)));
    assert_eq!(discovery.fields["field"], Ok(i64::from(FIELD_VALUE)));
}

#[test]
fn everything_is_found_again_after_all_code_has_moved() {
    let original = original();
    let mut moved = original.game.clone();
    moved.functions.insert(0, returns(0x60));
    moved.table = original.methods.iter().map(|function| Some(function + 1)).collect();
    // The call inside the fourth method is relative, so it still reaches the helper.
    let (discovery, built) = discover_in(&moved, &original.description);
    for (index, function) in original.methods.iter().enumerate() {
        assert_eq!(method_code(&discovery, index), Ok(rva_of(&built, function + 1)));
    }
    assert_eq!(discovery.functions["helper"], Ok(rva_of(&built, original.helper + 1)));
}

#[test]
fn a_method_added_in_the_middle_moves_the_later_ones() {
    let original = original();
    let mut grown = original.game.clone();
    let added = grown.add(returns(0x61));
    grown.table.insert(2, Some(added));
    let (discovery, built) = discover_in(&grown, &original.description);
    let location = discovery
        .interface(INTERFACE_NAME)
        .unwrap()
        .method("method_2")
        .unwrap()
        .clone()
        .unwrap();
    assert_eq!(location.code, rva_of(&built, original.methods[2]));
    assert_eq!(location.table_entry, built.read_only_data_start + 3 * 8);
    assert!(
        discovery
            .interface(INTERFACE_NAME)
            .unwrap()
            .methods
            .iter()
            .all(|method| method.location.is_ok())
    );
}

#[test]
fn a_method_with_other_code_is_left_alone_and_its_neighbours_are_kept() {
    let original = original();
    let mut changed = original.game.clone();
    changed.functions[original.methods[6]] = returns(0x62);
    let (discovery, _) = discover_in(&changed, &original.description);
    assert_eq!(method_code(&discovery, 6), Err(NotLocated::CodeDiffers));
    assert!(method_code(&discovery, 5).is_ok());
    assert!(method_code(&discovery, 7).is_err(), "the last method has no aligned neighbour left");
    assert_eq!(method_code(&discovery, 7), Err(NotLocated::NoAlignedNeighbour));
}

#[test]
fn two_tables_that_fit_equally_well_are_both_refused() {
    let original = original();
    let mut doubled = original.game.clone();
    doubled.table.push(None);
    doubled.table.extend(original.methods.iter().copied().map(Some));
    let (discovery, _) = discover_in(&doubled, &original.description);
    assert_eq!(method_code(&discovery, 0), Err(NotLocated::InterfaceNotLocated));
}

#[test]
fn a_table_with_too_few_of_the_methods_is_refused() {
    let original = original();
    let mut other = original.game.clone();
    for function in &original.methods[..4] {
        other.functions[*function] = vec![0x31, 0xc0, 0xc3];
    }
    let (discovery, _) = discover_in(&other, &original.description);
    assert!(
        discovery
            .interface(INTERFACE_NAME)
            .unwrap()
            .methods
            .iter()
            .all(|method| method.location == Err(NotLocated::InterfaceNotLocated))
    );
}

#[test]
fn of_two_functions_with_one_shape_the_one_the_described_caller_calls_is_taken() {
    let original = original();
    let mut with_twin = original.game.clone();
    with_twin.add(returns(0x7f));
    let (discovery, built) = discover_in(&with_twin, &original.description);
    assert_eq!(discovery.functions["helper"], Ok(rva_of(&built, original.helper)));
}

#[test]
fn of_two_functions_with_one_shape_and_no_caller_to_tell_them_apart_none_is_taken() {
    let original = original();
    let mut description = original.description.clone();
    description.call_edges.clear();
    let mut with_twin = original.game.clone();
    with_twin.add(returns(0x7f));
    let (discovery, _) = discover_in(&with_twin, &description);
    assert_eq!(discovery.functions["helper"], Err(NotLocated::Ambiguous { candidate_count: 2 }));
}

fn with_described_twin_of_helper(description: &Description) -> Description {
    let mut description = description.clone();
    description.call_edges.clear();
    let helper = description.functions.iter().find(|function| function.name == "helper").unwrap();
    let twin = crate::description::FunctionDescription {
        name: "helper_twin".into(),
        ..helper.clone()
    };
    description.functions.push(twin);
    description
}

#[test]
fn two_described_functions_with_one_code_take_the_two_places_that_fit() {
    let original = original();
    let description = with_described_twin_of_helper(&original.description);
    let mut with_twin = original.game.clone();
    let twin = with_twin.add(returns(0x7f));
    let (discovery, built) = discover_in(&with_twin, &description);
    let places = [discovery.functions["helper"].clone(), discovery.functions["helper_twin"].clone()];
    assert_eq!(places, [Ok(rva_of(&built, original.helper)), Ok(rva_of(&built, twin))]);
    assert!(discovery.is_look_alike("helper") && discovery.is_look_alike("helper_twin"));
}

#[test]
fn two_described_functions_with_one_code_and_three_places_that_fit_are_refused() {
    let original = original();
    let description = with_described_twin_of_helper(&original.description);
    let mut with_twins = original.game.clone();
    with_twins.add(returns(0x7f));
    with_twins.add(returns(0x7f));
    let (discovery, _) = discover_in(&with_twins, &description);
    assert_eq!(
        discovery.functions["helper_twin"],
        Err(NotLocated::Ambiguous { candidate_count: 3 })
    );
    assert!(!discovery.is_look_alike("helper"));
}

#[test]
fn a_twin_that_one_caller_calls_and_another_does_not_is_refused_for_good() {
    // Both twins have the shape of `helper`. One caller calls both, the other only the real one:
    // what the first caller offers, the second refuses, and the search must not offer it again.
    let mut game = SyntheticGame::default();
    let helper = game.add(returns(0x7f));
    let twin = game.add(returns(0x7f));
    let caller_of_both = game.add_caller_of_all(&[helper, twin]);
    let caller_of_one = game.add_caller_of(helper);
    let built = game.build();
    let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
    let known = KnownBuild {
        interfaces: Vec::new(),
        functions: vec![
            ("helper".into(), rva_of(&built, helper)),
            ("caller_of_both".into(), rva_of(&built, caller_of_both)),
            ("caller_of_one".into(), rva_of(&built, caller_of_one)),
        ],
        fields: Vec::new(),
    };
    let description = describe(&image, &known, &Structure::NONE).unwrap();
    let discovery = discover(&image, &description);
    assert_eq!(discovery.functions["helper"], Ok(rva_of(&built, helper)));
}

#[test]
fn a_function_that_is_gone_is_reported_as_such() {
    let original = original();
    let mut without = original.game.clone();
    without.functions[original.helper] = vec![0x31, 0xc0, 0xc3];
    let (discovery, _) = discover_in(&without, &original.description);
    assert_eq!(discovery.functions["helper"], Err(NotLocated::NoCandidate));
    assert_eq!(
        method_code(&discovery, 3),
        Err(NotLocated::CodeDiffers),
        "its caller's deep hash changed with it"
    );
}

#[test]
fn a_function_whose_callee_was_patched_is_still_found_through_its_located_caller() {
    // caller -> middle -> leaf -> bottom. Patching `bottom` changes the deep hash of `middle` (two
    // levels above it) but not that of `caller` (three levels above), and nobody's own shape but its own.
    let mut game = SyntheticGame::default();
    let bottom = game.add(returns(0x7e));
    let leaf = game.add_caller_of(bottom);
    let middle = game.add_caller_of(leaf);
    let mut methods: Vec<usize> = (0..4).map(|value| game.add(returns(value))).collect();
    methods.push(game.add(vec![0x90, 0x90, 0xc3]));
    game.table = methods.iter().copied().map(Some).collect();
    let caller = game.add_caller_of(middle);
    let built = game.build();
    let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
    let known_methods = methods.iter().enumerate().map(|(index, function)| KnownMethod {
        name: format!("method_{index}"),
        code: rva_of(&built, *function),
    });
    let known = KnownBuild {
        interfaces: vec![KnownInterface {
            name: INTERFACE_NAME.into(),
            methods: known_methods.collect(),
        }],
        functions: vec![("caller".into(), rva_of(&built, caller)), ("middle".into(), rva_of(&built, middle))],
        fields: Vec::new(),
    };
    let description = describe(&image, &known, &Structure::NONE).unwrap();

    let mut patched = game.clone();
    patched.functions[bottom] = vec![0x31, 0xc0, 0xc3];
    let (discovery, built) = discover_in(&patched, &description);
    assert_eq!(
        discovery.functions["caller"],
        Ok(rva_of(&built, caller)),
        "three levels above the patch: untouched"
    );
    assert_eq!(discovery.functions["middle"], Ok(rva_of(&built, middle)));
}

#[test]
fn a_moved_field_is_read_at_its_new_place() {
    let original = original();
    let mut moved = original.game.clone();
    moved.functions[original.methods[4]] = reads_field(FIELD_VALUE + 0x10);
    let (discovery, _) = discover_in(&moved, &original.description);
    assert!(method_code(&discovery, 4).is_ok());
    assert_eq!(discovery.fields["field"], Ok(i64::from(FIELD_VALUE + 0x10)));
}

#[test]
fn a_field_whose_witnesses_disagree_is_refused() {
    let mut game = SyntheticGame::default();
    let first = game.add(reads_field(FIELD_VALUE));
    let mut second_code = vec![0x90];
    second_code.extend(reads_field(FIELD_VALUE));
    let second = game.add(second_code);
    let built = game.build();
    let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
    let known = KnownBuild {
        interfaces: Vec::new(),
        functions: vec![("first".into(), rva_of(&built, first)), ("second".into(), rva_of(&built, second))],
        fields: vec![("field".into(), i64::from(FIELD_VALUE))],
    };
    let description = describe(&image, &known, &Structure::NONE).unwrap();
    assert_eq!(description.fields[0].witnesses.len(), 2);

    let mut half_moved = game.clone();
    half_moved.functions[first] = reads_field(FIELD_VALUE + 8);
    let (discovery, _) = discover_in(&half_moved, &description);
    assert_eq!(discovery.fields["field"], Err(NotLocated::WitnessesDisagree));
}

#[test]
fn a_small_field_value_gets_no_witness_and_is_not_guessed() {
    let mut game = SyntheticGame::default();
    let reader = game.add(reads_field(0x40));
    let built = game.build();
    let image = Image::parse(&built.file_bytes, Layout::File, None).unwrap();
    let known = KnownBuild {
        interfaces: Vec::new(),
        functions: vec![("reader".into(), rva_of(&built, reader))],
        fields: vec![("small".into(), 0x40)],
    };
    let description = describe(&image, &known, &Structure::NONE).unwrap();
    assert_eq!(discover(&image, &description).fields["small"], Err(NotLocated::NoWitness));
}
