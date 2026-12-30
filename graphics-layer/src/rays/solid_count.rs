//! A count for one question (30 Dec): 40 ray queries of the game force every triangle to be a candidate
//! (masks 0x58 and 0x48 among them), and their programs then decide by a record of 116 bytes, found at
//! geometry + the instance's contribution. Could those queries obey the opaque flag the game set itself?
//! Only if every triangle the game calls opaque has a record that commits it whatever its facing:
//! flag 0x100 and none of 0x1000, 0x800, 0x3C000, 0x200. This counts that, with
//! `GRAPHICS_LAYER_RAYS_COUNT_SOLID=1`; nothing runs without it. It changes nothing.
use super::builder_formats::Instance;
use super::memory::GameMemory;
use super::structures::Structures;
use std::sync::atomic::{AtomicU64, Ordering};

const RECORD_BYTE_COUNT: u64 = 116;
const COMMITS_BOTH_FACINGS: u32 = 0x100;
const SOMETHING_ELSE: u32 = 0x1000 | 0x800 | 0x3C000 | 0x200;
const ALL_OPAQUE: u8 = 4;
const NONE_OPAQUE: u8 = 8;
const TOP_LEVELS_BETWEEN: u64 = 300;
const MOST_LINES: u64 = 40;

static ADDRESS: AtomicU64 = AtomicU64::new(0);
static BYTE_COUNT: AtomicU64 = AtomicU64::new(0);
static TOP_LEVELS: AtomicU64 = AtomicU64::new(0);
static LINES: AtomicU64 = AtomicU64::new(0);

pub fn wanted() -> bool {
    static WANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WANTED.get_or_init(|| std::env::var("GRAPHICS_LAYER_RAYS_COUNT_SOLID").is_ok_and(|said| said == "1"))
}

/// A view of structures of 116 bytes was said: the largest one is taken for the records.
pub fn a_view_of_structures(address: u64, structure_byte_count: u32, byte_count: u64) {
    if u64::from(structure_byte_count) != RECORD_BYTE_COUNT || address == 0 || !wanted() {
        return;
    }
    if byte_count > BYTE_COUNT.load(Ordering::Relaxed) {
        if BYTE_COUNT.swap(byte_count, Ordering::Relaxed) == 0 {
            eprintln!("layer: solid count: records of 116 bytes at {address:#x}, {byte_count} bytes");
        }
        ADDRESS.store(address, Ordering::Relaxed);
    }
}

#[derive(Default)]
struct Count {
    instances: u64,
    triangles: u64,
    opaque_and_solid: u64,
    opaque_not_solid: u64,
    not_opaque: u64,
    not_opaque_but_solid: u64,
    no_record: u64,
    flags_not_solid: Vec<u32>,
}

pub(super) fn a_top_level_is_built(memory: &(impl GameMemory + ?Sized), instances: &[Instance], structures: &Structures) {
    if !wanted() || TOP_LEVELS.fetch_add(1, Ordering::Relaxed) % TOP_LEVELS_BETWEEN != TOP_LEVELS_BETWEEN - 1 {
        return;
    }
    if LINES.fetch_add(1, Ordering::Relaxed) >= MOST_LINES {
        return;
    }
    let (address, byte_count) = (ADDRESS.load(Ordering::Relaxed), BYTE_COUNT.load(Ordering::Relaxed));
    if address == 0 {
        eprintln!("layer: solid count: no view of records of 116 bytes was said yet");
        return;
    }
    // Two words of each record, read once for the whole table (at most 64 MiB of it).
    let record_count = (byte_count / RECORD_BYTE_COUNT).min((64 << 20) / RECORD_BYTE_COUNT);
    let Some(bytes) = memory.bytes_at(address, (record_count * RECORD_BYTE_COUNT) as usize) else {
        eprintln!("layer: solid count: the records at {address:#x} cannot be read");
        return;
    };
    let flags_of = |record: u64| {
        (record < record_count).then(|| {
            let at = (record * RECORD_BYTE_COUNT) as usize;
            u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
        })
    };
    for mask in [0x58_u8, 0x48, 0xFF] {
        let mut count = Count::default();
        for instance in instances.iter().filter(|instance| instance.mask & mask != 0) {
            let Some(bottom) = structures.bottom_level_at(instance.bottom_level) else { continue };
            count.instances += 1;
            for (index, geometry) in bottom.geometries.iter().enumerate() {
                let triangles = u64::from(geometry.triangle_count);
                count.triangles += triangles;
                let opaque = instance.options & ALL_OPAQUE != 0 || (instance.options & NONE_OPAQUE == 0 && geometry.is_opaque);
                let Some(flags) = flags_of(u64::from(instance.contribution) + index as u64) else {
                    count.no_record += triangles;
                    continue;
                };
                let solid = flags & COMMITS_BOTH_FACINGS != 0 && flags & SOMETHING_ELSE == 0;
                match (opaque, solid) {
                    (true, true) => count.opaque_and_solid += triangles,
                    (true, false) => {
                        count.opaque_not_solid += triangles;
                        if count.flags_not_solid.len() < 8 && !count.flags_not_solid.contains(&flags) {
                            count.flags_not_solid.push(flags);
                        }
                    }
                    (false, true) => {
                        count.not_opaque += triangles;
                        count.not_opaque_but_solid += triangles;
                    }
                    (false, false) => count.not_opaque += triangles,
                }
            }
        }
        eprintln!(
            "layer: solid count: mask {mask:#x}: {} instances, {} triangles; opaque with a solid record {}, opaque WITHOUT {} (flags {:x?}), not opaque {} (of them a solid record {}), no record {}",
            count.instances,
            count.triangles,
            count.opaque_and_solid,
            count.opaque_not_solid,
            count.flags_not_solid,
            count.not_opaque,
            count.not_opaque_but_solid,
            count.no_record,
        );
    }
}
