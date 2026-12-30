//! The instances of the top levels as text, on request (`rays of the scene` beside the frame
//! book, to `<book>.rays`), for finding what rays are slow at: per instance its mask, options
//! and bottom level, the counts of its triangles and geometries, and its bounds as the top
//! level places it. Reads the pool as the CPU finds it at the call: the GPU may still be
//! making the triangles of a bottom level built in the same list. The triangles themselves go
//! to `<book>.pool`, up to the last one named.

use super::base::{LayerBuffer, ListOfTheGame};
use super::builder_formats::{Geometry, Instance};
use super::structures::{BottomLevel, Structures};
use super::triangle_copy::TriangleCopy;
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::fmt::Write as _;
use std::io::Write as _;
use std::sync::atomic::{AtomicU32, Ordering};

/// Top levels still to be written. A frame builds about four.
static WANTED: AtomicU32 = AtomicU32::new(0);
const TOP_LEVELS_OF_A_REQUEST: u32 = 6;

pub fn ask() {
    WANTED.store(TOP_LEVELS_OF_A_REQUEST, Ordering::Relaxed);
}

fn append(ending: &str, text: &str) -> bool {
    crate::frame_book::file_beside_the_book(ending).is_some_and(|file| {
        let opened = std::fs::OpenOptions::new().create(true).append(true).open(file);
        opened.and_then(|mut file| file.write_all(text.as_bytes())).is_ok()
    })
}

/// For the request `uses of memory`: a build, with the vertices it reads.
pub(super) fn a_bottom_level_is_built(list: ListOfTheGame, target: u64, described: &[Geometry]) {
    if crate::frame_book::uses::is_on() {
        let vertices: Vec<String> = described
            .iter()
            .map(|geometry| format!("{:#x}+{}", geometry.vertex_address, u64::from(geometry.vertex_count) * geometry.stride))
            .collect();
        crate::frame_book::uses::say(format_args!("build list {:#x} of {target:#x} from {}", list.0, vertices.join(" ")));
    }
}

#[derive(Clone, Copy)]
struct Bounds {
    low: [f32; 3],
    high: [f32; 3],
    corners_that_are_no_numbers: u32,
}

const NOTHING: Bounds = Bounds {
    low: [f32::INFINITY; 3],
    high: [f32::NEG_INFINITY; 3],
    corners_that_are_no_numbers: 0,
};

impl Bounds {
    fn hold(&mut self, corner: [f32; 3]) {
        if corner.iter().any(|number| !number.is_finite()) {
            self.corners_that_are_no_numbers += 1;
            return;
        }
        for axis in 0..3 {
            self.low[axis] = self.low[axis].min(corner[axis]);
            self.high[axis] = self.high[axis].max(corner[axis]);
        }
    }

    fn placed(&self, transform: &[u32; 12]) -> Self {
        let row = transform.map(f32::from_bits);
        let mut placed = Self {
            corners_that_are_no_numbers: self.corners_that_are_no_numbers,
            ..NOTHING
        };
        for corner in 0..8 {
            let at: [f32; 3] = std::array::from_fn(|axis| if corner >> axis & 1 == 0 { self.low[axis] } else { self.high[axis] });
            placed.hold(std::array::from_fn(|axis| {
                row[4 * axis] * at[0] + row[4 * axis + 1] * at[1] + row[4 * axis + 2] * at[2] + row[4 * axis + 3]
            }));
        }
        placed
    }
}

fn bounds_of(bottom: &BottomLevel, pool: &LayerBuffer) -> Bounds {
    let copy = TriangleCopy {
        geometries: bottom.geometries.clone(),
    };
    let first = u64::from(bottom.triangles.offset) + copy.triangles_at();
    let number = |index: u64| f32::from_bits(pool.u64_at(first + 4 * index).unwrap_or(0) as u32);
    let mut bounds = NOTHING;
    for corner in 0..3 * copy.triangle_count() {
        bounds.hold([number(3 * corner), number(3 * corner + 1), number(3 * corner + 2)]);
    }
    bounds
}

pub(super) fn a_top_level_is_built(
    target: u64,
    instances: &[Instance],
    structures: &Structures,
    pool: &LayerBuffer,
) {
    let Ok(left) = WANTED.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |wanted| wanted.checked_sub(1)) else {
        return;
    };
    let mut known = HashMap::default();
    let mut last_byte = 0;
    let mut text = format!("top level at {target:#x}, {} instances\n", instances.len());
    for (index, instance) in instances.iter().enumerate() {
        let Some(bottom) = structures.bottom_level_at(instance.bottom_level) else {
            let _ = writeln!(text, "{index} names nothing {:#x}", instance.bottom_level);
            continue;
        };
        last_byte = last_byte.max(u64::from(bottom.triangles.offset) + u64::from(bottom.triangles.byte_count));
        let bounds = known
            .entry(instance.bottom_level)
            .or_insert_with(|| bounds_of(bottom, pool))
            .placed(&instance.transform);
        let _ = writeln!(
            text,
            "{index} bottom {:#x} mask {:#x} options {} id {} contribution {} usage {} triangles {} geometries {} opaque {} low {:?} high {:?} no-numbers {} pool {} transform {:?}",
            instance.bottom_level,
            instance.mask,
            instance.options,
            instance.id,
            instance.contribution,
            bottom.usage.bits(),
            bottom.geometries.iter().map(|geometry| geometry.triangle_count).sum::<u32>(),
            bottom.geometries.len(),
            bottom.geometries.iter().filter(|geometry| geometry.is_opaque).count(),
            bounds.low,
            bounds.high,
            bounds.corners_that_are_no_numbers,
            bottom.triangles.offset,
            instance.transform.map(f32::from_bits),
        );
    }
    let written = append("rays", &text);
    if written
        && left == TOP_LEVELS_OF_A_REQUEST
        && let Some(file) = crate::frame_book::file_beside_the_book("pool")
    {
        // SAFETY: `last_byte` ends a range of the pool, which stays; bytes the GPU writes meanwhile come as they are.
        let _ = std::fs::write(file, unsafe {
            std::slice::from_raw_parts(pool.bytes.as_ptr(), last_byte.min(pool.byte_count) as usize)
        });
    }
}
