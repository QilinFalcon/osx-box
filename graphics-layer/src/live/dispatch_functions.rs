//! Routes the seam of a kind's dispatch function (the one given its counts, or one whose
//! counts the GPU reads from a record): every dispatch is a command of a list of the layer's
//! (`super::compute_pass`), or is left out and counted there. The game's own function never
//! runs: the list it would ask has no method for a dispatch.
use super::answering::LocatedGame;
use super::compute_pass::{ComputePass, NotAPass, pass_reports};
use super::host::HostServices;
use super::records_copied_by_the_layer::RecordLies;
use crate::compute::dispatch::DispatchCounts;
use crate::pass::bound::ResourceObject;
use crate::platform::place_in_a_list::PlaceInAList;
use crate::reading::counts_record::{self, RecordPlaces, SharedRecords, counts_record, shared_record};
use crate::report::StageReport;
use crate::sga::ContextKind;
use crate::takeover::Seam;
use std::sync::OnceLock;

/// The three dispatch functions of a context, by how they are told their counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DispatchForm {
    CountsGiven,
    /// In a record in a buffer of sga the call names.
    CountsInRecord,
    /// In a record in the one buffer of records the game fills itself on the CPU each frame,
    /// named by the record's address.
    CountsInSharedRecord,
}

impl DispatchForm {
    pub const ALL: [DispatchForm; 3] = [
        DispatchForm::CountsGiven,
        DispatchForm::CountsInRecord,
        DispatchForm::CountsInSharedRecord,
    ];

    /// The name of the form's seam (of the graphics kind).
    pub const fn seam_name(self) -> &'static str {
        match self {
            DispatchForm::CountsGiven => "dispatch",
            DispatchForm::CountsInRecord => "dispatch_indirect_a",
            DispatchForm::CountsInSharedRecord => "dispatch_indirect_b",
        }
    }
}

/// What reading the arguments of a form's function takes. The functions are, by form:
/// context and threadgroup counts along x, y and z; context, a buffer of sga and a place in
/// that buffer in bytes; and for a record in the shared buffer of records, the graphics
/// kind's context, an address in the buffer's memory and the record's place behind that
/// address in bytes, the async kind's context and the record's address.
#[derive(Clone, Copy)]
enum ArgumentReading {
    CountsGiven,
    CountsInRecord(RecordPlaces),
    CountsInSharedRecord { places: SharedRecords, image_base: usize },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotRouted {
    Pass(NotAPass),
    RecordPlaces(counts_record::PlacesError),
    /// The places of the game's code a dispatch left out is said with are not followed.
    Places(super::places_of_passes::NotFollowed),
    RoutedBefore,
}

struct RoutedDispatch {
    pass: ComputePass,
    reading: ArgumentReading,
}

/// One per form and kind of context.
static ROUTED_DISPATCHES: [OnceLock<RoutedDispatch>; DispatchForm::ALL.len() * ContextKind::ALL.len()] =
    [const { OnceLock::new() }; DispatchForm::ALL.len() * ContextKind::ALL.len()];

fn routed_dispatch(form: DispatchForm, kind: ContextKind) -> &'static OnceLock<RoutedDispatch> {
    &ROUTED_DISPATCHES[form as usize * ContextKind::ALL.len() + kind as usize]
}

/// What the game's call says about its counts.
///
/// # Safety
/// For counts in a record, `buffer` must be the live buffer of sga the game passed.
unsafe fn counts_of_call(reading: &ArgumentReading, call: &DispatchCall) -> DispatchCounts {
    match (reading, call) {
        (ArgumentReading::CountsInRecord(places), DispatchCall::CountsInRecord { buffer, byte_offset }) => {
            // SAFETY: passed on from the caller.
            DispatchCounts::InRecord(unsafe { counts_record(places, *buffer, *byte_offset) })
        }
        (ArgumentReading::CountsInSharedRecord { places, image_base }, DispatchCall::CountsInSharedRecord { address, place_behind_it }) => {
            // SAFETY: the places are read from the image mapped at this base.
            DispatchCounts::InRecord(unsafe { shared_record(places, *image_base, address.wrapping_add(*place_behind_it as usize)) })
        }
        (ArgumentReading::CountsGiven, DispatchCall::CountsGiven(counts)) => DispatchCounts::Given(*counts),
        _ => unreachable!("each seam is routed to its own form"),
    }
}

/// The arguments the game called one of the dispatch functions with, after the context.
#[derive(Clone, Copy)]
enum DispatchCall {
    CountsGiven([u32; 3]),
    CountsInRecord {
        buffer: usize,
        byte_offset: u32,
    },
    /// The record stands `place_behind_it` bytes behind `address` in the shared buffer's memory.
    CountsInSharedRecord {
        address: usize,
        place_behind_it: u32,
    },
}

/// Where the record of the call lies in the game's memory; nothing for given counts.
fn record_of_call(call: &DispatchCall) -> Option<RecordLies> {
    const RECORD_BYTE_COUNT: u32 = 12;
    match *call {
        DispatchCall::CountsGiven(_) => None,
        DispatchCall::CountsInRecord { buffer, byte_offset } => Some(RecordLies::InABufferOfSga {
            buffer: ResourceObject(buffer),
            byte_offset,
        }),
        DispatchCall::CountsInSharedRecord { address, place_behind_it } => Some(RecordLies::AtAnAddress {
            address: address.wrapping_add(place_behind_it as usize) as u64,
            byte_count: RECORD_BYTE_COUNT,
        }),
    }
}

thread_local! {
    /// The dispatches this thread records now are left out: see `leave_out_while`.
    static LEFT_OUT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// How many dispatches were left out so far.
pub static DISPATCHES_LEFT_OUT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// What `record` makes the game record on this thread goes in without its compute dispatches:
/// states, waits and what the game notes for itself stay as they are, the GPU does none of the
/// work. For work whose results nothing in the frame takes.
pub fn leave_out_while<R>(record: impl FnOnce() -> R) -> R {
    let before = LEFT_OUT.replace(true);
    let result = record();
    LEFT_OUT.set(before);
    result
}

fn dispatch(form: DispatchForm, kind: ContextKind, context: usize, call: DispatchCall) {
    if LEFT_OUT.get() {
        DISPATCHES_LEFT_OUT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        return;
    }
    // Read before anything of the game is called: an inner function's gate notes its own.
    let place = super::places_of_passes::where_the_call_returns_to();
    let routed = routed_dispatch(form, kind)
        .get()
        .expect("the seam is routed here only after this was set");
    // SAFETY (both): the game calls this in place of its function, on the thread that
    // records into this context, with the buffer it passed; discovery read the places
    // from this image.
    let counts = unsafe { counts_of_call(&routed.reading, &call) };
    unsafe { routed.pass.dispatch(context, counts, record_of_call(&call), place) };
}

extern "system" fn graphics_dispatch(context: usize, x: u32, y: u32, z: u32) {
    dispatch(
        DispatchForm::CountsGiven,
        ContextKind::Graphics,
        context,
        DispatchCall::CountsGiven([x, y, z]),
    );
}

extern "system" fn async_dispatch(context: usize, x: u32, y: u32, z: u32) {
    dispatch(
        DispatchForm::CountsGiven,
        ContextKind::Async,
        context,
        DispatchCall::CountsGiven([x, y, z]),
    );
}

extern "system" fn graphics_dispatch_of_record(context: usize, buffer: usize, byte_offset: u32) {
    let call = DispatchCall::CountsInRecord { buffer, byte_offset };
    dispatch(DispatchForm::CountsInRecord, ContextKind::Graphics, context, call);
}

extern "system" fn async_dispatch_of_record(context: usize, buffer: usize, byte_offset: u32) {
    let call = DispatchCall::CountsInRecord { buffer, byte_offset };
    dispatch(DispatchForm::CountsInRecord, ContextKind::Async, context, call);
}

extern "system" fn graphics_dispatch_of_shared_record(context: usize, address: usize, place_behind_it: u32) {
    let call = DispatchCall::CountsInSharedRecord { address, place_behind_it };
    dispatch(DispatchForm::CountsInSharedRecord, ContextKind::Graphics, context, call);
}

extern "system" fn async_dispatch_of_shared_record(context: usize, address: usize) {
    let call = DispatchCall::CountsInSharedRecord {
        address,
        place_behind_it: 0,
    };
    dispatch(DispatchForm::CountsInSharedRecord, ContextKind::Async, context, call);
}

/// Routes the seam of one kind's dispatch function. On an error nothing is routed.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of this kind's dispatch function in it.
pub unsafe fn route_dispatch(
    form: DispatchForm,
    kind: ContextKind,
    game: &LocatedGame<'_>,
    seam: &Seam,
    host: &HostServices,
    lists: &'static dyn PlaceInAList,
) -> Result<(), NotRouted> {
    let field_of = |field: &'static str| game.field(&kind.name_of_its_own(field));
    let reading = match form {
        DispatchForm::CountsGiven => ArgumentReading::CountsGiven,
        DispatchForm::CountsInRecord => {
            ArgumentReading::CountsInRecord(RecordPlaces::from_fields(field_of).map_err(NotRouted::RecordPlaces)?)
        }
        DispatchForm::CountsInSharedRecord => ArgumentReading::CountsInSharedRecord {
            // One buffer for both kinds of context: its two words have one name.
            places: SharedRecords::from_fields(|field| game.field(field)).map_err(NotRouted::RecordPlaces)?,
            image_base: game.base,
        },
    };
    // A dispatch left out is said with its place.
    super::places_of_passes::follow(game).map_err(NotRouted::Places)?;
    // SAFETY: passed on from the caller.
    let pass = unsafe { ComputePass::new(kind, game, host, lists) }.map_err(NotRouted::Pass)?;
    let routed = RoutedDispatch { pass, reading };
    routed_dispatch(form, kind).set(routed).map_err(|_| NotRouted::RoutedBefore)?;
    let replacement = match (form, kind) {
        (DispatchForm::CountsGiven, ContextKind::Graphics) => graphics_dispatch as *const (),
        (DispatchForm::CountsGiven, ContextKind::Async) => async_dispatch as *const (),
        (DispatchForm::CountsInRecord, ContextKind::Graphics) => graphics_dispatch_of_record as *const (),
        (DispatchForm::CountsInRecord, ContextKind::Async) => async_dispatch_of_record as *const (),
        (DispatchForm::CountsInSharedRecord, ContextKind::Graphics) => graphics_dispatch_of_shared_record as *const (),
        (DispatchForm::CountsInSharedRecord, ContextKind::Async) => async_dispatch_of_shared_record as *const (),
    };
    seam.route_to(replacement as usize);
    Ok(())
}

/// What the dispatches as passes of the layer have done.
pub fn dispatch_reports() -> Vec<StageReport> {
    pass_reports()
}
