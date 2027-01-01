//! The start of the layer's own side in the game's process, whole and in one order: its
//! library, its queue, the book of the game's memory, the ray structures, the streamed
//! textures, the textures the GPU writes, and then the two things the game meets: its
//! functions for the memory of ray structures are heard, and the layer's device stands
//! (`crate::platform::device`), which the game is given when it creates its device.
//!
//! Each step either stands or the start ends with its name (`NotStarted`). What of the
//! layer's own was started by then stays, reached by nobody; the caller does not start the
//! game. There is no second way to start and nothing to switch.
//!
//! Thin: every rule is in what is called, which is tested without the game.
use super::answering::LocatedGame;
use super::heap_of_views::structure_named_by;
use super::host::MemoryOfTheHost;
use super::memory_of_the_game;
use super::needed_of_the_game::{ended_structures, PlacesOfTheStartMissing, GRAPHICS_LAYER_OF_THE_START, places_of_the_start_stand};
use super::ray_inputs_of_the_book::RayInputsOfTheBook;
use super::streamed_textures_of_the_layer;
use super::target_textures_of_the_layer;
use crate::platform::device::{self, GivenToTheDevice, PipelinesOfTheHost};
use crate::platform::device_methods::BehindTheDevice;
use crate::platform::device_object::NotStanding;
use crate::platform::page_mappings::ShowPages;
use crate::platform::present::Pictures;
use crate::platform::resource_object::AllocatorOfTheGame;
use crate::platform::start::{self, Started};
use crate::rays::base_over_the_library::BaseOverTheLibrary;
use crate::rays::live::BUILDER_CALLS;
use crate::rays::memory_calls;
use crate::rays::memory_of_the_process::MemoryOfTheProcess;
use crate::rays::without_rays::WithoutRays;
use crate::resources::places::PlacesError;
use crate::takeover::Takeover;
use crate::takeover::memory::WindowsMemory;
use graphics_layer_metal::native_library::{NativeLibrary, NotOpened, Options};

/// The layer's native library, as Wine finds it on its path of libraries
/// (`metal4/build-library.sh`).
const LIBRARY: &str = "graphics_layer_metal.dll";

/// What the start needs from outside the layer's own code.
#[derive(Clone, Copy)]
pub struct GivenForTheStart {
    pub library_options: Options,
    /// Whether the player wants ray tracing. Without it, or on a GPU that builds no structures, the
    /// builder's calls make nothing and no program that traces runs.
    pub rays: bool,
    /// The layer's textures by the game's resources, for the presents.
    pub pictures: &'static dyn Pictures,
    /// The game's allocator, for the resources the device brings memory along for.
    pub allocator: AllocatorOfTheGame,
    /// The host's two makers of a pipeline, which the device hands the game's calls to.
    pub pipelines: PipelinesOfTheHost,
    /// Who maps the game's memory, for the page mappings the game asks of a queue.
    pub show_pages: ShowPages,
    pub memory: Option<MemoryOfTheHost>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum NotStarted {
    /// The seam of this function of the game's is not installed.
    NoSeam(&'static str),
    /// Discovery has not every place of the game's that the start reads.
    PlacesMissing(PlacesOfTheStartMissing),
    NoLibrary(NotOpened),
    NoPayingThread(std::io::ErrorKind),
    NoBookOfTheGamesMemory(memory_of_the_game::NotOn),
    /// Discovery has not every place of the lists of ended ray structures.
    NoRayMemory(PlacesError),
    NoStreamedTextures(String),
    /// Discovery has not every place of the game's that a texture the GPU writes is read at.
    NoTargetTextures(PlacesError),
    NoDevice(NotStanding),
    /// The start ran before in this process.
    StartedBefore,
}

/// # Safety
/// `game` is the running game's image with its code in place, `takeover` holds the seams
/// installed in it, and no thread of the game runs yet.
pub unsafe fn start(given: GivenForTheStart, game: &LocatedGame<'_>, takeover: &Takeover<WindowsMemory>) -> Result<Started, NotStarted> {
    let seam = |name| takeover.seam(name).ok_or(NotStarted::NoSeam(name));
    let [set_aside, give_back, end] = GRAPHICS_LAYER_OF_THE_START;
    let ray_memory = [seam(set_aside)?, seam(give_back)?, seam(end)?];
    places_of_the_start_stand(game).map_err(NotStarted::PlacesMissing)?;
    if start::started().is_some() {
        return Err(NotStarted::StartedBefore);
    }

    let library = NativeLibrary::load(LIBRARY, given.library_options).map_err(NotStarted::NoLibrary)?;
    let started = start::start(library, given.pictures, given.show_pages, given.pipelines.being_made)
        .map_err(|error| NotStarted::NoPayingThread(error.kind()))?;
    crate::pass::device::is_behind(library);
    memory_of_the_game::turn_on(given.memory).map_err(NotStarted::NoBookOfTheGamesMemory)?;

    let queues = started.queues;
    let base = || Box::new(BaseOverTheLibrary::new(library, Box::new(RayInputsOfTheBook), &queues.lists, &queues.lists_run));
    let has_rays = given.rays && crate::rays::live::turn_on(base(), Box::new(MemoryOfTheProcess), structure_named_by);
    if !has_rays {
        let why = if given.rays { ": this GPU builds none of the structures it needs" } else { ", as the settings say" };
        eprintln!("layer: without ray tracing{why}");
        crate::rays::live::leave_out(WithoutRays::new(base(), Box::new(MemoryOfTheProcess)));
    }
    streamed_textures_of_the_layer::turn_on(game, Some(started.queue.library()), Some(started.queue))
        .map_err(NotStarted::NoStreamedTextures)?;
    target_textures_of_the_layer::turn_on(game, library).map_err(NotStarted::NoTargetTextures)?;

    // The game meets the layer from here on.
    let behind = BehindTheDevice { queues, lists: queues };
    let ended = ended_structures(game).map_err(NotStarted::NoRayMemory)?;
    // SAFETY: the seams are those of the functions in the running game.
    if !unsafe { memory_calls::route(ray_memory, ended, game.base, &BUILDER_CALLS) } {
        return Err(NotStarted::StartedBefore);
    }
    let given = GivenToTheDevice {
        behind,
        allocator: given.allocator,
        pipelines: given.pipelines,
    };
    device::stand(given).map_err(NotStarted::NoDevice)?;
    Ok(started)
}
