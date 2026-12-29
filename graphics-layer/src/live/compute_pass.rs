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
use super::records_copied_by_the_layer::{NoBytesOfTheRecord, RecordLies, three_counts_at};
use super::tables_made::{TableCame, TablesMade};
use super::written_depth_planes::records_of_planes;
use crate::compute::dispatch::{self, ProgramPlaces, bound_program};
use crate::pass::argument_bytes::{NotStaged, Staged, WordsOfTheCommand};
use crate::pass::bound::{BoundArguments, DispatchCounts, PipelineObject, ResourceObject};
use crate::pass::compute_run::{ComputeRun, CountsOfTheDispatch, NotRecorded};
use crate::pass::games_memory_for_the_gpu::{BytesRead, ReadAs};
use crate::pass::host::{ComputePipeline, ListObject, PassHost};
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

const OUTCOME_NAMES: [&str; 13] = [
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
    } = held;
    if run.is_empty() {
        return;
    }
    super::clears_that_wait::put_those_of(list);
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
        super::clears_that_wait::put_those_of(list);
        return false;
    };
    insert(*lists, list, pass.held, WHY_NOTICE);
    // A run without a dispatch puts nothing in.
    super::clears_that_wait::put_those_of(list);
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
            let bound = unsafe { self.bound_with_tables_of(&mut pass, context, program) };
            let waits = ORDER_IS_ASKED.get();
            let recorded =
                ARGUMENT_BYTES.with_borrow_mut(|bytes| self.record_with(&mut pass, object, &pipeline, &bound, bytes, counts, &planes));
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
    unsafe fn bound_with_tables_of(&self, pass: &mut OpenPass, context: usize, program: usize) -> BoundArguments {
        // SAFETY (this and the reads and calls below): passed on from the caller; a layout is
        // one of the bound program's, and a table the pass holds was filled for its layout.
        let sources = unsafe { table_sources(&self.arguments, &self.table_sources, context, program) };
        let mut tables = Vec::with_capacity(sources.len());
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
            tables.push((bank, table));
        }
        let table_of_bank = |bank: usize| tables.iter().find(|(of_bank, _)| *of_bank == bank).map_or(0, |(_, table)| *table);
        unsafe { read_bound_arguments_with_tables(&self.arguments, context, program, table_of_bank) }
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
    ) -> Result<(), WhyLeftOut> {
        let list = pass.list;
        let staged = self.stage(object, bound, bytes)?;
        if ORDER_IS_ASKED.take() {
            OUTCOMES.record(ORDER_ASKED_IN_FRONT);
            pass.held.run.later_dispatches_wait();
        }
        // The planes of depth the dispatch writes go into their textures of numbers in front
        // of it and come back behind it. Where the run is full the copies in front stay in
        // it, which changes no plane, and are made again in the next.
        pass.held.run.copies_given_whole(&copies_in(planes));
        let why_the_run_ends = match pass.held.run.dispatch(pipeline, staged, bytes, counts) {
            Ok(()) => {
                pass.held.run.copies_given_whole(&copies_back(planes));
                return Ok(());
            }
            Err(NotRecorded::RunIsFull) => WHY_FULL,
        };
        // The dispatch starts a run of its own. What was staged for it went with the refused
        // dispatch, so the bytes are made again.
        if let Some(lists) = LISTS.get() {
            insert(*lists, list, std::mem::take(&mut pass.held), why_the_run_ends);
        }
        let staged = self.stage(object, bound, bytes)?;
        pass.held.run.copies_given_whole(&copies_in(planes));
        pass.held
            .run
            .dispatch(pipeline, staged, bytes, counts)
            .map_err(|_| WhyLeftOut::ArgumentsNotExpressible)?;
        pass.held.run.copies_given_whole(&copies_back(planes));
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
