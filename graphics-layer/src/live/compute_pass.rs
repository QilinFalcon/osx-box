//! A dispatch function of a context as a pass of the layer: the dispatch is read from the
//! context, translated, and recorded into a run of dispatches that reaches the host as one list
//! (`crate::pass`). Nothing is told to the game's list. Both functions are passes: the one
//! given its counts, and the one that names a record the GPU reads them from; their dispatches
//! go into the same runs.
//!
//! A record is named to the list as the game names it: the object of its buffer and a place in
//! it. Where the GPU finds it is not known here and stands in no list of ours; the host fills
//! it in when the list is submitted, with a copy of the record whose counts it has bounded
//! (`PassHost`, "Addresses" and "Records"). The record is not read here and its counts are not
//! known here: a dispatch of no threadgroups is the GPU's to find out. Since the host makes
//! the copy in front of the list, a dispatch from a record starts a run of its own.
//!
//! What the game's function does before its flush is done here as well (`super::games_context`:
//! a list is opened if the context has none, the noted changes are spread, the context's owner
//! is called back). The flush itself is not: what the context has bound is read whole at every
//! dispatch, and the run records what its own list does not have yet. The context's notes of
//! what its list still has to get are left as they are, since the game's list gets nothing from
//! here: a function of the game that runs later brings everything itself.
//!
//! Three things of the game's flush remain, each done with the game's own functions, none of
//! them the list's:
//! - a table of views is handed out and filled by the game's two functions for it, when the
//!   run holds none for the layout that still says what is bound;
//! - the barriers the context has gathered are sent by the game's own function, in front of
//!   the dispatch, where the game's flush sends them: what the thread holds of earlier work
//!   goes to the host first. They arrive at the list the game was given
//!   (`order_is_asked_on_this_thread`), as every barrier does whichever function of the game
//!   sends it, and the dispatch then waits for the ones before it in the run. A dispatch the
//!   game asked no order in front of does not wait: sga gathers a barrier for every change of
//!   a resource's state, and has functions of their own that order two writers where the state
//!   stays (`crate::sga::interface`, "orders two writers"), so where none came the game lets
//!   its dispatches run side by side.
//! - the owner's callback, which may bind more.
use super::answering::LocatedGame;
use super::games_context::{GamesContext, NotOwn};
use super::host::HostServices;
use super::left_out::LeftOut;
use super::writes_of_dispatches::Writes;
use super::records_copied_by_the_layer::{NoBytesOfTheRecord, RecordLies, three_counts_at};
use super::tables_made::{TableCame, TablesMade};
use super::written_depth_planes::records_of_planes;
use crate::compute::dispatch::{self, ProgramPlaces, bound_program};
use crate::pass::argument_bytes::{NotStaged, Staged, WordsOfTheCommand};
use crate::pass::bound::{BoundArguments, DispatchCounts, PipelineObject, ResourceObject};
use crate::pass::compute_run::{ComputeRun, CountsOfTheDispatch, NotRecorded};
use crate::pass::games_memory_for_the_gpu::{BytesRead, ReadAs};
use crate::pass::host::{ComputePipeline, ListObject, PassHost, UseOfMemory};
use crate::platform::place_in_a_list::PlaceInAList;
use crate::reading::arguments::{
    self, ArgumentPlaces, TableSource, TableSourcePlaces, layout_of_bank, read_bound_arguments_with_tables, table_sources,
};
use crate::reading::tables::{self, Bound, Category, TablePlaces, Writer, bound_in_slot, entries_of_layout};
use crate::report::StageReport;
use crate::report::tally::Tally;
use crate::sga::ContextKind;
use crate::translation::written_depth_planes::{PlaneAndNumbers, copies_back, copies_in};
use graphics_layer_metal::native_library::Work;
use graphics_layer_metal::render_pass::TextureHandle;
use std::cell::{Cell, RefCell};
use std::sync::OnceLock;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotAPass {
    Games(NotOwn),
    ProgramPlaces(dispatch::PlacesError),
    ArgumentPlaces(arguments::PlacesError),
    TablePlaces(tables::PlacesError),
    HostServesNoPasses,
}

/// What came of a dispatch the layer took.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Recorded {
    InAList,
    /// Given counts of no threadgroups in some direction: it runs nothing.
    NothingToRecord,
}

/// Why a dispatch was not recorded: it is left out, and counted by this reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WhyLeftOut {
    NoProgram,
    NoPipeline,
    ArgumentsNotExpressible,
    /// The counts are in a record no step of a list can read: the layer does not find the
    /// bytes of the record's buffer by address,
    BufferOfTheRecordNotFound,
    /// or the record is not whole inside its buffer or not at a multiple of four bytes,
    RecordNotPlaced,
    /// or it lies in no memory the layer has an address for.
    RecordInNoMemoryWithAnAddress,
    /// A view in its tables is written on a plane of depth, and the plane cannot be copied
    /// into the texture of numbers and back (`written_depth_planes` counts why).
    APlaneOfDepthNotCopied,
}

impl WhyLeftOut {
    /// As the report says it.
    const fn said(self) -> &'static str {
        match self {
            WhyLeftOut::NoProgram => "no program is bound",
            WhyLeftOut::NoPipeline => "the game's object holds no pipeline of the layer",
            WhyLeftOut::ArgumentsNotExpressible => "arguments not expressible",
            WhyLeftOut::BufferOfTheRecordNotFound => "the layer does not find the bytes of the record's buffer by address",
            WhyLeftOut::RecordNotPlaced => "the record is not whole inside its buffer, or not at a multiple of four bytes",
            WhyLeftOut::RecordInNoMemoryWithAnAddress => "the record is in no memory the layer has an address for",
            WhyLeftOut::APlaneOfDepthNotCopied => "a written plane of depth is not copied (`written_depth_planes` says why)",
        }
    }
}

const OUTCOME_NAMES: [&str; 16] = [
    "dispatches in lists of ours",
    "of them with counts in a record",
    "dispatches of no threadgroups (nothing to record)",
    "lists inserted",
    "inserted: other work was next for the list, or it waited or closed",
    "inserted: the list was full",
    "inserted: a draw or a kept pass of the layer is next on the thread",
    "tables made",
    "tables used again",
    "dispatches with gathered barriers, sent by the game's own function while the run goes on",
    "owner called back",
    "inserted: a dispatch for another list is next on the thread",
    "dispatches the game asked for order in front of",
    "of them behind writes into textures of the layer's own alone (the plain wait)",
    "dispatches that write into textures of the layer's own alone",
    "dispatches the layer has wait for the ones before them (the game asked for no order there)",
];
const IN_A_LIST: usize = 0;
const WITH_COUNTS_IN_A_RECORD: usize = 1;
const NO_THREADGROUPS: usize = 2;
const LISTS_INSERTED: usize = 3;
const WHY_NOTICE: usize = 4;
const WHY_FULL: usize = 5;
const WHY_THE_LAYER_DRAWS_NEXT: usize = 6;
const TABLES_MADE: usize = 7;
const TABLES_USED_AGAIN: usize = 8;
const BEHIND_BARRIERS: usize = 9;
const OWNER_CALLED_BACK: usize = 10;
const WHY_ANOTHER_LIST: usize = 11;
const ORDER_ASKED_IN_FRONT: usize = 12;
const ORDER_ASKED_BEHIND_OWN_TEXTURES: usize = 13;
const WRITES_OWN_TEXTURES_ONLY: usize = 14;
const ORDER_OF_THE_LAYER: usize = 15;

static DISPATCHES_LEFT_OUT: LeftOut = LeftOut::new();
static OUTCOMES: Tally<{ OUTCOME_NAMES.len() }> = Tally::new();
/// Where the runs go: the lists of the running game.
static LISTS: OnceLock<&'static dyn PlaceInAList> = OnceLock::new();

/// What the layer holds for one list of the game between two points where the host records:
/// the run of dispatches not inserted yet, and the tables made for it. The tables are good
/// only while that list stays open, which the host's notice ends.
struct OpenPass {
    list: ListObject,
    held: HeldRun,
    tables: TablesMade,
}

/// A run and where its work comes from.
#[derive(Default)]
struct HeldRun {
    run: ComputeRun,
    /// The place of its first dispatch, as the frame book says places.
    place: u64,
    /// What the dispatches of the run write, each with the place of its dispatch: gathered
    /// only while the frame book is asked for pictures.
    written: Vec<(u64, TextureHandle)>,
    /// The game's textures its dispatches write that the CPU reads: copied out behind them.
    read_by_the_cpu: Vec<ResourceObject>,
    /// What its dispatches since the last wait write.
    written_since_a_wait: Writes,
}

thread_local! {
    static OPEN: RefCell<Option<OpenPass>> = const { RefCell::new(None) };
    static ARGUMENT_BYTES: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    /// The game asked for order since the last dispatch recorded on this thread.
    static ORDER_IS_ASKED: Cell<bool> = const { Cell::new(false) };
}

/// The game sent a barrier to a list it records on this thread: the next dispatch waits for
/// the ones before it. Not told apart by list, which gives a wait too many where a thread
/// records two lists in turn and never one too few.
pub fn order_is_asked_on_this_thread() {
    ORDER_IS_ASKED.set(true);
}

fn insert(lists: &dyn PlaceInAList, list: ListObject, held: HeldRun, why: usize) {
    let HeldRun {
        mut run,
        place,
        written,
        read_by_the_cpu,
        written_since_a_wait: _,
    } = held;
    if run.is_empty() {
        return;
    }
    let copied_out: Vec<_> = read_by_the_cpu
        .into_iter()
        .filter_map(super::textures_the_cpu_reads::copied_out)
        .collect();
    for copied in &copied_out {
        run.copies_given_whole(&copied.commands);
    }
    let finished = run
        .finish()
        .list
        .from_the_place(place)
        .with_the_textures_its_programs_write(written);
    lists.put(list, Work::Compute(finished));
    for copied in copied_out {
        // SAFETY: a buffer made for the copies above and named by this one list, which is put;
        // the memory is the texture's, whose release is heard.
        unsafe { super::rows_read_back::keep(copied.texture, vec![copied.to_write]) };
    }
    OUTCOMES.record(LISTS_INSERTED);
    OUTCOMES.record(why);
}

/// The list goes on with something that is no command of the pass this thread holds for it, or
/// it closes: the pass goes in now, and the tables made for it are good no longer. Whether
/// there was one.
pub fn put_in_what_this_thread_holds_for(list: ListObject) -> bool {
    // A thread holds one thing at a time: a render pass, or a run of dispatches.
    if super::render_pass::insert_the_pass_held_for(list) {
        return true;
    }
    let held = OPEN.with_borrow_mut(|open| match open {
        Some(pass) if pass.list == list => open.take(),
        _ => None,
    });
    let (Some(pass), Some(lists)) = (held, LISTS.get()) else {
        return false;
    };
    insert(*lists, list, pass.held, WHY_NOTICE);
    true
}

/// A draw of the layer is next on this thread: a run of dispatches held here goes in first,
/// so that the two reach the host in the order the game asked for them.
pub(super) fn insert_the_run_this_thread_holds() {
    if let (Some(lists), Some(pass)) = (LISTS.get(), OPEN.take()) {
        insert(*lists, pass.list, pass.held, WHY_THE_LAYER_DRAWS_NEXT);
    }
}

/// A dispatch function of one kind of context as a pass.
pub struct ComputePass {
    games: GamesContext,
    program: ProgramPlaces,
    arguments: ArgumentPlaces,
    table_sources: TableSourcePlaces,
    tables: TablePlaces,
    host: &'static dyn PassHost,
}

impl ComputePass {
    /// # Safety
    /// `game` must be the running game's image with its code in place.
    pub unsafe fn new(
        kind: ContextKind,
        game: &LocatedGame<'_>,
        services: &HostServices,
        lists: &'static dyn PlaceInAList,
    ) -> Result<Self, NotAPass> {
        let host = services.pass_host.ok_or(NotAPass::HostServesNoPasses)?;
        let field_of = |field: &'static str| game.field(&kind.name_of_its_own(field));
        let pass = Self {
            // SAFETY: passed on from the caller.
            games: unsafe { GamesContext::new(kind, game) }.map_err(NotAPass::Games)?,
            program: ProgramPlaces::from_fields(field_of).map_err(NotAPass::ProgramPlaces)?,
            arguments: ArgumentPlaces::from_fields(field_of).map_err(NotAPass::ArgumentPlaces)?,
            table_sources: TableSourcePlaces::from_fields(field_of).map_err(NotAPass::ArgumentPlaces)?,
            tables: TablePlaces::from_fields(game.base, field_of).map_err(NotAPass::TablePlaces)?,
            host,
        };
        let _ = LISTS.set(lists);
        Ok(pass)
    }

    /// The pipeline object of the program bound in `context`, and the program.
    ///
    /// # Safety
    /// As `dispatch`.
    pub(super) unsafe fn bound_pipeline(&self, context: usize) -> Option<(usize, PipelineObject)> {
        // SAFETY: passed on from the caller.
        let predicted = unsafe { dispatch::predict(&self.program, context, DispatchCounts::Given([0; 3])) }?;
        // SAFETY: passed on from the caller.
        Some((unsafe { bound_program(&self.program, context) }, predicted.pipeline))
    }

    pub(super) fn pipeline_for_a_list(&self, object: PipelineObject) -> Result<ComputePipeline, WhyLeftOut> {
        crate::pipelines::compute_pipeline(self.host, object).map_err(|_| WhyLeftOut::NoPipeline)
    }

    /// The game's dispatch function as a command of a pass. A dispatch that cannot be
    /// recorded is left out and counted by its reason, with `place`: where the game's call
    /// returns to. The game's own function does not run.
    ///
    /// The game's function for counts in a record does before its flush what the one for given
    /// counts does; one kind's also sends the barriers the context has gathered first, and
    /// the flush of both sends them. Here they are sent in front of every dispatch recorded.
    ///
    /// # Safety
    /// `context` must be a live context of this kind, on the thread that records into it, in
    /// the image discovery ran on.
    pub unsafe fn dispatch(&self, context: usize, counts: DispatchCounts, record: Option<RecordLies>, place: Option<usize>) {
        // SAFETY (the calls of the game's functions and the reads below): the caller's live
        // context; each function is called as the game's own dispatch function calls it.
        let result = unsafe {
            let games = &self.games;
            games.list_opened_if_none(context);
            if let Some(spread) = games.spread() {
                spread.carry_out(context);
            }
            let changed = games.compute_changes(context);
            if games.owner_is_called_back_for(context, changed) {
                OUTCOMES.record(OWNER_CALLED_BACK);
                games.call_the_owner_back(context, changed);
            }
            let list = ListObject(games.list_opened_if_none(context));
            self.record(context, list, counts, record, place)
        };
        match result {
            Ok(Recorded::InAList) => {
                OUTCOMES.record(IN_A_LIST);
                if matches!(counts, DispatchCounts::InRecord(_)) {
                    OUTCOMES.record(WITH_COUNTS_IN_A_RECORD);
                }
            }
            Ok(Recorded::NothingToRecord) => {
                OUTCOMES.record(IN_A_LIST);
                OUTCOMES.record(NO_THREADGROUPS);
            }
            Err(why) => DISPATCHES_LEFT_OUT.count(&why.said(), place),
        }
    }

    /// # Safety
    /// As `dispatch`, with `list` the list `context` has open.
    unsafe fn record(
        &self,
        context: usize,
        list: ListObject,
        counts: DispatchCounts,
        record: Option<RecordLies>,
        place: Option<usize>,
    ) -> Result<Recorded, WhyLeftOut> {
        // SAFETY: passed on from the caller.
        let (program, object) = unsafe { self.bound_pipeline(context) }.ok_or(WhyLeftOut::NoProgram)?;
        let pipeline = self.pipeline_for_a_list(object)?;
        if matches!(counts, DispatchCounts::Given(threadgroup_counts) if threadgroup_counts.contains(&0)) {
            return Ok(Recorded::NothingToRecord);
        }
        // SAFETY (the three): passed on from the caller; views the context holds.
        let (views, shown) = unsafe { written_views_of(&self.arguments, &self.table_sources, &self.tables, context, program) };
        let planes = unsafe { super::written_depth_planes::planes_of_a_dispatch(&views, &records_of_planes(&shown)) }
            .map_err(|_| WhyLeftOut::APlaneOfDepthNotCopied)?;
        let written = match crate::frame_book::pictures_of_the_run::is_asked_or_on() {
            true => unsafe { super::textures_dispatches_write::textures_of(&views, &shown) },
            false => Vec::new(),
        };
        // SAFETY: views the context holds, as above.
        let read_by_the_cpu =
            super::textures_the_cpu_reads::written_through(|| unsafe { super::textures_dispatches_write::numbers_of(&views, &shown) });
        let mut pass = self.open_pass_of(list);
        // SAFETY: passed on from the caller; the context has `list` open.
        unsafe { self.send_the_gathered_barriers(context) };
        // SAFETY: passed on from the caller: the buffer of the record is alive.
        let counts = unsafe { self.counts_for_the_list(counts, record) };
        let place = place.map_or(0, super::places_of_passes::word_of_the_place_at);
        if crate::frame_book::marked::follows() {
            crate::frame_book::marked::this_thread_records_at(place);
        }
        let recorded = counts.and_then(|counts| {
            // SAFETY: passed on from the caller.
            let (bound, mut writes) = unsafe { self.bound_with_tables_of(&mut pass, context, program) };
            let used = crate::pipelines::memory_use_of_a_compute_pipeline(self.host, object);
            if !used.not_known {
                let changes_what_stands = |of: UseOfMemory| of.atomics_that_count || of.atomics_that_repeat;
                writes.of_a_program_that([used.textures, used.buffers].map(UseOfMemory::writes), [used.textures, used.buffers].map(changes_what_stands));
            }
            let waits = ORDER_IS_ASKED.get();
            // Asked only while it can still make a wait of the run a plain one.
            // SAFETY: passed on from the caller.
            let own_textures_only = !pass.held.run.has_written_at_other_addresses()
                && unsafe { writes_own_textures_only(&self.arguments, &self.table_sources, &self.tables, context, program) };
            let recorded = ARGUMENT_BYTES
                .with_borrow_mut(|bytes| self.record_with(&mut pass, object, &pipeline, &bound, bytes, counts, &planes, own_textures_only, writes));
            if recorded.is_ok() && crate::frame_book::uses::is_on() {
                // SAFETY: passed on from the caller.
                let written = unsafe { self.places_written_through(context, program) };
                super::inputs_of_a_piece::uses_of_a_dispatch(list.0 as u64, place, object, &bound, waits, &written);
            }
            if recorded.is_ok() && crate::frame_book::inputs::is_on() {
                super::inputs_of_a_piece::recorded(place, "dispatch", object, &bound);
            }
            recorded
        });
        if recorded.is_ok() {
            if pass.held.place == 0 {
                pass.held.place = place;
            }
            for texture in read_by_the_cpu {
                if !pass.held.read_by_the_cpu.contains(&texture) {
                    pass.held.read_by_the_cpu.push(texture);
                }
            }
            for texture in written {
                if !pass.held.written.contains(&(place, texture)) {
                    pass.held.written.push((place, texture));
                }
            }
        }
        OPEN.set(Some(pass));
        recorded.map(|()| Recorded::InAList)
    }

    /// The barriers `context` has gathered are sent as the game's flush sends them, for the
    /// game's own books, and the run goes on: the dispatch they stand in front of waits for all
    /// the run did before it, which says at least as much as any barrier of the game.
    ///
    /// # Safety
    /// As `dispatch`, with `list` open for `context` and its run taken out of its place.
    unsafe fn send_the_gathered_barriers(&self, context: usize) {
        // SAFETY: passed on from the caller.
        if unsafe { self.games.gathered_barriers(context) }.is_none() {
            return;
        }
        OUTCOMES.record(BEHIND_BARRIERS);
        // SAFETY: passed on from the caller; the function is called as the game's flush calls it.
        unsafe { self.games.send_gathered_barriers(context) };
    }

    /// The counts as a run takes them. A record is copied by a step of the run, which reads
    /// it at the layer's own address (`lies`: where the call said it is); a record the layer
    /// has no address for is left out, by reason.
    ///
    /// # Safety
    /// A buffer of sga named by `lies` must be alive.
    unsafe fn counts_for_the_list(&self, counts: DispatchCounts, lies: Option<RecordLies>) -> Result<CountsOfTheDispatch, WhyLeftOut> {
        let lies = match counts {
            DispatchCounts::Given(threadgroup_counts) => return Ok(CountsOfTheDispatch::Given(threadgroup_counts)),
            DispatchCounts::InRecord(_) => lies.ok_or(WhyLeftOut::BufferOfTheRecordNotFound)?,
        };
        // SAFETY: passed on from the caller.
        let bytes = unsafe { three_counts_at(lies) }.map_err(|why| match why {
            NoBytesOfTheRecord::PlaceNotKnown => WhyLeftOut::BufferOfTheRecordNotFound,
            NoBytesOfTheRecord::NotPlaced => WhyLeftOut::RecordNotPlaced,
        })?;
        let read = BytesRead {
            bytes,
            read_as: ReadAs::ARecordOfAStep,
        };
        super::memory_of_the_game::addresses_for_lists()
            .address_of(read)
            .and_then(graphics_layer_metal::Address::filled)
            .map(CountsOfTheDispatch::InRecordCopiedByTheRun)
            .ok_or(WhyLeftOut::RecordInNoMemoryWithAnAddress)
    }

    /// The pass this thread holds for `list`, taken out of its place while a command is made.
    /// One held for another list is finished first.
    fn open_pass_of(&self, list: ListObject) -> OpenPass {
        super::render_pass::insert_the_pass_this_thread_holds();
        match OPEN.take() {
            Some(pass) if pass.list == list => pass,
            other => {
                if let (Some(other), Some(lists)) = (other, LISTS.get()) {
                    insert(*lists, other.list, other.held, WHY_ANOTHER_LIST);
                }
                OpenPass {
                    list,
                    held: HeldRun::default(),
                    tables: TablesMade::default(),
                }
            }
        }
    }

    /// Everything bound for `program`, with a table for each bank that takes one: the one other
    /// code prepared, one the pass holds that still says what is bound, or a new one.
    ///
    /// # Safety
    /// As `dispatch`, with `program` the program bound in `context`.
    unsafe fn bound_with_tables_of(&self, pass: &mut OpenPass, context: usize, program: usize) -> (BoundArguments, Writes) {
        // SAFETY (this and the reads and calls below): passed on from the caller; a layout is
        // one of the bound program's, and a table the pass holds was filled for its layout.
        let sources = unsafe { table_sources(&self.arguments, &self.table_sources, context, program) };
        let mut tables = Vec::with_capacity(sources.len());
        let mut writes = Writes::default();
        for (bank, source) in sources {
            let table = match source {
                TableSource::Prepared(prepared) => prepared,
                TableSource::OfLayout(layout) => match unsafe { pass.tables.table_of(&self.tables, &self.games, context, layout) } {
                    TableCame::UsedAgain(table) => {
                        OUTCOMES.record(TABLES_USED_AGAIN);
                        table
                    }
                    TableCame::Made(table) => {
                        OUTCOMES.record(TABLES_MADE);
                        table
                    }
                },
            };
            let (layout, filled_as) = match source {
                TableSource::Prepared(_) => (unsafe { layout_of_bank(&self.table_sources, program, bank) }, None),
                TableSource::OfLayout(layout) => (layout, Some(&self.tables)),
            };
            unsafe { super::heap_of_views::written_through_a_table(table, layout, filled_as, &mut writes) };
            tables.push((bank, table));
        }
        let table_of_bank = |bank: usize| tables.iter().find(|(of_bank, _)| *of_bank == bank).map_or(0, |(_, table)| *table);
        (unsafe { read_bound_arguments_with_tables(&self.arguments, context, program, table_of_bank) }, writes)
    }

    /// Of each table `program` takes, the places it writes through.
    ///
    /// # Safety
    /// As `bound_with_tables_of`.
    unsafe fn places_written_through(&self, context: usize, program: usize) -> Vec<Vec<u32>> {
        const RECORD_BYTE_COUNT: usize = 32;
        // SAFETY (the three): passed on from the caller; a layout is one of the program's.
        let sources = unsafe { table_sources(&self.arguments, &self.table_sources, context, program) };
        let written_in = |(bank, _)| {
            let layout = unsafe { layout_of_bank(&self.table_sources, program, bank) };
            unsafe { entries_of_layout(&self.tables, layout, Writer::Fill) }
                .filter(|entry| entry.category == Category::WrittenView)
                .map(|entry| (entry.byte_place_in_table / RECORD_BYTE_COUNT) as u32)
                .collect()
        };
        sources.into_iter().map(written_in).collect()
    }

    /// The argument bytes of a dispatch of `object` for what is bound, in `bytes`.
    pub(super) fn stage(&self, object: PipelineObject, bound: &BoundArguments, bytes: &mut Vec<u8>) -> Result<Staged, WhyLeftOut> {
        let heaps = super::heap_of_views::heaps_for_lists();
        let layout = crate::pipelines::layout_of_a_compute_pipeline(self.host, object);
        bytes.clear();
        crate::pass::argument_bytes::staged_arguments(layout.as_deref(), bound, WordsOfTheCommand::OF_NO_MASK, bytes, heaps).map_err(
            |why| match why {
                NotStaged::NoLayout => WhyLeftOut::NoPipeline,
                _ => WhyLeftOut::ArgumentsNotExpressible,
            },
        )
    }

    fn record_with(
        &self,
        pass: &mut OpenPass,
        object: PipelineObject,
        pipeline: &ComputePipeline,
        bound: &BoundArguments,
        bytes: &mut Vec<u8>,
        counts: CountsOfTheDispatch,
        planes: &[PlaneAndNumbers],
        writes_own_textures_only: bool,
        writes: Writes,
    ) -> Result<(), WhyLeftOut> {
        let list = pass.list;
        let staged = self.stage(object, bound, bytes)?;
        // On the console dispatches run in the order recorded, and the game counts on it where it asks for no
        // order: a dispatch waits for the ones before it where the order decides what is left in memory
        // (`super::writes_of_dispatches`). `GRAPHICS_LAYER_DISPATCHES_IN_ORDER`, to find such a place on another
        // Mac: `1` has every dispatch wait (18 ms of GPU time a frame on an M6), `0` only those the game asks
        // order in front of.
        static ORDER: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
        let order = *ORDER.get_or_init(|| match std::env::var("GRAPHICS_LAYER_DISPATCHES_IN_ORDER").as_deref() {
            Ok("1") => Some(true),
            Ok("0") => Some(false),
            _ => None,
        });
        let the_game_asks = ORDER_IS_ASKED.take();
        let program = object.0 as u64;
        let the_layer_asks = !the_game_asks && order.unwrap_or_else(|| writes.wait_for(program, &pass.held.written_since_a_wait));
        if the_game_asks {
            OUTCOMES.record(ORDER_ASKED_IN_FRONT);
            if !pass.held.run.is_empty() && !pass.held.run.has_written_at_other_addresses() {
                OUTCOMES.record(ORDER_ASKED_BEHIND_OWN_TEXTURES);
            }
            pass.held.run.later_dispatches_wait();
            pass.held.written_since_a_wait.clear();
        } else if the_layer_asks {
            if !pass.held.run.is_empty() {
                OUTCOMES.record(ORDER_OF_THE_LAYER);
            }
            pass.held.run.later_dispatches_run_after();
            pass.held.written_since_a_wait.clear();
        }
        pass.held.written_since_a_wait.take_in(program, &writes);
        // For one question (29 Dec, `docs/todo.md`: the shadow maps of local lights at night): how much of a plane
        // does a dispatch that writes one cover? `GRAPHICS_LAYER_SAY_DEPTH_DISPATCHES=1`, at most 60 lines.
        if !planes.is_empty() {
            static WANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            static SAID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
            if *WANTED.get_or_init(|| std::env::var("GRAPHICS_LAYER_SAY_DEPTH_DISPATCHES").is_ok_and(|said| said == "1"))
                && SAID.load(std::sync::atomic::Ordering::Relaxed) < 200
                && {
                    // Each pipeline with each size and count once.
                    static MET: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
                    let what = format!("{:?} {:?} {:?}", pipeline.handle, counts, planes.iter().map(|plane| plane.size).collect::<Vec<_>>());
                    let mut met = MET.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
                    !met.contains(&what) && {
                        met.push(what);
                        SAID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        true
                    }
                }
            {
                eprintln!(
                    "layer: depth dispatch: pipeline {:?} threads a group {:?} counts {:?} planes {:?}",
                    pipeline.handle,
                    pipeline.threads_per_threadgroup,
                    counts,
                    planes
                        .iter()
                        .map(|plane| (plane.size, plane.written.mip, plane.numbers_hold_the_plane, plane.nobody_reads_the_plane))
                        .collect::<Vec<_>>()
                );
            }
        }
        // A GAMBLE, off unless `GRAPHICS_LAYER_DEPTH_NO_COPY_IN_FRONT=1` (way 1 of a trial keeps the copies): the
        // copy in front is left out where the dispatch's threads cover the whole plane: one thread a texel in
        // rows and columns, one thread a block of two by two (run depth-say-2: CS_DepthCopy has 16 x 16 threads
        // in 32 x 32 groups on a plane of 1024 x 1024, and so for 512 and 2048), or one thread a texel along a
        // line. NOT PROVEN that such a program writes every texel: one that leaves texels out would get them
        // back from an older dispatch. The copy behind stays.
        let planes_without_the_copy;
        let planes = {
            static WANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            let covers = |plane: &PlaneAndNumbers| match counts {
                CountsOfTheDispatch::Given(groups) => {
                    let threads = pipeline.threads_per_threadgroup;
                    let (columns, rows) = (u64::from(groups[0]) * u64::from(threads[0]), u64::from(groups[1]) * u64::from(threads[1]));
                    let (width, height) = (u64::from(plane.size[0]), u64::from(plane.size[1]));
                    groups[2] == 1
                        && threads[2] == 1
                        // Not the program of 64 threads in a line (168 x 95 groups on two planes of 1344 x 756):
                        // groups of a line are the shape of work on lists, which may leave texels out. It had
                        // this rule until 29 Dec 23:40 (build host-lights-depth-4 still has it).
                        && ((columns >= width && rows >= height)
                            // Two by two a thread only in groups of 16 x 16: CS_DepthCopy, read in the console's
                            // code (docs/textures/texture-memory.md): it stores every block it covers and never
                            // reads what it writes. The programs of 8 x 8 on 1344 x 756 (material tiles and masks)
                            // READ what they write, so they need the copy.
                            || (threads[0] == 16
                                && threads[1] == 16
                                && 2 * columns >= width
                                && 2 * rows >= height
                                && columns < width
                                && rows < height))
                }
                CountsOfTheDispatch::InRecordCopiedByTheRun(_) => false,
            };
            if !planes.is_empty()
                && *WANTED.get_or_init(|| std::env::var("GRAPHICS_LAYER_DEPTH_NO_COPY_IN_FRONT").is_ok_and(|said| said == "1"))
                && crate::frame_book::trial::way() != 1
            {
                planes_without_the_copy = planes
                    .iter()
                    .map(|plane| PlaneAndNumbers {
                        numbers_hold_the_plane: plane.numbers_hold_the_plane || covers(plane),
                        ..*plane
                    })
                    .collect::<Vec<_>>();
                &planes_without_the_copy[..]
            } else {
                planes
            }
        };
        // EXACT, but not run yet, so off unless `GRAPHICS_LAYER_DEPTH_SAME_PLANE_AGAIN=1` (way 1 of a trial keeps
        // the copy): a plane whose copy back was the last thing this run recorded is in its numbers already, so
        // the copy in front of the next dispatch that writes it would copy the same bytes. (The programs of the
        // material tiles and masks follow each other on 1344 x 756 every frame.)
        let key_of = |plane: &PlaneAndNumbers| {
            (plane.plane_texture, plane.numbers, plane.written.mip, plane.written.first_layer, plane.written.layer_count)
        };
        let planes_held_already;
        let planes = {
            static WANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            if !planes.is_empty()
                && *WANTED.get_or_init(|| std::env::var("GRAPHICS_LAYER_DEPTH_SAME_PLANE_AGAIN").is_ok_and(|said| said == "1"))
                && crate::frame_book::trial::way() != 1
                && planes.iter().any(|plane| !plane.numbers_hold_the_plane && pass.held.run.was_just_copied_back(&key_of(plane)))
            {
                planes_held_already = planes
                    .iter()
                    .map(|plane| PlaneAndNumbers {
                        numbers_hold_the_plane: plane.numbers_hold_the_plane || pass.held.run.was_just_copied_back(&key_of(plane)),
                        ..*plane
                    })
                    .collect::<Vec<_>>();
                &planes_held_already[..]
            } else {
                planes
            }
        };
        let copied_back: Vec<_> = planes.iter().filter(|plane| !plane.nobody_reads_the_plane).map(key_of).collect();
        // The planes of depth the dispatch writes go into their textures of numbers in front
        // of it and come back behind it. Where the run is full the copies in front stay in
        // it, which changes no plane, and are made again in the next.
        pass.held.run.copies_given_whole(&copies_in(planes));
        if writes_own_textures_only {
            OUTCOMES.record(WRITES_OWN_TEXTURES_ONLY);
            pass.held.run.the_next_dispatch_writes_own_textures_only();
        }
        // A GAMBLE, off unless `GRAPHICS_LAYER_DEPTH_COPIES_BACK_TOGETHER=1` (way 1 of a trial keeps the order):
        // the copies behind dispatches of one pipeline that write other planes each are given together behind
        // the last. NOT PROVEN that none of them reads a plane one before it wrote: it would read it old.
        let together = {
            static WANTED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
            !planes.is_empty()
                && *WANTED.get_or_init(|| std::env::var("GRAPHICS_LAYER_DEPTH_COPIES_BACK_TOGETHER").is_ok_and(|said| said == "1"))
                && crate::frame_book::trial::way() != 1
                && copies_in(planes).is_empty()
        };
        let plane_textures: Vec<_> = planes.iter().map(|plane| plane.plane_texture).collect();
        if together {
            pass.held.run.the_next_dispatch_may_stand_in_front(pipeline.handle, &plane_textures);
        }
        let why_the_run_ends = match pass.held.run.dispatch(pipeline, staged, bytes, counts) {
            Ok(()) => {
                match together {
                    true => pass.held.run.copies_back_may_wait(pipeline.handle, &plane_textures, &copies_back(planes)),
                    false => {
                        pass.held.run.copies_given_whole(&copies_back(planes));
                        pass.held.run.these_were_just_copied_back(copied_back);
                    }
                }
                return Ok(());
            }
            Err(NotRecorded::RunIsFull) => WHY_FULL,
        };
        // The dispatch starts a run of its own. What was staged for it went with the refused
        // dispatch, so the bytes are made again.
        if let Some(lists) = LISTS.get() {
            insert(*lists, list, std::mem::take(&mut pass.held), why_the_run_ends);
        }
        pass.held.written_since_a_wait.take_in(object.0 as u64, &writes);
        let staged = self.stage(object, bound, bytes)?;
        pass.held.run.copies_given_whole(&copies_in(planes));
        pass.held
            .run
            .dispatch(pipeline, staged, bytes, counts)
            .map_err(|_| WhyLeftOut::ArgumentsNotExpressible)?;
        pass.held.run.copies_given_whole(&copies_back(planes));
        pass.held.run.these_were_just_copied_back(copied_back);
        Ok(())
    }
}

/// The views `program` writes through in the tables of `context`: the views in the context's
/// slots for a table made from a layout, and whose textures the heap of views shows in the
/// written slots of a table other code prepared, by owner and the owner's number.
///
/// # Safety
/// `context` must be a live context of the kind the places are of, on the thread that
/// records into it, with `program` bound.
pub(super) unsafe fn written_views_of(
    arguments: &ArgumentPlaces,
    table_sources_places: &TableSourcePlaces,
    tables: &TablePlaces,
    context: usize,
    program: usize,
) -> (Vec<usize>, Vec<(&'static str, u64)>) {
    let (mut views, mut shown) = (Vec::new(), Vec::new());
    // SAFETY (this and the reads below): the caller's live context and program; a layout
    // is one of the bound program's, and a view in a slot lives while the context holds it.
    for (bank, source) in unsafe { table_sources(arguments, table_sources_places, context, program) } {
        let layout = unsafe { layout_of_bank(table_sources_places, program, bank) };
        match source {
            TableSource::OfLayout(_) => {
                let written =
                    unsafe { entries_of_layout(tables, layout, Writer::Fill) }.filter(|entry| entry.category == Category::WrittenView);
                views.extend(written.filter_map(|entry| match unsafe { bound_in_slot(tables, context, &entry) } {
                    Bound::Object(view) => Some(view),
                    Bound::RawMemory { .. } | Bound::Nothing => None,
                }));
            }
            TableSource::Prepared(table) => {
                shown.extend(unsafe { super::heap_of_views::textures_written_views_show_in_a_built_table(table, layout) });
            }
        }
    }
    (views, shown)
}

/// Whether everything `program` writes through, as bound in `context`, is a texture the layer
/// made for the GPU to write (`super::views_of_target_textures`): no memory of the game's, which
/// may stand at a second address or under a texture buffer. False wherever that is not known.
///
/// # Safety
/// As `written_views_of`.
unsafe fn writes_own_textures_only(
    arguments: &ArgumentPlaces,
    table_sources_places: &TableSourcePlaces,
    tables: &TablePlaces,
    context: usize,
    program: usize,
) -> bool {
    const OWNER: &str = super::views_of_target_textures::OWNER;
    // SAFETY (this and the reads below): as in `written_views_of`.
    for (bank, source) in unsafe { table_sources(arguments, table_sources_places, context, program) } {
        let layout = unsafe { layout_of_bank(table_sources_places, program, bank) };
        let own = match source {
            TableSource::OfLayout(_) => unsafe { entries_of_layout(tables, layout, Writer::Fill) }
                .filter(|entry| entry.category == Category::WrittenView)
                .all(|entry| match unsafe { bound_in_slot(tables, context, &entry) } {
                    Bound::Nothing => true,
                    Bound::RawMemory { .. } => false,
                    Bound::Object(view) => unsafe { super::written_depth_planes::record_of_a_written_view(view) }
                        .and_then(super::heap_of_views::texture_the_record_of_a_view_shows)
                        .is_some_and(|(owner, _)| owner == OWNER),
                }),
            TableSource::Prepared(table) => unsafe {
                super::heap_of_views::every_written_view_of_a_built_table_shows_a_texture_of(OWNER, table, layout)
            },
        };
        if !own {
            return false;
        }
    }
    true
}

/// What the passes of every kind did together.
pub fn pass_reports() -> Vec<StageReport> {
    if LISTS.get().is_none() {
        return Vec::new();
    }
    let mut counts: Vec<(&'static str, u64)> = OUTCOME_NAMES
        .iter()
        .enumerate()
        .map(|(index, name)| (*name, OUTCOMES.count_of(index)))
        .collect();
    counts.extend(DISPATCHES_LEFT_OUT.rows("DISPATCHES", super::places_of_passes::place_at_said));
    vec![StageReport {
        name: "compute_passes".to_string(),
        counts,
        first_difference: None,
    }]
}
