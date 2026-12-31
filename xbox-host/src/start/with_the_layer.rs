//! The layer is started before the game: it takes its places in the game's code, stands as
//! the game's device, and gets from the host what it cannot know.
use super::image_of_the_game;
use crate::memory::{Bytes, Listener, Section, edge};
use crate::settings;
use crate::shader_conversion::converter::Target;
use crate::shader_conversion::edge::{BehindTheObjects, MAKERS, stand};
use crate::shader_conversion::{numbers, pipelines::Pipelines};
use graphics_layer::live::host::{HostServices, MemoryOfTheHost, MemoryToldToTheLayer, SamplersOfTheHost, ViewsOfTheHost};
use graphics_layer::live::{LayerOptions, install_before_the_game_starts, the_imports_of_the_game_are_bound};
use graphics_layer::memory::how_bytes_lie::PutAheadOfTime;
use graphics_layer::pass::host::BytesOfTheGame;
use graphics_layer::platform::resource_object::AllocatorOfTheGame;
use graphics_layer_metal::native_library::{NativeLibrary, Options};
use light_packs::Lies;
use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

static TARGET: OnceLock<Target> = OnceLock::new();
static LAYER: OnceLock<MemoryToldToTheLayer> = OnceLock::new();
static LIBRARY: OnceLock<NativeLibrary> = OnceLock::new();
static PANEL_IS_SHOWN: AtomicBool = AtomicBool::new(false);

fn bytes_of(bytes: Bytes) -> BytesOfTheGame {
    BytesOfTheGame { address: bytes.at, byte_count: bytes.count }
}

fn put_ahead_of_time(lies: Lies) -> Option<PutAheadOfTime> {
    match lies {
        Lies::AsInTheFile => None,
        Lies::InRows => Some(PutAheadOfTime::InRows),
        Lies::InTiles => Some(PutAheadOfTime::InTiles),
    }
}

fn hear(say: impl FnOnce(&MemoryToldToTheLayer)) {
    LAYER.get().inspect(|layer| say(layer));
}

/// The layer's words for what becomes of the game's memory, said in the host's.
fn tell(layer: MemoryToldToTheLayer) {
    let _ = LAYER.set(layer);
    edge::tell(Listener {
        reserved: |bytes| hear(|layer| (layer.reserved)(bytes_of(bytes))),
        committed: |bytes| hear(|layer| (layer.committed)(bytes_of(bytes))),
        taken_away: |bytes| hear(|layer| (layer.taken_away)(bytes_of(bytes))),
        make_section: |byte_count| {
            let section = (LAYER.get()?.section_taken)(byte_count)?;
            Some(Section { handle: section.handle, at: section.bytes })
        },
        section_freed: |handle| hear(|layer| (layer.section_freed)(handle)),
        view_mapped: |view, handle, offset| hear(|layer| (layer.view_mapped)(bytes_of(view), handle, offset)),
        about_to_bring: |bytes| hear(|layer| (layer.about_to_bring)(bytes_of(bytes))),
        brought: |bytes, lies| hear(|layer| (layer.brought)(bytes_of(bytes), put_ahead_of_time(lies))),
    });
}

/// Shows the counter of frames a second, or hides it.
pub fn turn_the_panel() {
    let Some(library) = LIBRARY.get() else { return };
    library.show_panel(!PANEL_IS_SHOWN.fetch_xor(true, Ordering::Relaxed));
}

pub fn panel_is_shown() -> bool {
    PANEL_IS_SHOWN.load(Ordering::Relaxed)
}

/// The frames between as the run was started (0), by Metal's interpolator (1), none (2). The layer takes the way
/// with the next frame.
pub fn way_of_frames_between() -> u64 {
    graphics_layer::frame_book::trial::held() % 4
}

/// Way 3: by ps5-fgng's passes, where their source was given to the layer (else the layer goes on as with way 0).
pub fn hold_the_way_of_frames_between(way: u64) {
    graphics_layer::frame_book::trial::hold(way % 4);
    eprintln!("host: frames between: {}", ["as the run was started", "by Metal", "none", "by ps5-fgng's passes"][way as usize % 4]);
}

/// The menu of settings over the frames, or none (`NativeLibrary::show_menu`).
pub fn show_menu(menu: Option<(&str, u32)>) {
    if let Some(library) = LIBRARY.get() {
        library.show_menu(menu);
    }
}

/// A named sampler of the game stands at the number of its name, the same in every run. Found by
/// raising each anisotropic one alone and looking at a street: this one draws road and pavement.
const SAMPLER_OF_THE_GROUND: u32 = 75;

/// Nothing else of the process runs yet. After an error the game must not be started.
pub fn start(folder: &Path) -> Result<(), String> {
    let target = Target::of_this_mac().ok_or("there is no shader converter at WINMAC_MSC_LIB, or no GPU of Apple's")?;
    let _ = TARGET.set(target);
    PANEL_IS_SHOWN.store(settings::panel(), Ordering::Relaxed);
    let options = LayerOptions {
        host_services: HostServices {
            pass_host: Some(&BehindTheObjects),
            memory: Some(MemoryOfTheHost { tell }),
            // The layer makes them itself.
            streamed_textures: None,
            samplers: Some(SamplersOfTheHost {
                programs_read_samplers: || TARGET.get().copied().map(numbers::samplers),
                sampler_of_the_ground: SAMPLER_OF_THE_GROUND,
                least_anisotropy: crate::settings::least_anisotropy(),
            }),
            views: Some(ViewsOfTheHost {
                programs_read_views: || Some(numbers::views()),
                programs_read_memory: || Some(numbers::memory()),
                bits_of_the_stride_word: numbers::bits_of_the_stride_word,
            }),
        },
        import_directory_of_the_game: None,
        report_path: folder.join("layer.txt").to_string_lossy().into_owned(),
        allocator_of_the_game: AllocatorOfTheGame { take: edge::XMemAlloc, give_back: edge::XMemFree },
        pipelines: MAKERS,
        show_pages: edge::show_pages_of_a_pool,
        rays: settings::rays(),
        library_options: Options {
            frames_between: settings::frames_between(),
            panel: settings::panel(),
            wide_range: crate::wide_range::is_shown(),
        },
    };
    // SAFETY: Wine has mapped the image and bound its imports, and no thread of the game runs.
    unsafe {
        install_before_the_game_starts(image_of_the_game() as usize, options).map_err(|why| format!("the layer: {why:?}"))?;
        the_imports_of_the_game_are_bound().map_err(|why| format!("the layer at the game's imports: {why:?}"))?;
    }
    let layer = graphics_layer::platform::start::started().ok_or("the layer has not started")?;
    let maker = LIBRARY.get_or_init(|| *layer.queue.library());
    let pipelines =
        Pipelines::open(folder, target, settings::converters(), maker, settings::everything_ahead()).map_err(|why| format!("no folder for the pipelines: {why}"))?;
    stand(pipelines).then_some(()).ok_or("the pipelines stood before".into())
}
