//! The game's upscale, made by the layer.
//!
//! The upscale is no sga function: the game calls a library it imports (FidelityFX) once a
//! frame, through its import table. The layer puts functions of its own into the two slots it
//! needs: the making of an upscaler, for the flags it is made with, and the upscale itself.
//!
//! The slots are found when the layer is installed and taken when the host says that it has
//! bound the game's imports: it binds them itself, after the layer is installed.
//!
//! The layer makes the upscale into the game's texture. The library is asked for the making of an upscaler only, never for an upscale: one the
//! layer does not make is not made, and counted by reason.
use crate::image::{Image, Rva};
use crate::pass::copy_host::{ObjectOfTheDevice, TextureOfAnObject};
use crate::pass::host::ListObject;
use crate::platform::place_in_a_list::PlaceInAList;
use crate::report::StageReport;
use crate::takeover::memory::{MemoryError, ProcessMemory};
use crate::translation::upscale::{
    AN_UPSCALE, AN_UPSCALER_IS_MADE, AskedUpscale, CONTEXT_BYTE_COUNT, DISPATCH_BYTE_COUNT, HEADER_BYTE_COUNT, NotTranslated,
    asked_upscale, flags_of_an_upscaler, kind_of,
};
use graphics_layer_metal::native_library::Work;
use graphics_layer_metal::render_pass::TextureHandle;
use graphics_layer_metal::upscale::{Upscale, UpscaleResultWords};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};

pub const NAME: &str = "upscale_made_by_the_layer";

const NAME_OF_THE_MAKING: &str = "ffxCreateContext";
const NAME_OF_THE_UPSCALE: &str = "ffxDispatch";
/// What the library answers when it did what was asked.
const DONE: u32 = 0;

type MakingOfTheLibrary = unsafe extern "C" fn(context: *mut usize, description: *const u8, memory: usize) -> u32;
type UpscaleOfTheGame = unsafe extern "C" fn(context: *mut usize, description: *const u8) -> u32;

static RESULTS: UpscaleResultWords = UpscaleResultWords::new();
/// Asked at every upscale: the layer's queues start after the slots are found.
type ListsOfTheGame = fn() -> Option<&'static dyn PlaceInAList>;

static ASKED: OnceLock<Asked> = OnceLock::new();
static UPSCALING: OnceLock<Upscaling> = OnceLock::new();

/// What was asked and found when the layer was installed.
#[derive(Debug)]
struct Asked {
    texture_of: TextureOfAnObject,
    lists: ListsOfTheGame,
    slot_of_the_making: usize,
    slot_of_the_upscale: usize,
}

#[derive(Debug, Default)]
struct Counts {
    asked: AtomicU64,
    made: AtomicU64,
    not_translated: AtomicU64,
    no_textures: AtomicU64,
    no_lists: AtomicU64,
    another_kind: AtomicU64,
}

#[derive(Debug)]
struct Upscaling {
    /// The layer's texture for an object the game names (`super::textures_of_the_game`).
    texture_of: TextureOfAnObject,
    lists: ListsOfTheGame,
    making_of_the_library: MakingOfTheLibrary,
    /// The flags each upscaler was made with, by the word the library gave for it.
    flags_of_upscalers: Mutex<Vec<(usize, u32)>>,
    counts: Counts,
    first_not_translated: OnceLock<NotTranslated>,
}

fn upscale_of(asked: &AskedUpscale, textures: [TextureHandle; 4]) -> Upscale {
    let [colour, depth, motion, output] = textures;
    Upscale {
        colour,
        depth,
        motion,
        output,
        // The layer's texture has the format the game made the output in.
        input_size: asked.input_size,
        output_size: asked.output_size,
        jitter: asked.jitter,
        motion_scale: asked.motion_scale,
        depth_is_reversed: asked.depth_is_reversed,
        exposure_is_found_by_the_scaler: asked.exposure_is_found_by_the_upscaler,
        history_is_dropped: asked.history_is_dropped,
        view: asked.view,
    }
}

impl Upscaling {
    fn flags_of(&self, upscaler: usize) -> Option<u32> {
        let made = self.flags_of_upscalers.lock().unwrap_or_else(PoisonError::into_inner);
        made.iter().find(|(known, _)| *known == upscaler).map(|(_, flags)| *flags)
    }

    fn note_an_upscaler(&self, upscaler: usize, flags: u32) {
        let mut made = self.flags_of_upscalers.lock().unwrap_or_else(PoisonError::into_inner);
        made.retain(|(known, _)| *known != upscaler);
        made.push((upscaler, flags));
    }

    /// The upscale the description asks, if it is one the layer translates.
    ///
    /// # Safety
    /// `context` and `description` are what the game gave the library: null, or a word and a
    /// description that starts with a header and is as long as its kind says.
    unsafe fn translated(&self, context: *const usize, description: *const u8) -> Option<AskedUpscale> {
        let another_kind = || {
            self.counts.another_kind.fetch_add(1, Ordering::Relaxed);
            None
        };
        if context.is_null() || description.is_null() {
            return another_kind();
        }
        // SAFETY: as the caller says.
        let (upscaler, header) = unsafe { (context.read(), &*description.cast::<[u8; HEADER_BYTE_COUNT]>()) };
        if kind_of(header) != AN_UPSCALE {
            return another_kind();
        }
        // SAFETY: a description of this kind is this long.
        let description = unsafe { &*description.cast::<[u8; DISPATCH_BYTE_COUNT]>() };
        let asked = self
            .flags_of(upscaler)
            .ok_or(NotTranslated::AFlagOfTheUpscaler)
            .and_then(|flags| asked_upscale(description, flags));
        asked
            .inspect_err(|why| {
                self.counts.not_translated.fetch_add(1, Ordering::Relaxed);
                let _ = self.first_not_translated.set(*why);
            })
            .ok()
    }

    /// Puts the upscale at this point of the game's list, behind what this thread still holds
    /// for it.
    fn insert(&self, asked: &AskedUpscale) {
        let texture_of = |object: usize| (self.texture_of)(ObjectOfTheDevice(object)).ok();
        let textures = [asked.colour, asked.depth, asked.motion, asked.output].map(texture_of);
        let [Some(colour), Some(depth), Some(motion), Some(output)] = textures else {
            self.counts.no_textures.fetch_add(1, Ordering::Relaxed);
            return;
        };
        let upscale = upscale_of(asked, [colour, depth, motion, output]);
        let Some(lists) = (self.lists)() else {
            self.counts.no_lists.fetch_add(1, Ordering::Relaxed);
            return;
        };
        let list = ListObject(asked.list);
        super::compute_pass::put_in_what_this_thread_holds_for(list);
        lists.put(list, Work::Upscale(upscale, &RESULTS));
        self.counts.made.fetch_add(1, Ordering::Relaxed);
    }
}

/// Stands in the slot of the library's function that makes an upscaler.
unsafe extern "C" fn an_upscaler_is_made(context: *mut usize, description: *const u8, memory: usize) -> u32 {
    let upscaling = UPSCALING.get().expect("the slot is written after this is set");
    // SAFETY: the game's own call, handed on unchanged.
    let answer = unsafe { (upscaling.making_of_the_library)(context, description, memory) };
    if answer == DONE {
        // SAFETY: the library took both, so they are a word and a description of this kind.
        let (upscaler, header) = unsafe { (context.read(), &*description.cast::<[u8; HEADER_BYTE_COUNT]>()) };
        if kind_of(header) == AN_UPSCALER_IS_MADE {
            // SAFETY: a description of this kind is this long.
            let description = unsafe { &*description.cast::<[u8; CONTEXT_BYTE_COUNT]>() };
            upscaling.note_an_upscaler(upscaler, flags_of_an_upscaler(description));
        }
    }
    answer
}

/// Stands in the slot of the library's function that upscales. The library is not asked: an
/// upscale the layer does not make is not made, counted by reason, and the game's output
/// texture keeps what it held.
unsafe extern "C" fn an_upscale_is_asked(context: *mut usize, description: *const u8) -> u32 {
    let upscaling = UPSCALING.get().expect("the slot is written after this is set");
    upscaling.counts.asked.fetch_add(1, Ordering::Relaxed);
    // SAFETY: what the game gave the library.
    if let Some(asked) = unsafe { upscaling.translated(context, description) } {
        upscaling.insert(&asked);
    }
    DONE
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotOn {
    TheGameDoesNotImport(&'static str),
    /// `stand_in_the_slots` before `turn_on` found the slots.
    TheSlotsWereNotFound,
    ASlotCannotBeWritten,
    OnAlready,
}

/// Puts `ours` into the import slot at `slot`.
///
/// # Safety
/// `slot` is an import slot of a mapped image, and no thread of the game runs yet.
unsafe fn put_into_the_slot(memory: &impl ProcessMemory, slot: usize, ours: usize) -> Result<(), MemoryError> {
    let slot = slot as *mut usize;
    // SAFETY: as the caller says; the slot can be written while `write` runs.
    unsafe { memory.write_protected(slot as usize, size_of::<usize>(), &mut || slot.write(ours)) }
}

/// Finds what the upscale of the layer needs. `game` is the game's image mapped at `base`;
/// `import_directory` is where its import directory is if the host's loader moved what the
/// headers say. Nothing of the game is changed yet.
pub fn turn_on(
    texture_of: TextureOfAnObject,
    lists: ListsOfTheGame,
    game: &Image,
    import_directory: Option<Rva>,
    base: usize,
) -> Result<(), NotOn> {
    let slot_of = |name: &'static str| {
        match import_directory {
            Some(directory) => game.import_slot_of_the_directory_at(directory, name),
            None => game.import_slot(name),
        }
        .map(|slot| base + slot as usize)
        .ok_or(NotOn::TheGameDoesNotImport(name))
    };
    let asked = Asked {
        texture_of,
        lists,
        slot_of_the_making: slot_of(NAME_OF_THE_MAKING)?,
        slot_of_the_upscale: slot_of(NAME_OF_THE_UPSCALE)?,
    };
    ASKED.set(asked).map_err(|_| NotOn::OnAlready)
}

/// Takes the two slots `turn_on` found: what was bound for the making is kept and asked.
///
/// # Safety
/// The game's imports are bound, nothing writes the two slots after this, and no thread of
/// the game runs yet.
pub unsafe fn stand_in_the_slots(memory: &impl ProcessMemory) -> Result<(), NotOn> {
    let asked = ASKED.get().ok_or(NotOn::TheSlotsWereNotFound)?;
    // SAFETY: bound import slots hold the addresses of functions with the library's signatures.
    let making_of_the_library = unsafe { (asked.slot_of_the_making as *const MakingOfTheLibrary).read() };
    let upscaling = Upscaling {
        texture_of: asked.texture_of,
        lists: asked.lists,
        making_of_the_library,
        flags_of_upscalers: Mutex::new(Vec::new()),
        counts: Counts::default(),
        first_not_translated: OnceLock::new(),
    };
    UPSCALING.set(upscaling).map_err(|_| NotOn::OnAlready)?;
    let slots = [
        (asked.slot_of_the_making, an_upscaler_is_made as MakingOfTheLibrary as usize),
        (asked.slot_of_the_upscale, an_upscale_is_asked as UpscaleOfTheGame as usize),
    ];
    for (slot, ours) in slots {
        // SAFETY: as the caller says.
        unsafe { put_into_the_slot(memory, slot, ours) }.map_err(|_| NotOn::ASlotCannotBeWritten)?;
    }
    Ok(())
}

pub fn report() -> Option<StageReport> {
    let Some(upscaling) = UPSCALING.get() else {
        return ASKED.get().map(|_| StageReport {
            name: NAME.to_string(),
            counts: Vec::new(),
            first_difference: Some("the layer is not in the two import slots: the host did not say that the imports are bound".to_string()),
        });
    };
    let counted = RESULTS.read();
    let count = |count: &AtomicU64| count.load(Ordering::Relaxed);
    let counts = &upscaling.counts;
    let rows = vec![
        ("upscales the game asked", count(&counts.asked)),
        ("put into the order of the game's list", count(&counts.made)),
        ("encoded", counted.encoded),
        ("scalers made", counted.scalers_made),
        (
            "not made: not translated (the upscaler unknown or a flag of it, a flag of the upscale, sharpening, an exposure texture, a mask, a pre-exposure, a texture missing, part of a texture)",
            count(&counts.not_translated),
        ),
        ("not made: no whole texture for one of the four", count(&counts.no_textures)),
        ("NOT MADE: the layer's queues do not stand", count(&counts.no_lists)),
        ("not made: another kind of description, or none", count(&counts.another_kind)),
        (
            "not made: refused by the encoder (words, no texture, the size of a texture, no scaler, the usage of a texture, no view of the output)",
            counted.refused.total() - counted.refused.after_a_failed_commit,
        ),
        ("NOT MADE: the GPU reported an error for a commit before (no upscale from then on)", counted.refused.after_a_failed_commit),
    ];
    let first_difference = upscaling
        .first_not_translated
        .get()
        .map(|why| format!("the first upscale not translated: {why:?}"));
    Some(StageReport {
        name: NAME.to_string(),
        counts: rows,
        first_difference,
    })
}

#[cfg(test)]
mod tests {
    /// The one test that stands in the slots: what it turns on stays on for the process.
    #[cfg(target_os = "macos")]
    mod in_the_slots {
        use super::super::*;
        use crate::image::test_image::{TestImageBuilder, imports};
        use crate::image::{Image, Layout};
        use crate::pass::copy_host::NoTextureForACopy;
        use crate::platform::place_in_a_list::testing::PutInLists;
        use crate::takeover::memory::mac_test_memory::MacTestMemory;
        use crate::translation::upscale::tests::description_of_the_game;

        static PUT: PutInLists = PutInLists(Mutex::new(Vec::new()));

        fn lists() -> Option<&'static dyn PlaceInAList> {
            Some(&PUT)
        }
        const WORD_OF_THE_UPSCALER: usize = 0x55;

        unsafe extern "C" fn making_of_the_library(context: *mut usize, _: *const u8, _: usize) -> u32 {
            // SAFETY: the test gives a word.
            unsafe { context.write(WORD_OF_THE_UPSCALER) };
            DONE
        }

        fn texture_of(object: ObjectOfTheDevice) -> Result<TextureHandle, NoTextureForACopy> {
            Ok(TextureHandle(object.0 as u64 + 1))
        }

        #[test]
        fn the_layer_stands_in_the_two_slots_and_makes_every_upscale_that_is_made() {
            // As the host leaves the image: the headers say the end of the import directory,
            // and the slots are bound after the layer is installed.
            let builder = TestImageBuilder::new().code(&[0xc3]);
            let import_directory = builder.read_only_data_start();
            let (data, [slots, _]) = imports(import_directory, &[Some(NAME_OF_THE_MAKING), Some(NAME_OF_THE_UPSCALE)], &[]);
            let mut memory = builder
                .read_only_data(&data)
                .import_directory_moved_behind_its_modules(2)
                .build()
                .memory_bytes;
            let base = memory.as_mut_ptr() as usize;
            let slot = |index: usize| (base + slots as usize + index * 8) as *mut usize;
            let image = Image::parse(&memory, Layout::Memory, None).unwrap();
            let turn_on = |import_directory| turn_on(texture_of, lists, &image, import_directory, base);
            assert_eq!(turn_on(None), Err(NotOn::TheGameDoesNotImport(NAME_OF_THE_MAKING)));
            assert!(report().is_none());
            assert_eq!(turn_on(Some(import_directory)), Ok(()));
            assert_eq!(turn_on(Some(import_directory)), Err(NotOn::OnAlready));
            assert!(report().is_some_and(|report| report.counts.is_empty() && report.first_difference.is_some()));

            // SAFETY: the slots lie in the image's bytes, which live to the end of the test.
            unsafe {
                slot(0).write_unaligned(making_of_the_library as MakingOfTheLibrary as usize);
                slot(1).write_unaligned(0xDEAD_usize);
            }
            // SAFETY: the slots are bound, and nothing else writes them.
            assert_eq!(unsafe { stand_in_the_slots(&MacTestMemory) }, Ok(()));
            assert_eq!(unsafe { stand_in_the_slots(&MacTestMemory) }, Err(NotOn::OnAlready));

            // SAFETY: the slots hold the layer's functions now.
            let (making, upscale) = unsafe {
                (
                    slot(0).cast::<MakingOfTheLibrary>().read_unaligned(),
                    slot(1).cast::<UpscaleOfTheGame>().read_unaligned(),
                )
            };
            let mut description_of_the_upscaler = [0u8; CONTEXT_BYTE_COUNT];
            description_of_the_upscaler[..8].copy_from_slice(&AN_UPSCALER_IS_MADE.to_le_bytes());
            description_of_the_upscaler[HEADER_BYTE_COUNT] = 0x29;
            let (mut known, mut unknown) = (0usize, 0x77usize);
            let asked_of = |context: &mut usize, description: &[u8; DISPATCH_BYTE_COUNT]| unsafe { upscale(context, description.as_ptr()) };

            // An upscaler the layer did not see made: no upscale, and what bound the slot is
            // not asked.
            assert_eq!(asked_of(&mut unknown, &description_of_the_game()), DONE);
            assert!(PUT.0.lock().unwrap().is_empty());

            assert_eq!(unsafe { making(&mut known, description_of_the_upscaler.as_ptr(), 0) }, DONE);
            assert_eq!(known, WORD_OF_THE_UPSCALER);
            assert_eq!(asked_of(&mut known, &description_of_the_game()), DONE);
            let put = PUT.0.lock().unwrap();
            let [(list, Work::Upscale(upscale_of_the_layer, _))] = put.as_slice() else {
                panic!("one upscale is put: {put:?}");
            };
            assert_eq!(*list, ListObject(0x7000));
            assert_eq!(upscale_of_the_layer.depth, TextureHandle(0x2001));
            assert!(upscale_of_the_layer.depth_is_reversed);
            assert!(upscale_of_the_layer.exposure_is_found_by_the_scaler);

            // Another kind of description is no upscale: counted, nothing made.
            let mut another_kind = description_of_the_game();
            another_kind[0] = 0x7F;
            assert_eq!(asked_of(&mut known, &another_kind), DONE);
            drop(put);
            assert_eq!(PUT.0.lock().unwrap().len(), 1);

            let counts = report().unwrap();
            let count = |name: &str| counts.counts.iter().find(|(row, _)| row.starts_with(name)).unwrap().1;
            assert_eq!(count("upscales the game asked"), 3);
            assert_eq!(count("put into the order of the game's list"), 1);
            assert_eq!(count("not made: not translated"), 1);
            assert_eq!(count("not made: another kind of description"), 1);
            assert_eq!(
                counts.first_difference.as_deref(),
                Some("the first upscale not translated: AFlagOfTheUpscaler")
            );
        }
    }
}
