//! Routes the seams of the game's draw functions: what the game asked is read from the call,
//! and the draw goes into a pass of the layer (`super::render_pass`), or is left out and
//! counted there. The game's own function never runs: the list it would ask has no method
//! for a draw.
use super::answering::LocatedGame;
use super::host::HostServices;
use crate::compute::dispatch::CountsRecord;
use crate::pass::bound::AskedDraw;
use crate::platform::place_in_a_list::PlaceInAList;
use crate::reading::counts_record::{self, RecordPlaces, SharedRecords, counts_record, shared_record};
use crate::render::draw::{DrawCall, RecordKind};
use crate::render::record_signatures;
use crate::takeover::Seam;
use std::sync::OnceLock;

/// The draw functions of the game the layer has code for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawFunction {
    /// Without indices: context, vertex count, instance count, first vertex.
    Vertices,
    /// Indexed, one instance: context, index count, first index, base vertex.
    IndexedOnce,
    /// Indexed: context, index count, instance count, first index, base vertex.
    IndexedInstanced,
    /// Threadgroups of a mesh pipeline in one row: context, count along x.
    MeshRow,
    /// Mesh threadgroups counted in a record: context, a buffer of sga, a place in it.
    MeshRecordInBuffer,
    /// Mesh threadgroups counted in a record of the shared buffer: context, the record's address.
    MeshRecordInSharedBuffer,
    /// Vertices or indices counted in a record: context, a buffer of sga, a place in it. The
    /// game has one function for each of the two with the same code, and discovery cannot say
    /// which is which (`Discovery::look_alikes`): each draws what the signature it hands its
    /// list was made for (`record_signatures`).
    EitherRecordInBufferFirst,
    EitherRecordInBufferSecond,
    /// As the two before, for a record of the shared buffer: context, the record's address.
    EitherRecordInSharedBufferFirst,
    EitherRecordInSharedBufferSecond,
}

/// How a function's arguments say what is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ArgumentForm {
    Given,
    RecordInBuffer,
    RecordInSharedBuffer,
}

impl DrawFunction {
    pub const ALL: [DrawFunction; 10] = [
        DrawFunction::Vertices,
        DrawFunction::IndexedOnce,
        DrawFunction::IndexedInstanced,
        DrawFunction::MeshRow,
        DrawFunction::MeshRecordInBuffer,
        DrawFunction::MeshRecordInSharedBuffer,
        DrawFunction::EitherRecordInBufferFirst,
        DrawFunction::EitherRecordInBufferSecond,
        DrawFunction::EitherRecordInSharedBufferFirst,
        DrawFunction::EitherRecordInSharedBufferSecond,
    ];

    /// The name discovery knows the function's seam by. For the look-alikes the name says
    /// which of the two places it is, not what is drawn there.
    pub const fn seam_name(self) -> &'static str {
        match self {
            DrawFunction::Vertices => "draw_a",
            DrawFunction::IndexedOnce => "draw_b",
            DrawFunction::IndexedInstanced => "draw_c",
            DrawFunction::MeshRow => "draw_mesh",
            DrawFunction::MeshRecordInBuffer => "draw_mesh_indirect_a",
            DrawFunction::MeshRecordInSharedBuffer => "draw_mesh_indirect_b",
            DrawFunction::EitherRecordInBufferFirst => "draw_indirect_a",
            DrawFunction::EitherRecordInBufferSecond => "draw_indexed_indirect_a",
            DrawFunction::EitherRecordInSharedBufferFirst => "draw_indirect_b",
            DrawFunction::EitherRecordInSharedBufferSecond => "draw_indexed_indirect_b",
        }
    }

    const fn argument_form(self) -> ArgumentForm {
        match self {
            DrawFunction::Vertices | DrawFunction::IndexedOnce | DrawFunction::IndexedInstanced | DrawFunction::MeshRow => {
                ArgumentForm::Given
            }
            DrawFunction::MeshRecordInBuffer | DrawFunction::EitherRecordInBufferFirst | DrawFunction::EitherRecordInBufferSecond => {
                ArgumentForm::RecordInBuffer
            }
            DrawFunction::MeshRecordInSharedBuffer
            | DrawFunction::EitherRecordInSharedBufferFirst
            | DrawFunction::EitherRecordInSharedBufferSecond => ArgumentForm::RecordInSharedBuffer,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NotRouted {
    /// Why the passes are not the layer's, as text.
    Passes(String),
    RecordPlaces(counts_record::PlacesError),
    /// What the records of an indirect draw function name could not be read from it.
    RecordKind(record_signatures::KindNotKnown),
    RoutedBefore,
}

/// What reading a function's arguments takes, by its `ArgumentForm`.
enum ArgumentReading {
    Given,
    RecordInBuffer(RecordPlaces),
    RecordInSharedBuffer { places: SharedRecords, image_base: usize },
}

struct RoutedFunction {
    reading: ArgumentReading,
    /// What the records name that this function draws from; nothing for a function that takes
    /// no record.
    record_kind: Option<RecordKind>,
}

/// What a draw function was called for.
#[derive(Clone, Copy)]
enum Arriving {
    Call(DrawCall),
    /// A draw of vertices without indices. The game's function asks its list for quads and
    /// a polygon through an index list of the game's own; the recorder is asked what the
    /// game was asked.
    Vertices {
        vertex_count: u32,
        instance_count: u32,
        first_vertex: u32,
    },
    /// A record of the kind the function draws.
    Record(CountsRecord),
}

static ROUTED_FUNCTIONS: [OnceLock<RoutedFunction>; DrawFunction::ALL.len()] = [const { OnceLock::new() }; DrawFunction::ALL.len()];

impl RoutedFunction {
    /// What the game asked its draw function for, for the recorder.
    fn asked_of(&self, arriving: Arriving) -> AskedDraw {
        match arriving {
            Arriving::Vertices {
                vertex_count,
                instance_count,
                first_vertex,
            } => AskedDraw::Vertices {
                vertex_count,
                instance_count,
                first_vertex,
            },
            Arriving::Call(call) => super::render_pass::asked_draw(call),
            Arriving::Record(record) => {
                let kind = self
                    .record_kind
                    .expect("a function that takes a record is routed only with what its records name");
                super::render_pass::asked_draw(DrawCall::InRecord { kind, record })
            }
        }
    }
}

fn routed_function(function: DrawFunction) -> &'static OnceLock<RoutedFunction> {
    &ROUTED_FUNCTIONS[function as usize]
}

/// One draw the game asked for: into a pass of the layer, or left out and counted there.
fn draw(function: DrawFunction, context: usize, arriving: Arriving) {
    let routed = routed_function(function)
        .get()
        .expect("the seam is routed here only after this was set");
    // SAFETY: the game called this in place of its draw function, with a live context on the
    // thread that records into it.
    unsafe { super::render_pass::the_draw(context, routed.asked_of(arriving)) };
}

/// The reading of a function routed here; each replacement knows which form its function has.
fn reading_of(function: DrawFunction) -> &'static ArgumentReading {
    &routed_function(function)
        .get()
        .expect("the seam is routed here only after this was set")
        .reading
}

extern "system" fn vertices(context: usize, vertex_count: u32, instance_count: u32, first_vertex: u32) {
    let arriving = Arriving::Vertices {
        vertex_count,
        instance_count,
        first_vertex,
    };
    draw(DrawFunction::Vertices, context, arriving);
}

use super::records_after_writes::{RecordIsIn, the_record_of_the_call_is_in};
use super::records_copied_by_the_layer::{RecordLies, the_record_of_the_call_lies};
use crate::pass::bound::ResourceObject;

extern "system" fn record_in_buffer<const FUNCTION: usize>(context: usize, buffer: usize, byte_offset_in_buffer: u32) {
    let function = DrawFunction::ALL[FUNCTION];
    let ArgumentReading::RecordInBuffer(places) = reading_of(function) else {
        unreachable!("each seam is routed to the code of its own form");
    };
    // SAFETY: the game passed a live buffer of sga; discovery read the places from this image.
    let record = unsafe { counts_record(places, buffer, byte_offset_in_buffer) };
    the_record_of_the_call_is_in(Some(RecordIsIn::ABufferOfSga(ResourceObject(buffer))));
    the_record_of_the_call_lies(Some(RecordLies::InABufferOfSga {
        buffer: ResourceObject(buffer),
        byte_offset: byte_offset_in_buffer,
    }));
    draw(function, context, Arriving::Record(record));
    the_record_of_the_call_is_in(None);
    the_record_of_the_call_lies(None);
}

extern "system" fn record_in_shared_buffer<const FUNCTION: usize>(context: usize, record_address: usize) {
    let function = DrawFunction::ALL[FUNCTION];
    let ArgumentReading::RecordInSharedBuffer { places, image_base } = reading_of(function) else {
        unreachable!("each seam is routed to the code of its own form");
    };
    // SAFETY: the places are read from the image mapped at this base.
    let record = unsafe { shared_record(places, *image_base, record_address) };
    the_record_of_the_call_is_in(Some(RecordIsIn::TheGamesOwnBufferOfRecords));
    // How many bytes the record has follows from what it names, once that is known.
    let kind = routed_function(function).get().and_then(|routed| routed.record_kind);
    the_record_of_the_call_lies(kind.map(|kind| RecordLies::AtAnAddress {
        address: record_address as u64,
        byte_count: match kind {
            RecordKind::Plain => 16,
            RecordKind::Indexed => 20,
            RecordKind::Mesh => 12,
        },
    }));
    draw(function, context, Arriving::Record(record));
    the_record_of_the_call_is_in(None);
    the_record_of_the_call_lies(None);
}

extern "system" fn indexed_once(context: usize, index_count: u32, first_index: u32, base_vertex: i32) {
    let call = DrawCall::Indexed {
        index_count,
        instance_count: 1,
        first_index,
        base_vertex,
        first_instance: 0,
    };
    draw(DrawFunction::IndexedOnce, context, Arriving::Call(call));
}

extern "system" fn indexed_instanced(context: usize, index_count: u32, instance_count: u32, first_index: u32, base_vertex: i32) {
    let call = DrawCall::Indexed {
        index_count,
        instance_count,
        first_index,
        base_vertex,
        first_instance: 0,
    };
    draw(DrawFunction::IndexedInstanced, context, Arriving::Call(call));
}

extern "system" fn mesh_row(context: usize, threadgroup_count: u32) {
    let call = DrawCall::Mesh {
        threadgroup_counts: [threadgroup_count, 1, 1],
    };
    draw(DrawFunction::MeshRow, context, Arriving::Call(call));
}

fn argument_reading(function: DrawFunction, game: &LocatedGame<'_>) -> Result<ArgumentReading, NotRouted> {
    Ok(match function.argument_form() {
        ArgumentForm::Given => ArgumentReading::Given,
        ArgumentForm::RecordInBuffer => {
            ArgumentReading::RecordInBuffer(RecordPlaces::from_fields(|field| game.field(field)).map_err(NotRouted::RecordPlaces)?)
        }
        ArgumentForm::RecordInSharedBuffer => ArgumentReading::RecordInSharedBuffer {
            places: SharedRecords::from_fields(|field| game.field(field)).map_err(NotRouted::RecordPlaces)?,
            image_base: game.base,
        },
    })
}

/// What the records name that `function` draws from: a mesh function draws threadgroups, and
/// either function of a pair with one code draws what the signature it hands on was made for.
fn record_kind(function: DrawFunction, game: &LocatedGame<'_>) -> Result<Option<RecordKind>, NotRouted> {
    Ok(match function {
        DrawFunction::MeshRecordInBuffer | DrawFunction::MeshRecordInSharedBuffer => Some(RecordKind::Mesh),
        DrawFunction::EitherRecordInBufferFirst
        | DrawFunction::EitherRecordInBufferSecond
        | DrawFunction::EitherRecordInSharedBufferFirst
        | DrawFunction::EitherRecordInSharedBufferSecond => {
            Some(record_signatures::record_kind_of(function.seam_name(), |field| game.field(field)).map_err(NotRouted::RecordKind)?)
        }
        _ => None,
    })
}

/// Routes the seam of one draw function; the passes are taken with the first. On an error
/// nothing is routed.
///
/// # Safety
/// `game` must be the running game's image with its code in place, and `seam` the installed
/// seam of this draw function in it.
pub unsafe fn route_draw(
    function: DrawFunction,
    game: &LocatedGame<'_>,
    seam: &Seam,
    host: &HostServices,
    lists: &'static dyn PlaceInAList,
) -> Result<(), NotRouted> {
    super::places_of_passes::follow(game).map_err(|error| NotRouted::Passes(format!("{error:?}")))?;
    // SAFETY: passed on from the caller.
    unsafe { super::render_pass::take_passes(game, host, lists) }.map_err(|error| NotRouted::Passes(format!("{error:?}")))?;
    let routed = RoutedFunction {
        reading: argument_reading(function, game)?,
        record_kind: record_kind(function, game)?,
    };
    routed_function(function).set(routed).map_err(|_| NotRouted::RoutedBefore)?;
    let replacement = match function {
        DrawFunction::Vertices => vertices as *const (),
        DrawFunction::IndexedOnce => indexed_once as *const (),
        DrawFunction::IndexedInstanced => indexed_instanced as *const (),
        DrawFunction::MeshRow => mesh_row as *const (),
        DrawFunction::MeshRecordInBuffer => record_in_buffer::<{ DrawFunction::MeshRecordInBuffer as usize }> as *const (),
        DrawFunction::EitherRecordInBufferFirst => record_in_buffer::<{ DrawFunction::EitherRecordInBufferFirst as usize }> as *const (),
        DrawFunction::EitherRecordInBufferSecond => record_in_buffer::<{ DrawFunction::EitherRecordInBufferSecond as usize }> as *const (),
        DrawFunction::MeshRecordInSharedBuffer => {
            record_in_shared_buffer::<{ DrawFunction::MeshRecordInSharedBuffer as usize }> as *const ()
        }
        DrawFunction::EitherRecordInSharedBufferFirst => {
            record_in_shared_buffer::<{ DrawFunction::EitherRecordInSharedBufferFirst as usize }> as *const ()
        }
        DrawFunction::EitherRecordInSharedBufferSecond => {
            record_in_shared_buffer::<{ DrawFunction::EitherRecordInSharedBufferSecond as usize }> as *const ()
        }
    };
    seam.route_to(replacement as usize);
    Ok(())
}
