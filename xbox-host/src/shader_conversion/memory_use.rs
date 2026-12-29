//! What a program of the game loads and writes, read from the console's own code by the names
//! of its instructions.
use graphics_layer_metal::memory_use::{MemoryUseOfStages, UseOfMemory};
use serde::{Deserialize, Serialize};

/// `MemoryUseOfStages` as it is kept with a converted program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    textures: [bool; 4],
    buffers: [bool; 4],
    not_known: bool,
}

impl From<MemoryUseOfStages> for Kept {
    fn from(used: MemoryUseOfStages) -> Self {
        let [textures, buffers] =
            [used.textures, used.buffers].map(|of| [of.loads, of.stores, of.atomics_that_repeat, of.atomics_that_count]);
        Self { textures, buffers, not_known: used.not_known }
    }
}

impl From<Kept> for MemoryUseOfStages {
    fn from(kept: Kept) -> Self {
        let [textures, buffers] = [kept.textures, kept.buffers].map(|[loads, stores, atomics_that_repeat, atomics_that_count]| {
            UseOfMemory { loads, stores, atomics_that_repeat, atomics_that_count }
        });
        Self { textures, buffers, not_known: kept.not_known }
    }
}

/// What atomic instructions leave the same when they are done again.
const REPEATING: [&str; 8] = ["and", "or", "smin", "smax", "umin", "umax", "fmin", "fmax"];

fn note(memory: &mut UseOfMemory, operation: &str) {
    if let Some(atomic) = operation.strip_prefix("atomic_") {
        match atomic.split('_').next() {
            Some(name) if REPEATING.contains(&name) => memory.atomics_that_repeat = true,
            _ => memory.atomics_that_count = true,
        }
    } else if operation.starts_with("store") {
        memory.stores = true;
    } else if ["load", "sample", "gather", "msaa"].iter().any(|load| operation.starts_with(load)) {
        memory.loads = true;
    }
}

/// `names` are those of all the program's instructions.
pub fn of_instructions<'a>(names: impl IntoIterator<Item = &'a str>) -> MemoryUseOfStages {
    let mut used = MemoryUseOfStages::default();
    for name in names {
        let Some((class, operation)) = name.split_once('_') else { continue };
        match class {
            "image" => note(&mut used.textures, operation),
            "buffer" | "tbuffer" | "global" | "flat" => note(&mut used.buffers, operation),
            // Constants: `s_load`, `s_buffer_load`.
            "s" => note(&mut used.buffers, operation.strip_prefix("buffer_").unwrap_or(operation)),
            _ => {}
        }
    }
    used
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_class_of_instruction_is_told_apart() {
        let nothing = UseOfMemory::NONE;
        let loads = UseOfMemory { loads: true, ..nothing };
        let stores = UseOfMemory { stores: true, ..nothing };
        let repeats = UseOfMemory { atomics_that_repeat: true, ..nothing };
        let counts = UseOfMemory { atomics_that_count: true, ..nothing };
        let cases = [
            ("image_sample_lz", loads, nothing),
            ("image_gather4_c", loads, nothing),
            ("image_store_mip", stores, nothing),
            ("image_atomic_umax", repeats, nothing),
            ("image_get_resinfo", nothing, nothing),
            ("buffer_store_format_xy", nothing, stores),
            ("tbuffer_load_format_x", nothing, loads),
            ("buffer_atomic_add", nothing, counts),
            ("global_atomic_or_x2", nothing, repeats),
            ("global_atomic_cmpswap", nothing, counts),
            ("s_buffer_load_dwordx4", nothing, loads),
            ("s_and_b32", nothing, nothing),
            ("ds_write_b32", nothing, nothing),
        ];
        for (name, textures, buffers) in cases {
            let expected = MemoryUseOfStages { textures, buffers, not_known: false };
            assert_eq!(MemoryUseOfStages::from(Kept::from(of_instructions([name]))), expected, "{name}, kept");
        }
    }
}
