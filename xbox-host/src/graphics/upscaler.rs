//! The upscaler's library (FidelityFX), as far as the layer leaves it to a library: an
//! upscaler has a name, and the camera is moved by the public rule. The layer makes the
//! upscale itself, so the console's library, which would make shaders and textures of its own
//! with the layer's device, is not used.
//!
//! The kinds and the rule of the movement are those of the public `ffx_upscale.h` and of
//! FSR 3's documentation.
use std::sync::atomic::{AtomicUsize, Ordering};

pub const DONE: u32 = 0;
const KIND_NOT_KNOWN: u32 = 2;

const COUNT_OF_THE_PLACES: u64 = 0x1_0004;
const A_PLACE: u64 = 0x1_0005;
const MEMORY_OF_THE_GPU: u64 = 0x1_0008;

/// How many places the camera is moved through before it begins again.
fn count_of_the_places(drawn_width: u32, shown_width: u32) -> i32 {
    const PLACES_WITHOUT_SCALING: f32 = 8.0;
    (PLACES_WITHOUT_SCALING * (shown_width as f32 / drawn_width as f32).powi(2)) as i32
}

/// Number `index` of Halton's sequence, in (0, 1).
fn halton(index: i32, base: i32) -> f32 {
    let (mut rest, mut part, mut sum) = (index, 1.0, 0.0);
    while rest > 0 {
        part /= base as f32;
        sum += part * (rest % base) as f32;
        rest /= base;
    }
    sum
}

/// How far the camera is moved, in pixels from the middle of one.
fn place(index: i32, count: i32) -> [f32; 2] {
    let index = index % count.max(1) + 1;
    [halton(index, 2) - 0.5, halton(index, 3) - 0.5]
}

#[repr(C)]
struct Asked<Numbers, Out> {
    kind: u64,
    next: u64,
    numbers: Numbers,
    out: Out,
}

/// # Safety
/// `context` is writable.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn MakeUpscaler(context: *mut usize, _description: *const u8, _memory: usize) -> u32 {
    static UPSCALERS: AtomicUsize = AtomicUsize::new(1);
    // SAFETY: as the caller says.
    unsafe { context.write(UPSCALERS.fetch_add(1, Ordering::Relaxed)) };
    DONE
}

#[unsafe(no_mangle)]
pub extern "system" fn EndUpscaler(_context: *mut usize, _memory: usize) -> u32 {
    DONE
}

/// # Safety
/// `asked` begins with its kind and is as long as that kind says.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn AskUpscaler(_context: *mut usize, asked: *const u64) -> u32 {
    // SAFETY: as the caller says; the words of each kind are those of the public header.
    unsafe {
        match asked.read() {
            COUNT_OF_THE_PLACES => {
                let Asked { numbers: [drawn, shown], out, .. } = asked.cast::<Asked<[u32; 2], *mut i32>>().read();
                out.write(count_of_the_places(drawn, shown));
            }
            A_PLACE => {
                let Asked { numbers: [index, count], out, .. } = asked.cast::<Asked<[i32; 2], [*mut f32; 2]>>().read();
                out.into_iter().zip(place(index, count)).for_each(|(out, value)| out.write(value));
            }
            MEMORY_OF_THE_GPU => asked.cast::<Asked<(), *mut [u64; 2]>>().read().out.write([0; 2]),
            _ => return KIND_NOT_KNOWN,
        }
    }
    DONE
}

/// The layer stands in the game's slot of this one.
#[unsafe(no_mangle)]
pub extern "system" fn Upscale(_context: *mut usize, _description: *const u8) -> u32 {
    crate::refusals::refuse("ffxDispatch", "the layer does not stand in the game's slot");
    DONE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_places_are_those_of_the_public_rule() {
        assert_eq!([(1920, 3840), (2560, 3840), (3840, 3840)].map(|(drawn, shown)| count_of_the_places(drawn, shown)), [32, 18, 8]);
        assert_eq!([0, 1, 2, 8].map(|index| place(index, 8)[0]), [0.0, -0.25, 0.25, 0.0]);
        let (mut horizontal, mut vertical) = (0.0f32, 0.0f32);
        let asked = [A_PLACE, 0, 1 | 8 << 32, (&raw mut horizontal) as u64, (&raw mut vertical) as u64];
        // SAFETY: the words as the game lays them out.
        assert_eq!(unsafe { AskUpscaler(std::ptr::null_mut(), asked.as_ptr()) }, DONE);
        assert_eq!([horizontal, vertical], place(1, 8));
        let second = place(0, 8)[1];
        assert!((second - (1.0 / 3.0 - 0.5)).abs() < 1e-6);
    }
}
