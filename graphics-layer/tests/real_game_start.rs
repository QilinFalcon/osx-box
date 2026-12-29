//! What the layer reads of the game when it starts, asked of the real file without a running
//! game: every field and function the start, the parts and the routes of the seams ask
//! discovery for. Ignored by default: see `common` for what it needs.
//!
//! The image is laid out as a loader maps it, in memory of the test's own, and the seams are
//! installed on words of the test's own (the take-over's table form), so the very code of
//! the start runs: `turn_on_and_route`. Nothing of the game's code runs and no library of
//! the layer is loaded; what a route keeps is never called.
//!
//! One test, in a binary of its own: what is turned on stays on for the process.

mod common;

use common::{laid_out_as_in_memory, real_game};
use graphics_layer::discovery::discover;
use graphics_layer::image::{Image, Layout};
use graphics_layer::live::answering::LocatedGame;
use graphics_layer::live::host::{HostServices, SamplersOfTheHost, ViewsOfTheHost};
use graphics_layer::live::needed_of_the_game::{GRAPHICS_LAYER_OF_THE_START, names_of_every_seam, places_of_the_start_stand};
use graphics_layer::live::routing::turn_on_and_route;
use graphics_layer::pass::bound::PipelineObject;
use graphics_layer::pass::host::{ListObject, PassHost};
use graphics_layer::pipelines::PipelineOfTheLayer;
use graphics_layer::platform::place_in_a_list::PlaceInAList;
use graphics_layer::takeover::memory::{MemoryError, ProcessMemory};
use graphics_layer::takeover::{CallCounting, SeamPlace, Takeover};
use graphics_layer::translation::view_entries::BitsOfTheStrideWord;
use graphics_layer_metal::native_library::Work;
use std::sync::Arc;

/// Memory for gates nothing ever runs, and words that need no change of protection.
struct MemoryOfTheTest;

impl ProcessMemory for MemoryOfTheTest {
    fn allocate_near(&self, _address: usize, byte_count: usize) -> Option<usize> {
        // In words, so that the cells of the gates are aligned; never given back, as the trait says.
        Some(Box::leak(vec![0u64; byte_count.div_ceil(8)].into_boxed_slice()).as_mut_ptr() as usize)
    }

    unsafe fn write_protected(&self, _address: usize, _byte_count: usize, write: &mut dyn FnMut()) -> Result<(), MemoryError> {
        write();
        Ok(())
    }
}

/// What a word of the test's holds where the game has a function: a route keeps it as a
/// function, which must be one, and nothing calls it.
extern "C" fn stands_for_the_games_function() {
    unreachable!("no route calls the game's function when it is routed");
}

/// The lists of a game that records nothing: no call of the game arrives here.
struct NoLists;

impl PlaceInAList for NoLists {
    fn put(&self, _list: ListObject, _work: Work) {
        unreachable!("nothing is recorded: no code of the game runs");
    }
}

/// The translation of a host that has translated nothing.
#[derive(Debug)]
struct NoPipelines;

impl PassHost for NoPipelines {
    fn pipeline_of_the_layer(&self, _pipeline: PipelineObject) -> Option<Arc<PipelineOfTheLayer>> {
        None
    }
}

/// A host that says what a route asks at the start and is never asked more.
fn host() -> HostServices {
    HostServices {
        pass_host: Some(&NoPipelines),
        samplers: Some(SamplersOfTheHost {
            programs_read_samplers: || None,
            sampler_of_the_ground: 0,
            least_anisotropy: 1,
        }),
        views: Some(ViewsOfTheHost {
            programs_read_views: || None,
            programs_read_memory: || None,
            bits_of_the_stride_word: || BitsOfTheStrideWord {
                whole_numbers: 0,
                with_a_sign: 0,
            },
        }),
        ..HostServices::default()
    }
}

#[test]
#[ignore = "needs the game exe"]
fn the_start_finds_in_the_game_every_place_and_function_it_reads() {
    let game = real_game();
    let memory_bytes = laid_out_as_in_memory(&game.file_bytes);
    let base = memory_bytes.as_ptr() as usize;
    let image = Image::parse(&memory_bytes, Layout::Memory, None).expect("a PE image");
    let discovery = discover(&image, &game.description);

    let located_game = LocatedGame {
        base,
        discovery: &discovery,
    };
    assert_eq!(places_of_the_start_stand(&located_game), Ok(()));

    // A seam on a word of the test's own for every name: a route keeps the word's value as
    // the game's own function and never calls it here.
    let names = names_of_every_seam();
    let words: &'static mut [u64] =
        Box::leak(vec![stands_for_the_games_function as *const () as usize as u64; names.len()].into_boxed_slice());
    let mut takeover = Takeover::new(MemoryOfTheTest, base, names.len(), CallCounting::NotCounted).expect("memory of the test's own");
    for (name, word) in names.iter().zip(words.iter_mut()) {
        let place = SeamPlace::TableEntry {
            entry_address: std::ptr::from_mut(word) as usize,
        };
        // SAFETY: a word of the test's own that lives as long as the process.
        unsafe { takeover.install(name, place) }.expect("a seam on a word of the test's own");
    }
    // The entry gives the pass functions the gates' note of where a call returns to; whether
    // a thread has a word for it is the process's, not the file's.
    graphics_layer::live::places_of_passes::calls_note_where_they_return_to(|| 0);
    // SAFETY: the image is laid out at `base` as far as the file stores it, discovery read
    // it, the seams stand on the test's words, and no code of the game runs in this process.
    let routed = unsafe { turn_on_and_route(&image, base, &discovery, &takeover, &host(), &NoLists, None) };
    assert_eq!(routed, Ok(()));
    // The two seams of the start are led on by the start itself, from nothing of the file.
    for seam in takeover.seams().iter().filter(|seam| !GRAPHICS_LAYER_OF_THE_START.contains(&seam.name())) {
        assert!(!seam.is_routed_to_original(), "{} still leads to the game", seam.name());
    }
}
