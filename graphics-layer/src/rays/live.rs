//! The ray structures of the running game: one `Rays` over the base, behind the calls the
//! game makes into the console's builder and the addresses its tracing programs are given.
//!
//! The builder is an object of the console's that the game makes once (24 bytes of the game's
//! own memory, which it also frees) and hands to seven imported functions. Read in the image:
//! the game keeps the object's address in one place and every use of that place hands it to
//! one of the seven; it reads no field and no method table of it. So the constructor, the
//! destructor and the switch for the width of the builder's sort keys have nothing to do, and
//! whoever stands at the imports answers them with nothing (the constructor gives back the
//! address it was given, as a constructor does). That is read in the one build that exists
//! and has not been watched in the running game.
//!
//! Order of locks: the lock here is taken first, the base's and the heap of views' inside it.
//! Neither may call back into this file while it holds a lock of its own.
use super::base::{Base, ListOfTheGame};
use super::builder::{RayCounts, Rays, UpdateOfNothing};
use super::builder_formats::CopyMode;
use super::instances::ShownToPrograms;
use super::memory::{GameMemory, GameRange};
use super::refusal::Refusal;
use super::sizes::{SCRATCH_STEP_BYTE_COUNT, STRUCTURE_STEP_BYTE_COUNT};
use super::without_rays::WithoutRays;
use crate::pass::argument_bytes::{RayAddressAsked, RaysForLists, ViewInATable};
use crate::pass::host::ListObject;
use crate::report::{StageReport, count_name_kept_once};
use graphics_layer_metal::GpuAddress;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError, RwLock};

/// All triangles of all bottom levels, 36 bytes each. The host's own runs of this game peaked
/// at 276 MiB in the city and about 360 MiB with the largest profile, in the same form
/// (its notes; not measured here). A bottom level that finds no room is refused and counted.
pub const POOL_BYTE_COUNT: u32 = 512 << 20;
/// The pool is the GPU's whole from its first use, so it is no larger than the game needs. As the smaller console
/// (`HOST_CONSOLE=s`) the game reached 109 MiB of it in the city (run memory-17, 30 Dec, the row "MiB of the pool of
/// triangles ever reached" of the layer's report): half is kept for it. `GRAPHICS_LAYER_RAY_POOL_MIB` says another size.
fn pool_byte_count() -> u32 {
    let asked = std::env::var("GRAPHICS_LAYER_RAY_POOL_MIB").ok().and_then(|value| value.parse::<u32>().ok());
    let as_the_smaller_console = std::env::var("HOST_CONSOLE").is_ok_and(|value| value == "s");
    match asked {
        Some(mib @ 16..=2048) => mib << 20,
        _ if as_the_smaller_console => POOL_BYTE_COUNT / 2,
        _ => POOL_BYTE_COUNT,
    }
}
/// What the builds of one call share. A build that needs more than all of it is refused and
/// counted; not measured in the running game.
pub const SCRATCH_BYTE_COUNT: u64 = 64 << 20;

/// The game address of the structure a view names, from whoever keeps the heap of views:
/// what the game said when it had the view's record made. Nothing for a view that names no
/// structure.
pub type StructureNamedBy = fn(ViewInATable) -> Option<u64>;

struct Live {
    rays: Rays,
    base: Box<dyn Base + Send>,
    memory: Box<dyn GameMemory + Send>,
    structure_named_by: StructureNamedBy,
    /// `Rays::changes_of_what_is_shown` when `SHOWN` was written last.
    changes_shown: Option<u64>,
}

/// What `address_of` answers from.
struct AddressesShown {
    to_programs: Option<ShownToPrograms>,
    pool_of_triangles: GpuAddress,
    structure_named_by: StructureNamedBy,
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);
/// Written under `LIVE` whenever it changes. The threads that record ask here: a build holds
/// `LIVE` for long.
static SHOWN: RwLock<Option<AddressesShown>> = RwLock::new(None);
/// Whether `LIVE` holds something, which is for good: every draw asks, and a build holds the
/// lock for long.
static THERE_ARE_STRUCTURES: AtomicBool = AtomicBool::new(false);
/// Who answers the calls while there are no structures, once the start has said so.
static WITHOUT_RAYS: OnceLock<Mutex<WithoutRays>> = OnceLock::new();

fn without_rays() -> Option<MutexGuard<'static, WithoutRays>> {
    WITHOUT_RAYS.get().map(|without| without.lock().unwrap_or_else(PoisonError::into_inner))
}

fn live() -> MutexGuard<'static, Option<Live>> {
    // A panic under the lock leaves the tables as they were between two calls of the base:
    // nothing half written is read from them, so the next call goes on.
    LIVE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Does `change` where the layer has ray structures, and shows the threads that record what
/// stands then before anybody else changes it.
fn changed(change: impl FnOnce(&mut Live)) {
    if let Some(live) = live().as_mut() {
        change(live);
        live.show();
    }
}

impl Live {
    fn show(&mut self) {
        let changes = Some(self.rays.changes_of_what_is_shown());
        if self.changes_shown == changes {
            return;
        }
        self.changes_shown = changes;
        *SHOWN.write().unwrap_or_else(PoisonError::into_inner) = Some(AddressesShown {
            to_programs: self.rays.shown_to_programs(),
            pool_of_triangles: self.rays.pool_of_triangles(),
            structure_named_by: self.structure_named_by,
        });
        crate::live::heap_of_views::write_again_the_slots_of_ray_structures();
    }
}

/// From now on the builder's calls make structures of the layer. False, and the layer has no
/// ray tracing, where the base gives no memory or the device builds no structures: the calls
/// then make nothing, and a program that traces is not staged.
pub fn turn_on(mut base: Box<dyn Base + Send>, memory: Box<dyn GameMemory + Send>, structure_named_by: StructureNamedBy) -> bool {
    let mut live = live();
    if live.is_none() {
        *live = Rays::new(&mut *base, pool_byte_count(), SCRATCH_BYTE_COUNT).map(|rays| Live {
            rays,
            base,
            memory,
            structure_named_by,
            changes_shown: None,
        });
    }
    if let Some(live) = live.as_mut() {
        live.show();
    }
    THERE_ARE_STRUCTURES.store(live.is_some(), Ordering::Release);
    live.is_some()
}

/// The layer makes no ray structures in this run: `without` answers the calls.
pub fn leave_out(without: WithoutRays) {
    // Said once, by the start; a second word would change nothing.
    let _ = WITHOUT_RAYS.set(Mutex::new(without));
}

/// The builder's calls, by what the game handed each. The host stands at the imports and
/// hands them on; nothing of the console's builder runs.
pub struct BuilderCalls {
    /// The three sizes the game is told for the inputs: structure, scratch of a build,
    /// scratch of an update. Zeros say "no structure".
    pub sizes: fn(inputs: u64) -> [u64; 3],
    pub build: fn(list: u64, count: u32, descriptions: u64),
    pub rehydrate: fn(list: u64, count: u32, descriptions: u64),
    pub copy: fn(list: u64, target: u64, source: u64, mode: u32),
    /// The game set memory aside for structures, and gave such memory back.
    pub memory_given: fn(address: u64, byte_count: u64),
    pub memory_given_back: fn(address: u64),
    /// The number of the name at an address, and the end of a record of the structure there
    /// (`Rays::record_ends`).
    pub number_of_the_name_at: fn(address: u64) -> u64,
    pub record_ends: fn(address: u64, let_go_as: Option<u64>),
}

pub const BUILDER_CALLS: BuilderCalls = BuilderCalls {
    sizes,
    build,
    rehydrate,
    copy,
    memory_given,
    memory_given_back,
    number_of_the_name_at,
    record_ends,
};

/// What the game is told before the start has said who answers: the least memory there is. It
/// takes memory for some structures without asking whether there is one, and stops the program
/// when it gets none (the unit cube of its start, +0x56abfa5).
const SIZES_WITHOUT_RAYS: [u64; 3] = [STRUCTURE_STEP_BYTE_COUNT, SCRATCH_STEP_BYTE_COUNT, SCRATCH_STEP_BYTE_COUNT];

fn sizes(inputs: u64) -> [u64; 3] {
    if let Some(mut without) = without_rays() {
        return without.sizes_asked(inputs);
    }
    let mut live = live();
    let Some(Live { rays, base, memory, .. }) = live.as_mut() else {
        return SIZES_WITHOUT_RAYS;
    };
    rays.sizes_asked(&mut **base, &**memory, inputs)
}

/// The game's list goes on with work of the builder. The dispatches in front of it are held by
/// their thread until something else follows them; they go into the list first, because a build
/// reads what they write: the vertices of everything that moves.
fn the_list_goes_on_with_the_builder(list: u64) {
    crate::live::compute_pass::put_in_what_this_thread_holds_for(ListObject(list as usize));
}

/// A call of the builder's, whose piece of work goes on only where another may join it.
fn called(call: impl FnOnce(&mut Live)) {
    changed(|live| {
        call(live);
        if !super::calls_that_belong_together::another_may_follow() {
            live.rays.piece_ends(&mut *live.base);
        }
    });
}

fn build(list: u64, count: u32, descriptions: u64) {
    if let Some(mut without) = without_rays() {
        return without.build_called();
    }
    the_list_goes_on_with_the_builder(list);
    called(|Live { rays, base, memory, .. }| rays.build_called(&mut **base, &**memory, ListOfTheGame(list), descriptions, count));
}

fn rehydrate(list: u64, count: u32, descriptions: u64) {
    if let Some(mut without) = without_rays() {
        return without.rehydrate_called();
    }
    the_list_goes_on_with_the_builder(list);
    called(|Live { rays, base, memory, .. }| rays.rehydrate_called(&mut **base, &**memory, ListOfTheGame(list), descriptions, count));
}

fn copy(list: u64, target: u64, source: u64, mode: u32) {
    if let Some(mut without) = without_rays() {
        return without.copy_called();
    }
    the_list_goes_on_with_the_builder(list);
    called(|Live { rays, base, .. }| rays.copy_called(&mut **base, ListOfTheGame(list), target, source, CopyMode::of_word(mode)));
}

/// The calls the game made one after the other are one piece of work, which ends here.
pub(super) fn piece_ends() {
    changed(|Live { rays, base, .. }| rays.piece_ends(&mut **base));
}

fn memory_given(address: u64, byte_count: u64) {
    changed(|Live { rays, .. }| rays.memory_given(GameRange { address, byte_count }));
}

fn memory_given_back(address: u64) {
    changed(|Live { rays, base, .. }| rays.memory_given_back(&mut **base, address));
}

fn number_of_the_name_at(address: u64) -> u64 {
    live().as_ref().map_or(0, |Live { rays, .. }| rays.number_of_the_name_at(address))
}

fn record_ends(address: u64, let_go_as: Option<u64>) {
    changed(|Live { rays, base, .. }| rays.record_ends(&mut **base, address, let_go_as));
}

/// The GPU has run more commits: structures and memory that waited for them go. Called by
/// whoever hears the queue, outside any lock of its own.
pub fn commits_finished() {
    changed(|Live { rays, base, .. }| rays.commits_finished(&mut **base));
}

fn address_of(asked: RayAddressAsked) -> Option<GpuAddress> {
    let shown = SHOWN.read().unwrap_or_else(PoisonError::into_inner);
    let shown = shown.as_ref()?;
    let of_the_view = |view: Option<ViewInATable>| Some(shown.to_programs.as_ref()?.at(view.and_then(shown.structure_named_by)));
    match asked {
        RayAddressAsked::HeaderOfTheTopLevel(view) => of_the_view(view).map(|shown| shown.header),
        RayAddressAsked::TrianglesOfTheInstances(view) => of_the_view(view).map(|shown| shown.pool_offsets),
        RayAddressAsked::PoolOfTriangles => Some(shown.pool_of_triangles),
    }
}

/// The header of the top level at the game's address `structure`, or of the one with nothing to
/// hit where none stands there; nothing while the layer has no ray structures.
pub fn header_of(structure: u64) -> Option<GpuAddress> {
    let shown = SHOWN.read().unwrap_or_else(PoisonError::into_inner);
    Some(shown.as_ref()?.to_programs.as_ref()?.at(Some(structure)).header)
}

/// What a list of the layer stages the arguments of a tracing program with; nothing while
/// the layer has no ray structures.
pub fn for_lists() -> Option<RaysForLists> {
    THERE_ARE_STRUCTURES.load(Ordering::Acquire).then_some(RaysForLists { address_of })
}

fn counts_in_words(counts: &RayCounts, structures: usize) -> Vec<(&'static str, u64)> {
    let mut rows = vec![
        ("questions for sizes", counts.size_questions),
        ("calls to build", counts.build_calls),
        ("calls to rehydrate", counts.rehydrate_calls),
        ("calls to copy", counts.copy_calls),
        ("bottom levels built", counts.bottom_levels_built),
        ("triangles built", counts.triangles_built),
        ("bottom levels built, of them loaded ready-made by the game", counts.bottom_levels_loaded),
        ("triangles built, of them loaded ready-made by the game", counts.triangles_loaded),
        ("bottom levels refitted", counts.bottom_levels_refitted),
        (
            "bottom levels built as the target of an update from another structure",
            counts.bottom_levels_built_as_the_target_of_an_update,
        ),
        ("top levels built", counts.top_levels_built),
        ("instances of the top levels built", counts.instances_built),
        ("top levels left as they are, of what they were built of last", counts.top_levels_left),
        ("instances of the top levels left", counts.instances_left),
        ("copies", counts.copies),
        ("compactions", counts.compactions),
        ("structures standing now", structures as u64),
        ("instances that named nothing built", counts.instances_naming_nothing),
        ("names kept past the end of an older record", counts.names_kept_past_an_older_record),
        ("ERROR: calls whose list the base did not know", counts.calls_without_a_list),
    ];
    rows.extend(Refusal::ALL.iter().map(|refusal| {
        (
            count_name_kept_once(format!("refused: {}", refusal.in_words())),
            counts.refused[refusal.index()],
        )
    }));
    rows
}

/// Nothing before the start has said whether there are ray structures.
pub fn report() -> Option<StageReport> {
    if let Some(without) = without_rays() {
        return Some(without.report());
    }
    let live = live();
    let Live { rays, .. } = live.as_ref()?;
    Some(StageReport {
        name: "ray structures of the layer".to_string(),
        counts: {
            let (reached, free) = rays.pool_reached_and_free();
            let mut rows = counts_in_words(&rays.counts(), rays.structures().count());
            rows.push(("MiB of the pool of triangles ever reached", reached >> 20));
            rows.push(("MiB of the pool of triangles free now", free >> 20));
            rows.push(("MiB of the pool of triangles with memory behind them", rays.pool_bytes_with_memory() >> 20));
            let (compacted, saved) = rays.compacted_unasked();
            rows.push(("bottom levels compacted without the game's asking", compacted));
            rows.push(("MiB that freed", saved));
            let (refitted, others) = rays.structures().mib_of_bottom_levels();
            rows.push(("MiB of bottom levels standing that may be refitted", refitted));
            rows.push(("MiB of bottom levels standing that are never refitted", others));
            rows.extend(rays.kept_in_words());
            rows.extend(rays.repeats_in_words());
            rows.extend(rays.inputs_keys_in_words());
            rows
        },
        first_difference: updates_of_nothing_in_words(rays.first_updates_of_nothing()),
    })
}

/// The first updates the layer had no structure for, each with its two addresses and
/// whether they lie in a block the game set aside for structures.
fn updates_of_nothing_in_words(first: &[UpdateOfNothing]) -> Option<String> {
    let block = |inside: bool| if inside { "in a block set aside" } else { "in no block set aside" };
    let cases: Vec<String> = first
        .iter()
        .map(|update| {
            format!(
                "target {:#x} ({}), source {:#x} ({})",
                update.target,
                block(update.target_in_a_block_set_aside),
                update.source,
                block(update.source_in_a_block_set_aside)
            )
        })
        .collect();
    (!cases.is_empty()).then(|| format!("the first updates of nothing standing: {}", cases.join("; ")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_count_and_every_refusal_has_a_row() {
        let mut counts = RayCounts::default();
        counts.refused[Refusal::PoolFull.index()] = 3;
        let rows = counts_in_words(&counts, 5);
        assert_eq!(rows.len(), 20 + Refusal::ALL.len());
        assert!(rows.contains(&("structures standing now", 5)));
        assert_eq!(rows.iter().filter(|(_, count)| *count == 3).count(), 1);
    }

    #[test]
    fn without_ray_structures_the_game_gets_the_least_memory_and_nothing_is_staged() {
        // No test turns the live structures on: they stay off for this process.
        assert_eq!((BUILDER_CALLS.sizes)(0x1000), SIZES_WITHOUT_RAYS);
        (BUILDER_CALLS.build)(1, 1, 0x1000);
        (BUILDER_CALLS.memory_given_back)(0x1000);
        assert!(for_lists().is_none());
        assert!(report().is_none());
    }
}
