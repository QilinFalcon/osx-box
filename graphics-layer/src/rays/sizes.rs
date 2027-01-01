//! What the game is told a structure will need: the device's sizes for its shape, in the
//! steps the game's memory for structures comes in.

use super::base::Base;
use super::builder::Rays;
use super::builder_formats::{BuildOptions, Inputs, Level, geometries};
use super::instances::TopLevelLayout;
use super::memory::GameMemory;
use super::refusal::Refusal;
use super::triangle_copy::TriangleCopy;
use graphics_layer_metal::ray_structures::{StructureShape, StructureSizes, StructureUsage};

/// Scratch of two builds never shares a part of this many bytes.
pub(super) const SCRATCH_STEP_BYTE_COUNT: u64 = 256;

/// The game's memory for structures comes in steps of this many bytes.
pub(super) const STRUCTURE_STEP_BYTE_COUNT: u64 = 256;

/// Sizes remembered at most; then the device is asked again.
const MOST_SIZES_REMEMBERED: usize = 4096;

/// Which sets of options were met, each said once (the game's own choice was not known: 30 Dec).
static OPTIONS_MET: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// `GRAPHICS_LAYER_RAYS_FAST_TRACE=1`: a structure the game never updates and asked no preference for is built
/// for fast rays. Off unless set: sizes change with it, and ready-made structures of the game keep their own.
fn fast_trace_wanted() -> bool {
    static WANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WANTED.get_or_init(|| std::env::var("GRAPHICS_LAYER_RAYS_FAST_TRACE").is_ok_and(|said| said == "1"))
}

pub(super) fn usage_of(options: BuildOptions) -> StructureUsage {
    usage(options, fast_trace_wanted())
}

/// A top level is built anew every frame: it stays as the game asked.
pub(super) fn usage_of_a_top_level(options: BuildOptions) -> StructureUsage {
    usage(options, false)
}

fn usage(options: BuildOptions, fast_trace_unless_said: bool) -> StructureUsage {
    let met = u32::from(options.may_be_updated)
        | u32::from(options.may_be_compacted) << 1
        | u32::from(options.prefers_fast_trace) << 2
        | u32::from(options.prefers_fast_build) << 3;
    if OPTIONS_MET.fetch_or(1 << met, std::sync::atomic::Ordering::Relaxed) & (1 << met) == 0 {
        eprintln!(
            "layer: a ray structure with the options update {} compaction {} fast trace {} fast build {}, said once",
            options.may_be_updated, options.may_be_compacted, options.prefers_fast_trace, options.prefers_fast_build
        );
    }
    let refit = if options.may_be_updated {
        StructureUsage::REFIT
    } else {
        StructureUsage::NONE
    };
    let preference = if options.prefers_fast_build {
        StructureUsage::PREFER_FAST_BUILD
    } else if options.prefers_fast_trace || (!options.may_be_updated && fast_trace_unless_said) {
        StructureUsage::PREFER_FAST_INTERSECTION
    } else {
        StructureUsage::NONE
    };
    refit.with(preference)
}

/// What the inputs at `inputs_address` would be built as.
pub(super) fn shape_asked(memory: &(impl GameMemory + ?Sized), inputs_address: u64) -> Result<StructureShape, Refusal> {
    let inputs = Inputs::read(memory, inputs_address)?;
    let usage = usage_of(inputs.options);
    match inputs.level {
        Level::Top => Ok(StructureShape::Top {
            usage: usage_of_a_top_level(inputs.options),
            most_instance_count: TopLevelLayout::holding(inputs.count).capacity,
        }),
        Level::Bottom => {
            let described = geometries(memory, &inputs)?;
            if described.is_empty() {
                return Err(Refusal::NoGeometry);
            }
            let copy = TriangleCopy::of(described.iter().map(|geometry| (geometry.triangle_count(), geometry.is_opaque)));
            let triangle_counts = copy.geometries.iter().map(|geometry| geometry.triangle_count).collect();
            Ok(StructureShape::Bottom { usage, triangle_counts })
        }
    }
}

/// The device's sizes as the game is told them.
pub(super) fn sizes_told(sizes: StructureSizes) -> [u64; 3] {
    [
        sizes.structure_byte_count.next_multiple_of(STRUCTURE_STEP_BYTE_COUNT),
        sizes.build_scratch_byte_count.max(SCRATCH_STEP_BYTE_COUNT),
        sizes.refit_scratch_byte_count,
    ]
}

impl Rays {
    /// The sizes the game is told for the inputs at `inputs_address`: the structure's bytes
    /// in the game's steps, scratch for a build, scratch for an update. Zeros for inputs the
    /// layer builds nothing of, which the game takes as no structure.
    pub fn sizes_asked(&mut self, base: &mut (impl Base + ?Sized), memory: &(impl GameMemory + ?Sized), inputs_address: u64) -> [u64; 3] {
        self.counts.size_questions += 1;
        let sizes = shape_asked(memory, inputs_address).and_then(|shape| self.sizes_of(base, &shape));
        match sizes {
            Ok(sizes) => sizes_told(sizes),
            Err(refusal) => {
                self.counts.refused[refusal.index()] += 1;
                [0; 3]
            }
        }
    }

    pub(super) fn sizes_of(&mut self, base: &mut (impl Base + ?Sized), shape: &StructureShape) -> Result<StructureSizes, Refusal> {
        if let Some(sizes) = self.sizes.get(shape) {
            return Ok(*sizes);
        }
        if !shape.is_within_bounds() {
            return Err(Refusal::TooMany);
        }
        let sizes = base.sizes_of(shape).ok_or(Refusal::NoMemory)?;
        if self.sizes.len() >= MOST_SIZES_REMEMBERED {
            self.sizes.clear();
        }
        self.sizes.insert(shape.clone(), sizes);
        Ok(sizes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::rays::builder_formats::written;

    use crate::rays::written_down::*;

    #[test]
    fn the_sizes_told_are_the_devices_in_the_games_steps_and_zeros_for_what_is_not_built() {
        let (mut rays, mut base) = started();
        let mut memory = scene();
        memory.put(0x100, written::inputs(1, 0, 2, 0, 0x2000));
        memory.put(0x200, written::inputs(0, 0, 100, 0, 0x9000));
        memory.put(0x300, written::inputs(1, 0, 0, 0, 0x2000));
        // Four triangles and one for the geometry without: five.
        assert_eq!(rays.sizes_asked(&mut base, &memory, 0x100), [1536, 305, 100]);
        assert_eq!(
            rays.sizes_asked(&mut base, &memory, 0x200),
            [(1000u64 + 100 * 128).next_multiple_of(256), 428, 100]
        );
        assert_eq!(rays.sizes_asked(&mut base, &memory, 0x300), [0; 3]);
        assert_eq!(rays.sizes_asked(&mut base, &memory, 0x400), [0; 3]);
        assert_eq!(rays.counts().refused[Refusal::NoGeometry.index()], 1);
        assert_eq!(rays.counts().refused[Refusal::Unreadable.index()], 1);
    }
}
