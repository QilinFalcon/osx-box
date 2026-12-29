//! The entry of the layer in the game's process, from the host that mapped the game
//! (`install_before_the_game_starts`), and what the host gives it (`LayerOptions`): the seams
//! are installed, the layer's own side is started (`super::start_up`), and everything that
//! hears the game is turned on and routed (`super::routing`). Whatever of it cannot be done
//! ends the start with its name; the game is then as it was.
//!
//! The host must encode with Metal 4 (`super::host`).
use super::answering::LocatedGame;
use super::host::HostServices;
use super::layer_report::{counted_by_the_layer, report_forever};
use super::needed_of_the_game::{SeamCannotBeInstalled, places_of_every_seam};
use super::process_images::MappedImage;
use super::routing::{self, NotRouted};
use super::start_up::{self, GivenForTheStart, NotStarted};
use crate::description::Description;
use crate::discovery::{Discovery, discover};
use crate::platform::device::PipelinesOfTheHost;
use crate::platform::page_mappings::ShowPages;
use crate::platform::resource_object::AllocatorOfTheGame;
use crate::takeover::memory::{WindowsMemory, WindowsThreadWord};
use crate::takeover::{CallCounting, SeamPlace, Takeover, TakeoverError};
use graphics_layer_metal::native_library::Options;
use std::fmt::Write as _;

/// What the host gives the layer.
#[derive(Clone, Debug)]
pub struct LayerOptions {
    /// What the layer draws through.
    pub host_services: HostServices,
    /// Where the game's import directory is, if the host's loader binds the imports itself and
    /// moved what the headers of the mapped image say.
    pub import_directory_of_the_game: Option<u32>,
    /// The file the report is written to, again every few seconds.
    pub report_path: String,
    /// The game's allocator: the device takes from it the memory of the resources it is
    /// asked to bring memory along for (`crate::platform::resource_object`).
    pub allocator_of_the_game: AllocatorOfTheGame,
    /// The host's two makers of a pipeline (`crate::platform::device`).
    pub pipelines: PipelinesOfTheHost,
    /// The host's loader maps the game's memory: for the page mappings the game asks of a
    /// queue (`crate::platform::page_mappings`).
    pub show_pages: ShowPages,
    pub library_options: Options,
    /// The game's ray tracing is wanted.
    pub rays: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub enum LoaderInstallError {
    /// No readable image headers at the address given.
    NoImageAt { base: usize },
    /// The take-over could not be prepared; nothing was changed.
    NothingInstalled(TakeoverError),
    /// A seam the layer needs has no place in this image, or could not be put there. The
    /// seams installed before it are taken out again.
    SeamNotInstalled { name: String, why: String },
    /// The layer's own side did not start; the game is as it was and must not be run on it.
    NotStarted(NotStarted),
    /// A part of the layer that hears the game without a seam of its own could not be turned
    /// on. As after `NotStarted`.
    PartNotOn { part: &'static str, why: String },
    /// An installed seam could not be led to the layer's code. As after `NotStarted`.
    SeamNotRouted { name: String, why: String },
}

impl From<NotRouted> for LoaderInstallError {
    fn from(not_routed: NotRouted) -> Self {
        match not_routed {
            NotRouted::PartNotOn { part, why } => Self::PartNotOn { part, why },
            NotRouted::SeamNotInstalled { name } => Self::SeamNotInstalled {
                name,
                why: "it is not among the seams installed".to_string(),
            },
            NotRouted::SeamNotRouted { name, why } => Self::SeamNotRouted { name, why },
        }
    }
}

const DESCRIPTION_TEXT: &str = include_str!("../../sga.description");

static RETURN_ADDRESS_NOTE: std::sync::OnceLock<WindowsThreadWord> = std::sync::OnceLock::new();

fn return_address_of_the_call() -> usize {
    RETURN_ADDRESS_NOTE.get().map_or(0, |word| word.read())
}

/// Installs a seam at every place; each still leads to the game's own code. After an error
/// the seams installed before it are taken out again.
fn install(game: &MappedImage, places: &[(String, SeamPlace)]) -> Result<Takeover<WindowsMemory>, LoaderInstallError> {
    let mut takeover =
        Takeover::new(WindowsMemory, game.base, places.len(), CallCounting::NotCounted).map_err(LoaderInstallError::NothingInstalled)?;
    // Without a slot in the thread's own block the gates note no return address, and the
    // seams of the pass functions say so when they are routed.
    if let Some(word) = WindowsThreadWord::allocate() {
        takeover.note_return_addresses_in(RETURN_ADDRESS_NOTE.get_or_init(|| word).word());
        super::places_of_passes::calls_note_where_they_return_to(return_address_of_the_call);
    }
    for (name, place) in places {
        // SAFETY: discovery located this place by its shape in this very image, and no thread
        // of the game runs yet (the caller of `install_before_the_game_starts` says so).
        if let Err(error) = unsafe { takeover.install(name, *place) } {
            let _ = takeover.undo();
            return Err(LoaderInstallError::SeamNotInstalled {
                name: name.clone(),
                why: format!("{error:?}"),
            });
        }
    }
    Ok(takeover)
}

/// Installs every seam the layer has code for, starts the layer's own side, and turns on and
/// routes everything. Returns the fixed part of the report with the take-over; after an
/// error nothing of the game is changed.
fn install_all(
    game: &MappedImage,
    discovery: &Discovery,
    options: &LayerOptions,
) -> (String, Result<Takeover<WindowsMemory>, LoaderInstallError>) {
    let mut header = format!("game image at {:#x}\n", game.base);
    for (name, value) in &discovery.fields {
        let _ = writeln!(header, "field {name}: {value:x?}");
    }
    let installed = install_and_start(game, discovery, options);
    match &installed {
        Ok(takeover) => {
            let _ = writeln!(header, "seams installed and routed: {}", takeover.seams().len());
        }
        Err(why) => {
            let _ = writeln!(header, "nothing installed: {why:?}");
        }
    }
    (header, installed)
}

fn install_and_start(
    game: &MappedImage,
    discovery: &Discovery,
    options: &LayerOptions,
) -> Result<Takeover<WindowsMemory>, LoaderInstallError> {
    let places = places_of_every_seam(&game.image, discovery).map_err(|SeamCannotBeInstalled { name, why }| {
        LoaderInstallError::SeamNotInstalled {
            name,
            why: format!("{why:?}"),
        }
    })?;
    let mut takeover = install(game, &places)?;
    let given = GivenForTheStart {
        library_options: options.library_options,
        rays: options.rays,
        pictures: &super::textures_of_the_game::TEXTURES,
        allocator: options.allocator_of_the_game,
        pipelines: options.pipelines,
        show_pages: options.show_pages,
        memory: options.host_services.memory,
    };
    let located_game = LocatedGame {
        base: game.base,
        discovery,
    };
    // SAFETY: the caller's promise for the game and its threads; the host's for its device.
    let started = unsafe { start_up::start(given, &located_game, &takeover) }.map_err(LoaderInstallError::NotStarted);
    let routed = started.and_then(|started| {
        // SAFETY: as above; the seams are the ones just installed, and the lists are those
        // of the layer that has just started.
        let routed = unsafe {
            routing::turn_on_and_route(
                &game.image,
                game.base,
                discovery,
                &takeover,
                &options.host_services,
                &started.queues.lists,
                options.import_directory_of_the_game,
            )
        };
        routed.map_err(LoaderInstallError::from)
    });
    if let Err(why) = routed {
        // No thread of the game runs yet: every seam leads to the game's own code again.
        let _ = takeover.undo();
        return Err(why);
    }
    let writable = game.image.sections().iter().filter(|section| section.writable);
    let writable = writable.map(|section| section.start as usize..section.start as usize + section.bytes.len()).collect();
    // SAFETY: the game's image stays mapped, and its data is written by its own code all the time.
    unsafe { crate::frame_book::values::lie_in(game.base, writable) };
    crate::frame_book::the_layer_says(crate::frame_book::TheLayerSays {
        counted: counted_by_the_layer,
        place: |place| format!("+{place:#x}"),
        target: super::target_textures_of_the_layer::said_of_a_handle,
        times: |commit, piece_count| {
            use graphics_layer_metal::native_library::TimesOfACommit;
            crate::platform::start::started().map_or(TimesOfACommit::None, |started| {
                started.queue.library().times_of_a_commit(commit, piece_count)
            })
        },
    });
    Ok(takeover)
}

fn built_in_description() -> Description {
    Description::parse(DESCRIPTION_TEXT).expect("the built-in description parses (tested)")
}

/// For a host that mapped the game itself: installs every seam before returning, then reports
/// from a thread of its own. Returns how many seams were installed.
///
/// # Safety
/// `game_base` must be the game's mapped image, and **no thread may have started running the
/// game's code yet**. That is what makes installing function seams safe: nothing can be inside
/// the instructions that are moved.
pub unsafe fn install_before_the_game_starts(game_base: usize, options: LayerOptions) -> Result<usize, LoaderInstallError> {
    let game = super::process_images::mapped_image_at(game_base).ok_or(LoaderInstallError::NoImageAt { base: game_base })?;
    let discovery = discover(&game.image, &built_in_description());
    let report_path = options.report_path.clone();
    match install_all(&game, &discovery, &options) {
        (header, Ok(takeover)) => {
            let installed_count = takeover.seams().len();
            // The take-over is never dropped: its gates are what the game's calls pass.
            std::mem::forget(takeover);
            std::thread::spawn(move || report_forever(report_path, header));
            std::thread::spawn(|| super::standstill::watch_forever());
            Ok(installed_count)
        }
        (header, Err(why)) => {
            let _ = std::fs::write(&report_path, header);
            Err(why)
        }
    }
}

/// The host says that it has bound the game's imports: the layer takes the import slots it
/// found when it was installed.
///
/// # Safety
/// The imports of the game's image are bound, nothing writes their slots after this, and no
/// thread of the game runs yet.
pub unsafe fn the_imports_of_the_game_are_bound() -> Result<(), super::upscaling::NotOn> {
    // SAFETY: as the caller says.
    unsafe { super::upscaling::stand_in_the_slots(&WindowsMemory) }
}
