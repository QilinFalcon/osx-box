//! Another body for Lucia (`lucia_as` in `settings.toml`). The game finds a model by the hash
//! of its name in a table of numbers. There her name gets the number of the other model, and
//! that model her name, so that the game itself makes her with the other body and still takes
//! her for Lucia. It must be so before she is made: the turns of the scripts begin early enough.
use super::image_of_the_game;
use crate::settings;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

const LUCIA: u64 = 0x6b13_b6b4_3f95_9856;

/// The table of names: how many buckets, then the buckets.
const BUCKET_COUNT: usize = 0x076d_5cd4;
const BUCKETS: usize = 0x076d_5cd8;
/// The models by number: where they are, how far apart, how many, and a bit for each in use.
const MODELS: usize = 0x076d_5c98;
const MODEL_APART: usize = 0x076d_5ca0;
const MODEL_COUNT: usize = 0x076d_5ca8;
const MODELS_IN_USE: usize = 0x076d_5cc0;
/// The part of a number that says which model; all ones for none.
const WHICH: u32 = 0x3f_ffff;
/// The name in a model's data.
const NAME: usize = 0x60;

#[repr(C)]
struct Bucket {
    _lock: u32,
    count: u32,
    names: *const u64,
    _room_for_names: u64,
    numbers: *const AtomicU32,
    _rest: [u64; 7],
}
const _: () = assert!(size_of::<Bucket>() == 0x58);

fn other_model() -> Option<u64> {
    static OTHER: OnceLock<Option<u64>> = OnceLock::new();
    *OTHER.get_or_init(settings::lucia_as)
}

pub fn is_wanted() -> bool {
    other_model().is_some()
}

/// # Safety
/// The image is of the known build, and this is a thread that runs its scripts.
unsafe fn number_of(image: *const u8, name: u64) -> Option<&'static AtomicU32> {
    // SAFETY: by the caller; the game fills a bucket before it counts it.
    unsafe {
        let count = image.add(BUCKET_COUNT).cast::<u32>().read();
        let place = name.checked_rem(count.into())?;
        let bucket = &*image.add(BUCKETS).cast::<Bucket>().add(place as usize);
        if bucket.names.is_null() || bucket.numbers.is_null() {
            return None;
        }
        let at = (0..bucket.count as usize).find(|&at| bucket.names.add(at).read() == name)?;
        Some(&*bucket.numbers.add(at))
    }
}

/// # Safety
/// As for `number_of`.
unsafe fn name_in_the_data(image: *const u8, number: u32) -> Option<&'static AtomicU64> {
    let which = number & WHICH;
    // SAFETY: by the caller; only a model in use is looked at.
    unsafe {
        let models = image.add(MODELS).cast::<*const u8>().read();
        let in_use = image.add(MODELS_IN_USE).cast::<*const u8>().read();
        if which >= image.add(MODEL_COUNT).cast::<u32>().read() || models.is_null() || in_use.is_null() {
            return None;
        }
        if in_use.add(which as usize / 8).read() >> (which % 8) & 1 == 0 {
            return None;
        }
        let apart = image.add(MODEL_APART).cast::<u32>().read() as usize;
        let data = models.add(which as usize * apart).cast::<*const u8>().read();
        (!data.is_null()).then(|| &*data.add(NAME).cast::<AtomicU64>())
    }
}

/// In every turn of the scripts: the game may fill the table anew. Costs two looks into it.
pub fn look() {
    static SAID: AtomicBool = AtomicBool::new(false);
    let Some(other) = other_model() else { return };
    let image = image_of_the_game();
    // SAFETY: called from the hook of the known build, in a turn of the scripts.
    unsafe {
        let (Some(hers), Some(others)) = (number_of(image, LUCIA), number_of(image, other)) else { return };
        let number = others.load(Ordering::Relaxed);
        let Some(name) = name_in_the_data(image, number) else { return };
        if name.load(Ordering::Relaxed) != LUCIA {
            name.store(LUCIA, Ordering::Relaxed);
        }
        if hers.load(Ordering::Relaxed) != number {
            hers.store(number, Ordering::Release);
            if !SAID.swap(true, Ordering::Relaxed) {
                println!("host: Lucia is made with the model {other:016x}");
            }
        }
    }
}
