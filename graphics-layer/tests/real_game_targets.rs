//! The reading of render targets against the real game: the places are found in its code, and
//! what the game's own functions set is what the reader reads. Ignored by default: see
//! `common` for what they need.
//!
//! Nothing here was compared in the running game. The second test runs the two functions of
//! the game that set targets, from a copy of the image, on a context and views of the test.

mod common;

use common::real_game;
use graphics_layer::discovery::{Discovery, discover};
use graphics_layer::image::{Image, Layout};
use graphics_layer::render::pass_boundary::TARGET_FUNCTIONS;
use graphics_layer::render::targets::TargetPlaces;
use std::collections::BTreeSet;

fn value_of(discovery: &Discovery) -> impl Fn(&'static str) -> Option<i64> + '_ {
    |name| discovery.fields.get(name)?.as_ref().ok().copied()
}

#[test]
#[ignore = "needs the game exe"]
fn the_places_of_targets_and_the_functions_that_set_them_are_found_in_the_game() {
    let game = real_game();
    let image = Image::parse(&game.file_bytes, Layout::File, None).unwrap();
    let discovery = discover(&image, &game.description);
    let places = TargetPlaces::from_fields(value_of(&discovery));
    assert!(places.is_ok(), "{places:?}");
    let mut found = BTreeSet::new();
    for name in TARGET_FUNCTIONS {
        let place = discovery.functions.get(name).cloned();
        let Some(Ok(place)) = place else {
            panic!("{name} was not located: {place:?}");
        };
        assert!(!discovery.is_look_alike(name), "{name} is one of several alike");
        assert!(found.insert(place), "{name} is where another function is");
    }
}

#[test]
#[ignore = "needs the game exe"]
fn the_places_of_the_prepared_states_are_found_in_the_game() {
    let game = real_game();
    let image = Image::parse(&game.file_bytes, Layout::File, None).unwrap();
    let discovery = discover(&image, &game.description);
    let places = graphics_layer::render::prepared_states::PreparedStatePlaces::from_fields(value_of(&discovery), 0);
    assert!(places.is_ok(), "{places:?}");
}

/// Runs the game's own code. Only an x86-64 test process can do that (on this Mac: under
/// Rosetta, `--target x86_64-apple-darwin`).
#[cfg(all(target_arch = "x86_64", target_os = "macos"))]
mod set_by_the_games_own_code {
    use super::*;
    use common::laid_out_as_in_memory;
    use common::runnable_image::RunnableImage;
    use graphics_layer::pass::bound::{
        BoundDepthTarget, BoundTarget, BoundTargets, PartRange, ReadOnlyPlanes, ResourceObject, ViewObject, ViewOfTheHost,
    };
    use graphics_layer::render::targets::bound_targets;

    type SetColoursFunction = unsafe extern "win64" fn(context: usize, count: u32, views: *const usize, also_the_viewport: u8);
    type SetDepthFunction = unsafe extern "win64" fn(context: usize, view: usize, also_the_viewport: u8, read_by_shaders: u8);

    const WORD_BYTE_COUNT: usize = std::mem::size_of::<u64>();
    /// The game's functions also write what follows from the targets (their size, their
    /// formats) near the places read here. A context of twice the furthest place read has
    /// room for all of it.
    const CONTEXT_ROOM_FACTOR: usize = 2;
    /// Room for a view or a resource: the functions read a few fields at their start.
    const OBJECT_BYTE_COUNT: usize = 0x100;
    const WHOLE: [u16; 3] = [0xffff; 3];
    const ONE_LEVEL_OF_ONE_LAYER: [u16; 3] = [2 << 5 | 1, 1 << 5 | 1, 0x4000];

    /// Zeroed memory of the test that stands in for an object of the game.
    struct GameObject(Box<[u64]>);

    impl GameObject {
        fn zeroed(byte_count: usize) -> Self {
            Self(vec![0; byte_count.div_ceil(WORD_BYTE_COUNT)].into_boxed_slice())
        }

        fn address(&self) -> usize {
            self.0.as_ptr() as usize
        }

        fn byte_count(&self) -> usize {
            self.0.len() * WORD_BYTE_COUNT
        }

        fn write<Value: Copy>(&mut self, offset: usize, value: Value) {
            assert!(offset + std::mem::size_of::<Value>() <= self.byte_count());
            // SAFETY: inside the object, as just checked.
            unsafe { ((self.0.as_mut_ptr() as *mut u8).add(offset) as *mut Value).write_unaligned(value) }
        }

        fn read<Value: Copy>(&self, offset: usize) -> Value {
            assert!(offset + std::mem::size_of::<Value>() <= self.byte_count());
            // SAFETY: inside the object, as just checked.
            unsafe { ((self.0.as_ptr() as *const u8).add(offset) as *const Value).read_unaligned() }
        }
    }

    /// The game with its code ready to run, what discovery found in it, and a context of the test.
    struct Game {
        runnable: RunnableImage,
        discovery: Discovery,
        places: TargetPlaces,
        context: GameObject,
        /// The resource every view of the test names: the functions read its size.
        resource: GameObject,
    }

    impl Game {
        fn new() -> Self {
            let game = real_game();
            let memory_bytes = laid_out_as_in_memory(&game.file_bytes);
            let image = Image::parse(&memory_bytes, Layout::Memory, None).unwrap();
            let discovery = discover(&image, &game.description);
            let furthest_place = [
                "colour_views",
                "target_colour_view_count",
                "depth_view",
                "depth_read_by_shaders",
                "flush_draw_changed",
            ]
            .into_iter()
            .map(|name| place(&discovery, name))
            .max()
            .unwrap();
            Self {
                runnable: RunnableImage::new(&memory_bytes, image.loaded_byte_count()),
                places: TargetPlaces::from_fields(value_of(&discovery)).unwrap(),
                context: GameObject::zeroed(furthest_place * CONTEXT_ROOM_FACTOR),
                resource: GameObject::zeroed(OBJECT_BYTE_COUNT),
                discovery,
            }
        }

        fn code_address(&self, name: &str) -> usize {
            self.runnable.base + *self.discovery.functions[name].as_ref().expect("located") as usize
        }

        fn view(&self, parts: [u16; 3], flags: u8) -> GameObject {
            let mut view = GameObject::zeroed(OBJECT_BYTE_COUNT);
            view.write(place(&self.discovery, "target_view_resource"), self.resource.address());
            view.write(place(&self.discovery, "target_view_parts"), parts);
            view.write(place(&self.discovery, "target_view_flags"), flags);
            view
        }

        fn target(&self, view: &GameObject, parts: [u16; 3]) -> BoundTarget {
            BoundTarget {
                view: ViewObject(view.address()),
                // The test's views are zeroed where the game keeps this word.
                of_the_host: ViewOfTheHost(0),
                resource: ResourceObject(self.resource.address()),
                parts: PartRange(parts),
            }
        }

        fn flag(&self, name: &str) -> u8 {
            place(&self.discovery, name) as u8
        }

        fn set_colours(&mut self, views: &[Option<&GameObject>]) {
            let addresses: Vec<usize> = views.iter().map(|view| view.map_or(0, GameObject::address)).collect();
            // SAFETY: located by discovery in this image. The function reads the views given and
            // their resource, and writes the context near its targets; all are the test's.
            unsafe {
                let set: SetColoursFunction = std::mem::transmute(self.code_address("targets_set_colours"));
                set(self.context.address(), addresses.len() as u32, addresses.as_ptr(), 1);
            }
        }

        fn set_depth(&mut self, view: Option<&GameObject>, read_by_shaders: bool) {
            // SAFETY: as `set_colours`.
            unsafe {
                let set: SetDepthFunction = std::mem::transmute(self.code_address("targets_set_depth"));
                set(
                    self.context.address(),
                    view.map_or(0, GameObject::address),
                    1,
                    u8::from(read_by_shaders),
                );
            }
        }

        fn targets(&self) -> BoundTargets {
            // SAFETY: the test's context and views, written by the game's own functions.
            unsafe { bound_targets(&self.places, self.context.address()) }.expect("targets the game's functions set")
        }

        /// Whether the next draw's flush would bring the targets to the list; then as after
        /// that flush, with nothing noted.
        fn take_noted_as_new(&mut self) -> bool {
            let changed_place = place(&self.discovery, "flush_draw_changed");
            let bit_of_the_targets = place(&self.discovery, "draw_targets_set_bit");
            let noted = self.context.read::<u64>(changed_place) >> bit_of_the_targets & 1 != 0;
            self.context.write(changed_place, 0u64);
            noted
        }
    }

    fn place(discovery: &Discovery, name: &str) -> usize {
        let value = discovery.fields.get(name).unwrap_or_else(|| panic!("{name} is not described"));
        let value = value.as_ref().unwrap_or_else(|reason| panic!("{name} was not read: {reason:?}"));
        usize::try_from(*value).unwrap_or_else(|_| panic!("{name} is no place"))
    }

    #[test]
    #[ignore = "needs the game exe"]
    fn what_the_games_functions_set_is_what_the_reader_reads() {
        let mut game = Game::new();
        let (depth_only_read, stencil_only_read) = (
            game.flag("target_view_depth_read_only_bit"),
            game.flag("target_view_stencil_read_only_bit"),
        );
        let first = game.view(WHOLE, 0);
        let second = game.view(ONE_LEVEL_OF_ONE_LAYER, 0);
        let depth = game.view(WHOLE, stencil_only_read);
        let depth_tested = game.view(WHOLE, depth_only_read | stencil_only_read);
        assert_eq!(
            game.targets(),
            BoundTargets {
                colours: vec![],
                depth: None
            }
        );

        game.set_colours(&[Some(&first), Some(&second)]);
        game.set_depth(Some(&depth), true);
        let two_colours_and_depth = BoundTargets {
            colours: vec![Some(game.target(&first, WHOLE)), Some(game.target(&second, ONE_LEVEL_OF_ONE_LAYER))],
            depth: Some(BoundDepthTarget {
                target: game.target(&depth, WHOLE),
                read_only: ReadOnlyPlanes {
                    depth: false,
                    stencil: true,
                },
                read_by_shaders: true,
            }),
        };
        assert_eq!(game.targets(), two_colours_and_depth);
        assert!(game.take_noted_as_new(), "new targets are noted for the next draw");

        // The same targets again: the functions compare first and note nothing.
        game.set_colours(&[Some(&first), Some(&second)]);
        game.set_depth(Some(&depth), true);
        assert_eq!(game.targets(), two_colours_and_depth);
        assert!(!game.take_noted_as_new(), "the targets bound already are not noted again");

        // The same depth view, no longer read by shaders: the byte alone is a change.
        game.set_depth(Some(&depth), false);
        assert!(!game.targets().depth.unwrap().read_by_shaders);
        assert!(game.take_noted_as_new());

        // Another view of depth; its flags say both planes are only read.
        game.set_depth(Some(&depth_tested), false);
        assert_eq!(
            game.targets().depth.unwrap(),
            BoundDepthTarget {
                target: game.target(&depth_tested, WHOLE),
                read_only: ReadOnlyPlanes {
                    depth: true,
                    stencil: true
                },
                read_by_shaders: false,
            }
        );
        assert!(game.take_noted_as_new());

        // Empty slots at the end are left out of the count; one before the last view stays.
        game.set_colours(&[Some(&second), None, Some(&first), None]);
        assert_eq!(
            game.targets().colours,
            [
                Some(game.target(&second, ONE_LEVEL_OF_ONE_LAYER)),
                None,
                Some(game.target(&first, WHOLE))
            ]
        );
        assert!(game.take_noted_as_new());

        // A depth target alone, then nothing at all.
        game.set_colours(&[]);
        assert_eq!(game.targets().colours, []);
        assert!(game.targets().depth.is_some());
        assert!(game.take_noted_as_new());
        game.set_depth(None, false);
        assert_eq!(
            game.targets(),
            BoundTargets {
                colours: vec![],
                depth: None
            }
        );
        assert!(game.take_noted_as_new());
    }
}
