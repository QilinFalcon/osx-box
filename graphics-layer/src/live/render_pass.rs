//! Render passes of the game as passes of the layer: the draws of a pass are read from the
//! context, translated and recorded into one list (`crate::pass::render_run`) that is put as
//! one render pass at its place in the game's list (`crate::platform::place_in_a_list`).
//! Nothing of a pass is told to the game's list, and the game's draw functions never run.
//!
//! **Every draw is the layer's.** Nothing stands behind the layer: a draw it cannot record
//! is left out of the picture and counted by its reason, with the first place in the game it
//! came from (`super::left_out`); the pass goes on with the next draw. The run does not end
//! for a draw.
//!
//! **A draw whose pipeline is not ready draws nothing.** The game's draw functions send no
//! draw while the pipeline object the context was told holds no pipeline yet (another thread
//! of the game is still making it). Such a draw is left out and counted under its own name.
//! Not copied from the game: its flush notes the object it asked and does not ask the same
//! one again, so it goes on drawing nothing with an object that has become ready until
//! another is told; the layer draws as soon as the object is ready. Where the two may differ
//! for that is counted: the draws recorded next after one that was left out so.
//!
//! **A context that was told no pipeline object** (most draws of the game): the game's flush
//! makes a key of the state and asks the game's lookup for the pipeline object of it. The
//! layer does the same with its own key (`crate::render::pipeline_key`), made whole and with
//! the byte the flush would pass, and asks the game's lookup again in a pass only when the
//! key is another than the one asked last (the layer's note, kept with the pass). An object
//! without a pipeline is the case above. Nothing is written into the context for it.
//!
//! **When a pass ends.** The pass a thread holds stays open while the draws that arrive are
//! for the same context, the same list and the same targets. It goes into the game's list
//! when anything else is about to be put for the list (a clear, a copy, a dispatch, a wait,
//! its close), or when a draw comes with other targets. A pass also goes in and goes on in a
//! list of its own, on the same targets, which it keeps: when the game's gathered barriers
//! come between two of its draws, when its list is full, and when a draw reads its counts
//! from a record after stages of the pass that write (a step reads the record in front of
//! its list, so the earlier draws must be in a list before it).
//!
//! **What stays the game's** is what its draw functions do before their flush
//! (`super::games_context`: a list is opened if the context has none, the noted changes are
//! spread, the context's owner is called back), tables of views handed out and filled by the
//! game's two functions for it, and the sending of the barriers the context has gathered:
//! the game's own function sends them in front of every draw, for the game's own books (its
//! list does nothing with them). They are never marked as sent without that.
use super::answering::LocatedGame;
use super::games_context::{DRAW_KEPT_WORD, GamesContext, known_of, place_of};
use super::host::HostServices;
use super::left_out::LeftOut;
use super::pass_targets::TargetFactsReader;
use super::tables_made::{TableCame, TablesMade};
use crate::frame_book::trial::PartOfADraw;
use crate::pass::bound::PipelineObject;
use crate::pass::bound::{AskedDraw, BoundArguments, BoundDrawState, BoundTargets};
use crate::pass::host::{ListObject, PassHost};
use crate::pass::render_run::DrawRefused;
use crate::pass::render_run::{
    Drawn, GamesIndexLists, NoAreaWithoutTargets, ReadBesideTheState, RecordAsTheGameWroteIt, RenderRun, TargetsAsked, WritersOfTheRecord,
    area_without_targets,
};
use crate::pipelines::{NoPipeline, render_pipeline};
use crate::platform::place_in_a_list::PlaceInAList;
use crate::reading::arguments::{ArgumentPlaces, TableSource, TableSourcePlaces, read_bound_arguments_with_tables, table_sources};
use crate::reading::barrier_block::GatheredBarriers;
use crate::reading::tables::TablePlaces;
use crate::render::draw::{DrawCall, RecordKind};
use crate::render::draw_state::{DrawStatePlaces, StateNotRead, bound_draw_state_from, bound_program, games_index_lists};
use crate::render::pipeline_key::{PipelineKeyPlaces, pipeline_key_into};
use crate::render::prepared_states::{PreparedStatePlaces, prepared_states_of_a_draw};
use crate::render::targets::{TargetPlaces, bound_targets};
use crate::report::StageReport;
use crate::report::tally::Tally;
use crate::sga::ContextKind;
use crate::translation::pipeline_state::AttachedFormats;
use graphics_layer_metal::native_library::Work;
use std::cell::RefCell;
use std::sync::OnceLock;

/// The game's lookup of a pipeline object by a key of the draw state, as discovery names it.
const PIPELINE_BY_KEY: &str = "pipeline_by_key";

/// The game's lookup: the key, and whether the draw waits for a pipeline that is not ready;
/// the pipeline object of the key.
type PipelineByKeyFunction = unsafe extern "system" fn(usize, u8) -> usize;

/// The fields that say where a draw's arguments are carry this before the name.
const DRAW_FIELD_PREFIX: &str = "draw_";

/// What a draw function of the game was asked, for the recorder.
pub fn asked_draw(call: DrawCall) -> AskedDraw {
    match call {
        // sga's draw functions take no first instance; the host is told zero.
        DrawCall::Plain {
            vertex_count,
            instance_count,
            first_vertex,
            first_instance: _,
        } => AskedDraw::Vertices {
            vertex_count,
            instance_count,
            first_vertex,
        },
        DrawCall::Indexed {
            index_count,
            instance_count,
            first_index,
            base_vertex,
            first_instance: _,
        } => AskedDraw::Indexed {
            index_count,
            instance_count,
            first_index,
            base_vertex,
        },
        DrawCall::Mesh { threadgroup_counts } => AskedDraw::MeshThreadgroups(threadgroup_counts),
        DrawCall::InRecord { kind, record } => match kind {
            RecordKind::Plain => AskedDraw::VerticesInRecord(record),
            RecordKind::Indexed => AskedDraw::IndexedInRecord(record),
            RecordKind::Mesh => AskedDraw::MeshThreadgroupsInRecord(record),
        },
    }
}

#[derive(Debug)]
pub enum NotTaking {
    NoHostOfPasses,
    Places(String),
}

const OUTCOME_NAMES: [&str; 27] = [
    "draw calls that arrived",
    "draws recorded",
    "draws recorded as drawing nothing (no pixel of them can be drawn, or nothing was asked)",
    "draws left out: the pipeline was not ready (the game draws nothing then)",
    "draws recorded next after one left out for its pipeline (the game draws nothing if the pipeline object is the same)",
    "passes begun",
    "passes put into the game's list",
    "put: other work was next for the list, or it waited or closed",
    "put: a draw came with other targets, or for another list",
    "put: a dispatch of the layer was next",
    "put: the game's gathered barriers came between two draws of the pass, which went on in a list of its own",
    "put: the list was full, and the pass went on in a list of its own",
    "put: a draw reads a record after stages of the pass that write, and the pass went on in a list of its own",
    "passes that went on in a list of their own",
    "passes without a target, over the area of their first viewport",
    "tables made",
    "owner called back",
    "pipelines looked up by the layer's key",
    "draws with barriers the game had gathered, sent in front of them by the game's own function",
    "passes that had such barriers",
    "the game's gathered barriers sent in front of draws: groups",
    "of their barriers: global",
    "of their barriers: of textures",
    "of their barriers: of buffers",
    "of their barriers: of a type not known",
    "draws under depth bounds that cut, tested by the list",
    "tables used again",
];
const DRAW_CALLS: usize = 0;
const DRAWS: usize = 1;
const DRAWS_OF_NOTHING: usize = 2;
const DRAWS_LEFT_OUT_PIPELINE_NOT_READY: usize = 3;
const DRAWS_NEXT_AFTER_A_PIPELINE_NOT_READY: usize = 4;
const PASSES_BEGUN: usize = 5;
const PASSES_PUT: usize = 6;
const WHY_NOTICE: usize = 7;
const WHY_OTHER_TARGETS: usize = 8;
const WHY_A_DISPATCH: usize = 9;
const WHY_BARRIERS: usize = 10;
const WHY_FULL: usize = 11;
const WHY_A_RECORD_AFTER_WRITES: usize = 12;
const PASSES_GONE_ON: usize = 13;
const PASSES_WITHOUT_A_TARGET: usize = 14;
const TABLES_MADE: usize = 15;
const OWNER_CALLED_BACK: usize = 16;
const PIPELINES_LOOKED_UP: usize = 17;
const DRAWS_BEHIND_BARRIERS: usize = 18;
const PASSES_WITH_BARRIERS: usize = 19;
const BARRIER_GROUPS_SENT: usize = 20;
const GLOBAL_BARRIERS_SENT: usize = 21;
const TEXTURE_BARRIERS_SENT: usize = 22;
const BUFFER_BARRIERS_SENT: usize = 23;
const BARRIERS_OF_A_TYPE_NOT_KNOWN_SENT: usize = 24;
const DRAWS_UNDER_DEPTH_BOUNDS: usize = 25;
const TABLES_USED_AGAIN: usize = 26;

/// Why there is no pipeline for a draw, as the report says it.
fn no_pipeline_said(why: &NoPipeline) -> &'static str {
    match why {
        NoPipeline::NoneWithTheObject => "no pipeline: the game's object holds none (not made yet, or refused when it was made)",
        NoPipeline::State(_) => "no pipeline: the game's description has something the layer has no word of Metal's for",
        NoPipeline::NoRoomForARectangle => "no pipeline: a stage of rectangles that takes not even one of them",
        NoPipeline::NotMade(_) => "no pipeline: Metal does not make it",
        NoPipeline::NotTranslatedAgain => "no pipeline: for other targets than the game named, the translation had it no more",
        NoPipeline::OfTheOtherKind => "no pipeline: the object is a compute pipeline's",
    }
}

static OUTCOMES: Tally<{ OUTCOME_NAMES.len() }> = Tally::new();
static DRAWS_LEFT_OUT: LeftOut = LeftOut::new();
static TAKING: OnceLock<Taking> = OnceLock::new();

/// The key a pass asked the game's lookup last, and the pipeline object it got.
#[derive(Clone, Debug, PartialEq, Eq)]
struct KeyAsked {
    key: Vec<u8>,
    object: usize,
}

/// The layer's own notes of what it got from the game for the pass a thread holds.
#[derive(Debug, Default)]
struct NotesOfAPass {
    /// Good only while the list stays open, which the host's notice ends.
    tables: TablesMade,
    key_asked: Option<KeyAsked>,
}

/// The pipeline object of `key`: the one noted if the key is the one asked last, otherwise
/// from `look_up`, which is then noted.
fn object_of_key(asked_last: &mut Option<KeyAsked>, key: &[u8], look_up: impl FnOnce() -> usize) -> usize {
    if let Some(asked) = asked_last.as_ref().filter(|asked| asked.key == key) {
        return asked.object;
    }
    let object = look_up();
    *asked_last = Some(KeyAsked { key: key.to_vec(), object });
    object
}

/// The pass a thread holds: recorded, not yet put into the game's list.
struct OpenPass {
    /// Where in the game the pass was begun, for the frame book.
    place: u64,
    lists: &'static dyn PlaceInAList,
    context: usize,
    list: ListObject,
    run: RenderRun,
    notes: NotesOfAPass,
    draw_count: u32,
    /// Whether the pass counts samples at a place from its last draw on.
    counts_samples: bool,
    /// The draw before this one was left out since its pipeline was not ready.
    the_last_draw_awaited_its_pipeline: bool,
    /// Barriers the game had gathered were sent in front of a draw of this pass.
    had_barriers: bool,
}

thread_local! {
    static OPEN: RefCell<Option<OpenPass>> = const { RefCell::new(None) };
    /// The key of the draw this thread reads, kept to be made again without new memory.
    static OUR_KEY: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn put(mut pass: OpenPass, why: usize) {
    super::clears_that_wait::before_the_pass(pass.list, &mut pass.run);
    let finished = pass.run.finish();
    OUTCOMES.record_many(DRAWS_UNDER_DEPTH_BOUNDS, u64::from(finished.counts.depth_bounds_tested));
    pass.lists.put(pass.list, Work::Pass(finished.list.from_the_place(pass.place)));
    OUTCOMES.record(PASSES_PUT);
    OUTCOMES.record(why);
}

/// Other work is about to be put for `list`, the list waits or it closes: a pass this thread
/// holds for it goes in first. Whether there was one.
pub(super) fn insert_the_pass_held_for(list: ListObject) -> bool {
    let held = OPEN.with_borrow_mut(|open| match open {
        Some(pass) if pass.list == list => open.take(),
        _ => None,
    });
    match held {
        Some(pass) => {
            put(pass, WHY_NOTICE);
            true
        }
        None => false,
    }
}

/// A dispatch of the layer is next on this thread: a pass held here goes in first, so that
/// the two stand in the game's list in the order the game asked for them.
pub(super) fn insert_the_pass_this_thread_holds() {
    if let Some(pass) = OPEN.take() {
        put(pass, WHY_A_DISPATCH);
    }
}

/// What the keeping of passes asks of the context a draw arrives for: the game's, read live,
/// or a made-up one of a test.
trait ContextAtADraw {
    /// Everything bound for the draw. What was got from the game for it (a table of views
    /// made, a pipeline looked up) is added to `notes`, which holds that of the pass so far.
    fn bound_state(&self, notes: &mut NotesOfAPass) -> Result<BoundDrawState, StateNotRead>;
    /// The index lists the game draws quads and a polygon through.
    fn games_index_lists(&self) -> GamesIndexLists;
    /// What is known of the writers of the record the draw reads its counts from
    /// (`super::records_after_writes`).
    fn writers_of_the_record(&self) -> WritersOfTheRecord {
        WritersOfTheRecord::NotKnown
    }
    /// Where the record of the draw lies in the game's memory, when the layer is to make its
    /// own copy of it (`super::records_copied_by_the_layer`).
    fn record_as_the_game_wrote_it(&self) -> Option<RecordAsTheGameWroteIt> {
        None
    }
    /// The targets as a pass on them is begun.
    fn targets_asked(&self, targets: &BoundTargets) -> TargetsAsked;
    /// The barriers the game has gathered for the context and not sent.
    fn gathered_barriers(&self) -> GatheredBarriers;
    /// What the game's draw function does between its flush and its draw: the context notes
    /// it, and the game's own function sends the gathered barriers to the list the host
    /// records for. Asked for every draw of ours, also when none is gathered.
    fn send_the_gathered_barriers(&self);
    /// Whether a view the program bound writes through lies on a plane of depth
    /// (`super::written_depth_planes`). Asked only for a pipeline whose stages write.
    fn writes_a_plane_of_depth(&self) -> bool {
        false
    }
}

/// What `pass` holds goes into the game's list, `between` runs, and the pass goes on in a
/// list of its own on the same targets, which it keeps. Nothing when the targets are refused
/// for that list: the draw that arrives begins a pass of its own, or says why none begins.
fn goes_on_in_a_list_of_its_own(mut pass: OpenPass, at: &impl ContextAtADraw, why: usize, between: impl FnOnce()) -> Option<OpenPass> {
    let (place, lists, context, list) = (pass.place, pass.lists, pass.context, pass.list);
    let targets = pass.run.bound_targets().clone();
    let area_without_targets = pass.run.area_without_targets();
    let notes = std::mem::take(&mut pass.notes);
    let (the_last_draw_awaited_its_pipeline, had_barriers) = (pass.the_last_draw_awaited_its_pipeline, pass.had_barriers);
    put(pass, why);
    between();
    let run = match area_without_targets {
        Some(area) => RenderRun::begin_without_targets(area),
        None => RenderRun::begin(&at.targets_asked(&targets)).ok()?,
    };
    OUTCOMES.record(PASSES_GONE_ON);
    Some(OpenPass {
        place,
        lists,
        context,
        list,
        run,
        notes,
        draw_count: 0,
        counts_samples: false,
        the_last_draw_awaited_its_pipeline,
        had_barriers,
        // The pass has gone on: it is not of one draw.
    })
}

/// The barriers the game has gathered go in front of the draw that arrives, where the game's
/// own draw function sends them, also in front of a draw that is then left out. What the
/// pass held has of earlier draws goes into the game's list first, and the pass goes on
/// behind the barriers.
fn the_gathered_barriers_go_first(held: Option<OpenPass>, at: &impl ContextAtADraw) -> Option<OpenPass> {
    let gathered = at.gathered_barriers();
    if gathered.is_none() {
        at.send_the_gathered_barriers();
        return held;
    }
    OUTCOMES.record(DRAWS_BEHIND_BARRIERS);
    for (what, count) in [
        (BARRIER_GROUPS_SENT, gathered.groups),
        (GLOBAL_BARRIERS_SENT, gathered.global),
        (TEXTURE_BARRIERS_SENT, gathered.of_textures),
        (BUFFER_BARRIERS_SENT, gathered.of_buffers),
        (BARRIERS_OF_A_TYPE_NOT_KNOWN_SENT, gathered.of_a_type_not_known),
    ] {
        OUTCOMES.record_many(what, u64::from(count));
    }
    let Some(mut pass) = held else {
        at.send_the_gathered_barriers();
        return None;
    };
    if !std::mem::replace(&mut pass.had_barriers, true) {
        OUTCOMES.record(PASSES_WITH_BARRIERS);
    }
    if pass.draw_count == 0 {
        // Nothing of the pass is recorded yet.
        at.send_the_gathered_barriers();
        return Some(pass);
    }
    goes_on_in_a_list_of_its_own(pass, at, WHY_BARRIERS, || at.send_the_gathered_barriers())
}

/// A pass for a draw that continues none; or why none begins, as the report says it.
fn begin(
    host: &dyn PassHost,
    lists: &'static dyn PlaceInAList,
    context: usize,
    list: ListObject,
    targets: &BoundTargets,
    state: &BoundDrawState,
    at: &impl ContextAtADraw,
) -> Result<OpenPass, String> {
    let run = match targets.colours.is_empty() && targets.depth.is_none() {
        false => RenderRun::begin(&at.targets_asked(targets)).map_err(|why| format!("the targets were refused: {why:?}"))?,
        // The area has as many samples a pixel as the pipeline of the first draw.
        true => {
            let pipeline =
                render_pipeline(host, state.pipeline, &AttachedFormats::default()).map_err(|why| no_pipeline_said(&why).to_string())?;
            let area = area_without_targets(state.viewport, pipeline.raster_sample_count).map_err(|why| match why {
                NoAreaWithoutTargets::SeveralSamples => {
                    "a pass without a target whose pipeline has more than one sample a pixel".to_string()
                }
                _ => "a pass without a target whose first viewport names no area of at most 16,384 a side".to_string(),
            })?;
            OUTCOMES.record(PASSES_WITHOUT_A_TARGET);
            RenderRun::begin_without_targets(area)
        }
    };
    OUTCOMES.record(PASSES_BEGUN);
    Ok(OpenPass {
        place: super::places_of_passes::word_of_the_place_for(context),
        lists,
        context,
        list,
        run,
        notes: NotesOfAPass::default(),
        draw_count: 0,
        counts_samples: false,
        the_last_draw_awaited_its_pipeline: false,
        had_barriers: false,
    })
}

/// What came of a draw that arrived.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Came {
    Recorded,
    /// Recorded as drawing nothing: no pixel of it can be drawn, or nothing was asked.
    DrawsNothing,
    /// The pipeline object holds no pipeline yet: the game draws nothing then, and so does
    /// the layer.
    PipelineNotReady,
    /// Not in the picture, for this reason.
    LeftOut(String),
}

/// With which count a pass that refused a draw goes into the game's list and goes on in a
/// list of its own, where the draw is then recorded; nothing for a refusal that a list of
/// its own does not end.
fn ended_by_a_list_of_its_own(refused: &DrawRefused) -> Option<usize> {
    match refused {
        DrawRefused::ListIsFull => Some(WHY_FULL),
        DrawRefused::RecordAfterStagesThatWrite | DrawRefused::RecordAfterStagesThatWriteInAnotherState => Some(WHY_A_RECORD_AFTER_WRITES),
        _ => None,
    }
}

/// The draw `asked` arrives for `context`, whose open list is `list`, with `targets` bound:
/// it goes into the pass this thread holds, if it goes on with that pass, or into one begun
/// for it. A draw that is left out leaves the pass as it was.
fn record_the_arriving_draw(
    host: &'static dyn PassHost,
    lists: &'static dyn PlaceInAList,
    context: usize,
    list: ListObject,
    targets: &BoundTargets,
    asked: AskedDraw,
    at: &impl ContextAtADraw,
) -> Came {
    OUTCOMES.record(DRAW_CALLS);
    let mut held = match OPEN.take() {
        Some(pass) if pass.context == context && pass.list == list && pass.run.bound_targets() == targets => Some(pass),
        Some(other) => {
            put(other, WHY_OTHER_TARGETS);
            None
        }
        None => None,
    };
    if held.is_none() {
        // A run of dispatches the layer holds on this thread was asked for earlier.
        super::compute_pass::insert_the_run_this_thread_holds();
    }
    let mut notes_before_a_pass = NotesOfAPass::default();
    let state = at.bound_state(match &mut held {
        Some(pass) => &mut pass.notes,
        None => &mut notes_before_a_pass,
    });
    let held = the_gathered_barriers_go_first(held, at);
    let state = match state {
        Ok(state) => state,
        Err(StateNotRead::ObjectWithoutPipeline) => {
            OUTCOMES.record(DRAWS_LEFT_OUT_PIPELINE_NOT_READY);
            OPEN.set(held.map(|pass| OpenPass {
                the_last_draw_awaited_its_pipeline: true,
                ..pass
            }));
            return Came::PipelineNotReady;
        }
        Err(why) => {
            OPEN.set(held);
            return Came::LeftOut(format!("the state was not read: {why:?}"));
        }
    };
    let mut pass = match held {
        Some(pass) => pass,
        None => match begin(host, lists, context, list, targets, &state, at) {
            Ok(mut pass) => {
                pass.notes = notes_before_a_pass;
                pass
            }
            Err(why) => return Came::LeftOut(why),
        },
    };
    let came = draw_into(&mut pass, host, &state, asked, at);
    let came = match came {
        Err(refused) => match ended_by_a_list_of_its_own(&refused).filter(|_| pass.draw_count > 0) {
            Some(why) => match goes_on_in_a_list_of_its_own(pass, at, why, || ()) {
                Some(gone_on) => {
                    pass = gone_on;
                    draw_into(&mut pass, host, &state, asked, at).unwrap_or_else(|refused| Came::LeftOut(format!("{refused:?}")))
                }
                None => return Came::LeftOut("the targets were refused for the list a pass goes on in".to_string()),
            },
            None => Came::LeftOut(format!("{refused:?}")),
        },
        Ok(came) => came,
    };
    OPEN.set(Some(pass));
    came
}

/// The draw into `pass`, if there is a pipeline for it and its program writes nothing the
/// layer cannot give it; or the recorder's refusal, with the pass as it was.
fn draw_into(
    pass: &mut OpenPass,
    host: &dyn PassHost,
    state: &BoundDrawState,
    asked: AskedDraw,
    at: &impl ContextAtADraw,
) -> Result<Came, DrawRefused> {
    let pipeline = match pass.run.pipeline_of(host, state.pipeline) {
        Ok(pipeline) => &pipeline.render,
        Err(why) => return Ok(Came::LeftOut(no_pipeline_said(&why).to_string())),
    };
    if (pipeline.the_fragment_stage_writes() || pipeline.writes_before_the_fragment_stage()) && at.writes_a_plane_of_depth() {
        return Ok(Came::LeftOut("the program writes a view on a plane of depth".to_string()));
    }
    let part = crate::frame_book::trial::part_of_a_draw_at(pass.place);
    if part == PartOfADraw::Nothing || crate::frame_book::trial::leaves_out(pipeline.handle.0) {
        return Ok(Came::DrawsNothing);
    }
    let beside = ReadBesideTheState {
        games_index_lists: at.games_index_lists(),
        writers_of_the_record: at.writers_of_the_record(),
        record_as_the_game_wrote_it: at.record_as_the_game_wrote_it(),
        addresses_by_the_layer: super::memory_of_the_game::addresses_for_lists(),
        heaps_of_the_layer: super::heap_of_views::heaps_for_lists(),
        draws_one_pixel: part == PartOfADraw::OnePixel,
    };
    let queries_changed = super::occlusion_counts::the_queries_open_changed_on(pass.list);
    if pass.draw_count == 0 || queries_changed {
        match super::occlusion_counts::place_for_a_pass_that_draws_first_on(pass.list) {
            Some(place) => {
                pass.run.count_samples_from_here_at(place);
                pass.counts_samples = true;
            }
            None if std::mem::take(&mut pass.counts_samples) => {
                pass.run.count_samples_from_here_at(graphics_layer_metal::render_pass::NO_SAMPLE_COUNT_PLACE);
            }
            None => {}
        }
    }
    if crate::frame_book::marked::follows() {
        crate::frame_book::marked::this_thread_records_at(pass.place);
    }
    let drawn = pass.run.draw(host, state, asked, &beside)?;
    if crate::frame_book::inputs::is_on() {
        super::inputs_of_a_piece::recorded(pass.place, "draw", state.pipeline, &state.arguments);
    }
    pass.draw_count += 1;
    OUTCOMES.record(DRAWS);
    if std::mem::take(&mut pass.the_last_draw_awaited_its_pipeline) {
        OUTCOMES.record(DRAWS_NEXT_AFTER_A_PIPELINE_NOT_READY);
    }
    Ok(match drawn {
        Drawn::Recorded => Came::Recorded,
        Drawn::LeftOut(_) => {
            OUTCOMES.record(DRAWS_OF_NOTHING);
            Came::DrawsNothing
        }
    })
}

/// What the layer needs to look a pipeline up by a key of its own.
struct ByKey {
    key: PipelineKeyPlaces,
    /// Where a pipeline object keeps its pipeline: nothing there while it is being made.
    pipeline_in_object: usize,
    /// The game's own lookup.
    look_up: PipelineByKeyFunction,
}

struct Taking {
    host: &'static dyn PassHost,
    lists: &'static dyn PlaceInAList,
    by_key: ByKey,
    games: GamesContext,
    targets: TargetPlaces,
    target_facts: TargetFactsReader,
    flush: DrawStatePlaces,
    states: PreparedStatePlaces,
    arguments: ArgumentPlaces,
    table_sources: TableSourcePlaces,
    tables: TablePlaces,
    /// A byte of the context every draw function of the game sets to this value before it
    /// sends the gathered barriers.
    barriers_noted_in_context: usize,
    barriers_noted_value: u8,
}

/// Sets the taking of passes up, once.
///
/// # Safety
/// `game` must be the running game's image with its code in place.
pub unsafe fn take_passes(game: &LocatedGame<'_>, services: &HostServices, lists: &'static dyn PlaceInAList) -> Result<(), NotTaking> {
    if TAKING.get().is_some() {
        return Ok(());
    }
    let host = services.pass_host.ok_or(NotTaking::NoHostOfPasses)?;
    let field = |name: &'static str| game.field(name);
    let draw_field = |name: &'static str| game.field(&format!("{DRAW_FIELD_PREFIX}{name}"));
    fn places<Error: std::fmt::Debug>(error: Error) -> NotTaking {
        NotTaking::Places(format!("{error:?}"))
    }
    let taking = Taking {
        host,
        lists,
        by_key: ByKey {
            key: PipelineKeyPlaces::from_fields(|name| game.field(name)).map_err(places)?,
            pipeline_in_object: place_of(ContextKind::Graphics, game, "pipeline_object_pipeline").map_err(places)?,
            // SAFETY: discovery located the game's lookup at this address by its shape, and
            // the lookup takes the key and a byte and gives a pipeline object.
            look_up: unsafe { std::mem::transmute::<usize, PipelineByKeyFunction>(game.code_address(PIPELINE_BY_KEY).map_err(places)?) },
        },
        // SAFETY: passed on from the caller.
        games: unsafe { GamesContext::new(ContextKind::Graphics, game) }.map_err(places)?,
        targets: TargetPlaces::from_fields(field).map_err(places)?,
        target_facts: TargetFactsReader::new(game).map_err(places)?,
        flush: DrawStatePlaces::from_fields(|name| game.field(name), game.base).map_err(places)?,
        states: PreparedStatePlaces::from_fields(|name| game.field(name), game.base).map_err(places)?,
        arguments: ArgumentPlaces::from_fields(draw_field).map_err(places)?,
        table_sources: TableSourcePlaces::from_fields(draw_field).map_err(places)?,
        tables: TablePlaces::from_fields(game.base, field).map_err(places)?,
        barriers_noted_in_context: place_of(ContextKind::Graphics, game, "draw_barriers_noted").map_err(places)?,
        barriers_noted_value: known_of(ContextKind::Graphics, game, "draw_barriers_noted_value")
            .map_err(places)
            .and_then(|value| u8::try_from(value).map_err(places))?,
    };
    // Another draw function may have set it meanwhile, from the same game and host.
    let _ = TAKING.set(taking);
    Ok(())
}

impl Taking {
    /// Everything `context` has bound for its next draw, with a table for each bank of the
    /// program that takes one: the one other code prepared, one the pass holds that still
    /// says what is bound, or a new one.
    ///
    /// # Safety
    /// As `the_draw`.
    unsafe fn bound_state(&self, context: usize, notes: &mut NotesOfAPass) -> Result<BoundDrawState, StateNotRead> {
        let NotesOfAPass { tables, key_asked } = notes;
        let by_key = &self.by_key;
        let pipeline_of_the_key = || {
            OUR_KEY.with_borrow_mut(|key| {
                // SAFETY (the reads and the call below): the caller's live context, on the
                // thread that records into it, inside what stands for a draw function of the
                // game, which holds none of the lookup's locks; the key is made whole, as
                // the game's flush makes it, and the lookup gets the byte the flush would pass.
                let waits = unsafe { pipeline_key_into(&by_key.key, context, key) };
                let look_up = || {
                    OUTCOMES.record(PIPELINES_LOOKED_UP);
                    unsafe { (by_key.look_up)(key.as_ptr() as usize, waits) }
                };
                // Read at every draw: an object noted earlier may have got its pipeline since.
                match object_of_key(key_asked, key, look_up) {
                    0 => Err(StateNotRead::ObjectWithoutPipeline),
                    object => match unsafe { ((object + by_key.pipeline_in_object) as *const usize).read() } {
                        0 => Err(StateNotRead::ObjectWithoutPipeline),
                        pipeline => Ok(PipelineObject(pipeline)),
                    },
                }
            })
        };
        let arguments_of = |program: usize| -> BoundArguments {
            // SAFETY (the reads and calls below): the caller's live context and its bound
            // program; a layout is one of that program's, and a table held was filled for it.
            let sources = unsafe { table_sources(&self.arguments, &self.table_sources, context, program) };
            let mut of_banks = Vec::with_capacity(sources.len());
            for (bank, source) in sources {
                let table = match source {
                    TableSource::Prepared(prepared) => prepared,
                    TableSource::OfLayout(layout) => match unsafe { tables.table_of(&self.tables, &self.games, context, layout) } {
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
                of_banks.push((bank, table));
            }
            let table_of_bank = |bank: usize| of_banks.iter().find(|(of_bank, _)| *of_bank == bank).map_or(0, |(_, table)| *table);
            unsafe { read_bound_arguments_with_tables(&self.arguments, context, program, table_of_bank) }
        };
        // SAFETY: passed on from the caller.
        let prepared_states_of = |told| unsafe { prepared_states_of_a_draw(&self.states, context, told) };
        unsafe { bound_draw_state_from(&self.flush, context, pipeline_of_the_key, prepared_states_of, arguments_of) }
    }

    /// # Safety
    /// As `the_draw`, after what the game's function does before its flush.
    unsafe fn record(&self, context: usize, list: ListObject, asked: AskedDraw) -> Came {
        // SAFETY: passed on from the caller.
        let Ok(targets) = (unsafe { bound_targets(&self.targets, context) }) else {
            OUTCOMES.record(DRAW_CALLS);
            return Came::LeftOut("the targets were not read".to_string());
        };
        let at = GamesContextAtADraw { taking: self, context };
        record_the_arriving_draw(self.host, self.lists, context, list, &targets, asked, &at)
    }
}

/// A live context of the game while one of its draw functions was called for it. Made by
/// `Taking::record` only, under its contract, for the length of that call.
struct GamesContextAtADraw<'taking> {
    taking: &'taking Taking,
    context: usize,
}

impl ContextAtADraw for GamesContextAtADraw<'_> {
    fn bound_state(&self, notes: &mut NotesOfAPass) -> Result<BoundDrawState, StateNotRead> {
        // SAFETY: the contract of `Taking::record`, which made this.
        unsafe { self.taking.bound_state(self.context, notes) }
    }

    fn games_index_lists(&self) -> GamesIndexLists {
        // SAFETY: as above: the places are of the image the game runs from.
        unsafe { games_index_lists(&self.taking.flush) }
    }

    fn writers_of_the_record(&self) -> WritersOfTheRecord {
        // SAFETY: the contract of `Taking::record`: the game's draw function is being called
        // with this live context on this thread.
        unsafe { super::records_after_writes::writers_of_the_record_of_the_call(self.context) }
    }

    fn record_as_the_game_wrote_it(&self) -> Option<RecordAsTheGameWroteIt> {
        // SAFETY: the game's draw function is being called on this thread, and the buffer it
        // named is alive for the call.
        unsafe { super::records_copied_by_the_layer::record_of_the_call() }
    }

    fn targets_asked(&self, targets: &BoundTargets) -> TargetsAsked {
        // SAFETY: as above; `targets` is what the context has bound now.
        unsafe { self.taking.target_facts.targets_asked(targets, |_, _| ()) }
    }

    fn gathered_barriers(&self) -> GatheredBarriers {
        // SAFETY: as above.
        unsafe { self.taking.games.gathered_barriers(self.context) }
    }

    fn writes_a_plane_of_depth(&self) -> bool {
        let taking = self.taking;
        // SAFETY: the contract of `Taking::record`: the live context and the program it has
        // bound, whose views live while the context holds them.
        unsafe {
            let program = bound_program(&taking.flush, self.context);
            let (views, shown) =
                super::compute_pass::written_views_of(&taking.arguments, &taking.table_sources, &taking.tables, self.context, program);
            super::written_depth_planes::any_is_on_a_plane_of_depth(&views, &super::written_depth_planes::records_of_planes(&shown))
        }
    }

    fn send_the_gathered_barriers(&self) {
        let taking = self.taking;
        // SAFETY: as above; a byte of the live context, which every draw function of the game
        // sets so before it calls the function that sends the gathered barriers, and that
        // function, called as they call it for a context with a list open.
        unsafe {
            ((self.context + taking.barriers_noted_in_context) as *mut u8).write(taking.barriers_noted_value);
            // What the function records is the game's work in the host's list, not a command
            // of ours: the host takes it as it takes every barrier of the game.
            taking.games.send_gathered_barriers(self.context);
        }
    }
}

/// The draw the game asked one of its draw functions for, for `context`: recorded into a
/// pass of the layer, or left out and counted. The game's function does not run.
///
/// # Safety
/// `context` must be a live graphics context of the game, on the thread that records into it,
/// in the image discovery ran on. `asked` is what the game's draw function was called for,
/// not what that function asks of its list: for quads and a polygon the two differ.
pub unsafe fn the_draw(context: usize, asked: AskedDraw) {
    let taking = TAKING.get().expect("a draw function is routed only after the passes were taken");
    // SAFETY (the calls of the game's functions and the reads below): the caller's live
    // context; each function is called as the game's own draw functions call it.
    let came = unsafe {
        let games = &taking.games;
        games.list_opened_if_none(context);
        let changed = match games.spread() {
            Some(spread) => spread.carry_out(context)[DRAW_KEPT_WORD],
            None => 0,
        };
        if games.owner_is_called_back_for(context, changed) {
            OUTCOMES.record(OWNER_CALLED_BACK);
            games.call_the_owner_back(context, changed);
        }
        let list = ListObject(games.list_opened_if_none(context));
        taking.record(context, list, asked)
    };
    if let Came::LeftOut(why) = came {
        let place = super::places_of_passes::place_of_the_pass_that_starts_for(context);
        DRAWS_LEFT_OUT.count(&why, place.map(|place| place.0));
    }
}

/// What the taking of passes did, and the draws left out by their reasons.
pub fn reports() -> Vec<StageReport> {
    if TAKING.get().is_none() {
        return Vec::new();
    }
    let mut counts: Vec<(&'static str, u64)> = OUTCOME_NAMES
        .iter()
        .enumerate()
        .map(|(index, name)| (*name, OUTCOMES.count_of(index)))
        .collect();
    counts.push((
        "depth-stencil states made for the layer, one for each different description",
        crate::pass::depth_stencil_states::made_count() as u64,
    ));
    counts.extend(DRAWS_LEFT_OUT.rows("DRAWS", super::places_of_passes::place_at_said));
    vec![StageReport {
        name: "render_passes_of_the_layer".to_string(),
        counts,
        first_difference: None,
    }]
}

#[cfg(test)]
mod tests;
