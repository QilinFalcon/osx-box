//! What a context has bound for a draw, read whole from the context: the input of the layer's
//! own recorder of a pass (`crate::pass::render_run`), which keeps its own notes of what its
//! list holds.
//!
//! The places are those the game's flush of a draw's state reads (`docs/graphics-interface/layer-spec.md` section
//! 81). Only what the context was told is read: its notes of what the game sent last, and its
//! bits of what changed, belong to the game's flush and are no input of ours.
use crate::pass::bound::{
    BoundArguments, BoundBuffer, BoundDrawState, BoundIndexBuffer, BoundPreparedStates, BoundScissor, BoundVertexBuffer, BoundViewport,
    PipelineObject,
};
use crate::pass::render_run::GamesIndexLists;

/// Where the context keeps the pipeline object it was given, and how it waits for one that
/// another thread of the game is still making.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PipelinePlaces {
    object_in_context: usize,
    /// While this byte of the context has this value, the game waits for an object that is
    /// not ready yet.
    awaited_in_context: usize,
    awaited_value: u8,
    ready_in_object: usize,
    pipeline_in_object: usize,
}

/// Where a buffer of sga says where its memory is and how large it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BufferPlaces {
    address: usize,
    element_size_word: usize,
    element_size_bits: u16,
    element_count: usize,
}

/// The addresses of the two words of the image that hold the index lists the game draws
/// quads and a polygon through: a buffer of sga each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct OwnIndexListPlaces {
    quads: usize,
    polygon: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct VertexBufferPlaces {
    count_in_context: usize,
    buffers_in_context: usize,
    /// One word per buffer: the stride below, the place of the first vertex above the shift.
    strides_and_offsets_in_context: usize,
    offset_shift: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DepthBoundsPlaces {
    told_in_context: usize,
    state_number_in_context: usize,
    /// The address of the game's table of depth states, and where its first state stands in it.
    states: usize,
    first_state_in_states: usize,
    tests_bounds_in_state: usize,
}

/// Where the context, a pipeline object and a buffer keep what a draw runs with. From
/// discovery; addresses are those of the image the game runs from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DrawStatePlaces {
    bound_program_in_context: usize,
    pipeline: PipelinePlaces,
    buffer: BufferPlaces,
    index_buffer_in_context: usize,
    own_index_lists: OwnIndexListPlaces,
    vertex_buffers: VertexBufferPlaces,
    depth_bounds: DepthBoundsPlaces,
    primitive_in_context: usize,
    shading_rate_in_context: usize,
    stencil_reference_in_context: usize,
    sample_mask_in_context: usize,
    blend_factor_in_context: usize,
    scissor_in_context: usize,
    viewport_in_context: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlacesError {
    FieldNotKnown { field: &'static str },
    FieldOutOfRange { field: &'static str, value: i64 },
}

impl DrawStatePlaces {
    /// `value_of` gives the value of a field by its name, or nothing when discovery could not
    /// read it for sure. `image_base` is where the game's image is mapped.
    pub fn from_fields(value_of: impl Fn(&str) -> Option<i64>, image_base: usize) -> Result<Self, PlacesError> {
        let known = |field: &'static str| value_of(field).ok_or(PlacesError::FieldNotKnown { field });
        let out_of_range = |field, value| PlacesError::FieldOutOfRange { field, value };
        let place = |field: &'static str| -> Result<usize, PlacesError> {
            let value = known(field)?;
            usize::try_from(value).map_err(|_| out_of_range(field, value))
        };
        let shift = |field: &'static str| -> Result<u32, PlacesError> {
            let value = known(field)?;
            u32::try_from(value)
                .ok()
                .filter(|shift| *shift < u64::BITS)
                .ok_or(out_of_range(field, value))
        };
        Ok(Self {
            bound_program_in_context: place("draw_bound_program")?,
            pipeline: PipelinePlaces {
                object_in_context: place("draw_pipeline_object")?,
                awaited_in_context: place("draw_pipeline_awaited")?,
                awaited_value: {
                    let value = known("draw_pipeline_awaited_value")?;
                    u8::try_from(value).map_err(|_| out_of_range("draw_pipeline_awaited_value", value))?
                },
                ready_in_object: place("pipeline_object_ready")?,
                pipeline_in_object: place("pipeline_object_pipeline")?,
            },
            buffer: BufferPlaces {
                address: place("buffer_address")?,
                element_size_word: place("buffer_element_size_word")?,
                element_size_bits: {
                    let value = known("buffer_element_size_bits")?;
                    u16::try_from(value).map_err(|_| out_of_range("buffer_element_size_bits", value))?
                },
                element_count: place("buffer_element_count")?,
            },
            index_buffer_in_context: place("draw_index_buffer")?,
            own_index_lists: OwnIndexListPlaces {
                quads: image_base + place("quads_index_list")?,
                polygon: image_base + place("polygon_index_list")?,
            },
            vertex_buffers: VertexBufferPlaces {
                count_in_context: place("draw_vertex_buffer_count")?,
                buffers_in_context: place("draw_vertex_buffers")?,
                strides_and_offsets_in_context: place("draw_vertex_buffer_strides_and_offsets")?,
                offset_shift: shift("vertex_buffer_offset_shift")?,
            },
            depth_bounds: DepthBoundsPlaces {
                told_in_context: place("draw_depth_bounds")?,
                state_number_in_context: place("draw_depth_state_number")?,
                states: image_base + place("depth_states")?,
                first_state_in_states: place("depth_states_first")?,
                tests_bounds_in_state: place("depth_state_tests_bounds")?,
            },
            primitive_in_context: place("primitive_type")?,
            shading_rate_in_context: place("draw_shading_rate")?,
            stencil_reference_in_context: place("draw_stencil_reference")?,
            sample_mask_in_context: place("draw_sample_mask")?,
            blend_factor_in_context: place("draw_blend_factor")?,
            scissor_in_context: place("draw_scissor")?,
            viewport_in_context: place("draw_viewport")?,
        })
    }
}

/// # Safety
/// `base + place` must be readable memory that holds a `Value`.
unsafe fn read<Value: Copy>(base: usize, place: usize) -> Value {
    // SAFETY: passed on from the caller.
    unsafe { ((base + place) as *const Value).read_unaligned() }
}

/// A buffer of sga: where its memory is, and how many bytes one element and all of them take.
///
/// # Safety
/// `buffer` must be a live buffer of sga.
unsafe fn buffer_told(places: &BufferPlaces, buffer: usize) -> (u64, u32, u32) {
    // SAFETY: places inside the caller's live buffer.
    unsafe {
        let element_byte_count = u32::from(read::<u16>(buffer, places.element_size_word) & places.element_size_bits);
        let byte_count = read::<u32>(buffer, places.element_count).wrapping_mul(element_byte_count);
        (read::<u64>(buffer, places.address), byte_count, element_byte_count)
    }
}

/// A buffer of sga as an index buffer; nothing for no buffer.
///
/// # Safety
/// `buffer` must be nothing or a live buffer of sga.
unsafe fn index_buffer_told(places: &BufferPlaces, buffer: usize) -> Option<BoundIndexBuffer> {
    if buffer == 0 {
        return None;
    }
    // SAFETY: passed on from the caller.
    let (address, byte_count, index_byte_count) = unsafe { buffer_told(places, buffer) };
    Some(BoundIndexBuffer {
        buffer: BoundBuffer { address, byte_count },
        index_byte_count,
    })
}

/// The index lists the game's function for a draw of vertices without indices puts in place
/// of the context's index buffer, read where that function reads them. The context's own
/// index buffer is not what such a draw reads: it is whatever an earlier draw left there.
///
/// # Safety
/// `places` must be read from the image the running game is mapped from, with its base.
pub unsafe fn games_index_lists(places: &DrawStatePlaces) -> GamesIndexLists {
    // SAFETY: two words of the mapped image's data; the buffers they hold live as long as
    // the game draws.
    let list = |word_in_image: usize| unsafe { index_buffer_told(&places.buffer, read::<usize>(word_in_image, 0)) };
    GamesIndexLists {
        quads: list(places.own_index_lists.quads),
        polygon: list(places.own_index_lists.polygon),
    }
}

/// The pipeline object the game's flush takes its pipeline from: the one the context holds
/// once it is ready, or once the context no longer waits for it.
///
/// # Safety
/// `context` must be a live graphics context that holds a pipeline object.
unsafe fn object_waited_for(places: &PipelinePlaces, context: usize) -> usize {
    /// An object is ready when the highest bit of its byte is set (the game tests the sign).
    const READY_BIT: u8 = 0x80;
    // SAFETY: places inside the caller's live context and the pipeline object it holds; another
    // thread of the game sets the byte of the object, as for the game's own wait.
    unsafe {
        if read::<u8>(context, places.awaited_in_context) == places.awaited_value {
            loop {
                let object = read::<usize>(context, places.object_in_context);
                if std::ptr::read_volatile((object + places.ready_in_object) as *const u8) & READY_BIT != 0 {
                    return object;
                }
                std::hint::spin_loop();
                if std::ptr::read_volatile((context + places.awaited_in_context) as *const u8) == 0 {
                    break;
                }
            }
        }
        read::<usize>(context, places.object_in_context)
    }
}

/// Why the state of a draw is not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StateNotRead {
    NoProgramBound,
    /// The pipeline object holds no pipeline.
    ObjectWithoutPipeline,
}

/// The program `context` has bound for its next draw; zero for none.
///
/// # Safety
/// `context` must be a live graphics context of the game.
pub unsafe fn bound_program(places: &DrawStatePlaces, context: usize) -> usize {
    // SAFETY: a place inside the caller's live context.
    unsafe { read::<usize>(context, places.bound_program_in_context) }
}

/// Everything `context` has bound for its next draw besides the targets. The arguments are
/// read by the caller for the program bound (`crate::reading::arguments::read_bound_arguments`,
/// or with tables of its own: `read_bound_arguments_with_tables`). A context that was told no
/// pipeline object draws with a pipeline the game looks up by a key of the state:
/// `pipeline_of_the_key` is asked for it then, and only then. `prepared_states_of` reads the
/// two prepared states of the draw, given the pipeline object the context was told or nothing
/// (`crate::render::prepared_states::prepared_states_of_a_draw`).
///
/// # Safety
/// `context` must be a live graphics context of the game whose layout `places` describe, read
/// on the thread that records into it, in the image the places' addresses are of. The buffers
/// and the pipeline object it holds must be alive.
pub unsafe fn bound_draw_state_from(
    places: &DrawStatePlaces,
    context: usize,
    pipeline_of_the_key: impl FnOnce() -> Result<PipelineObject, StateNotRead>,
    prepared_states_of: impl FnOnce(Option<usize>) -> BoundPreparedStates,
    arguments_of: impl FnOnce(usize) -> BoundArguments,
) -> Result<BoundDrawState, StateNotRead> {
    // SAFETY (all reads below): places inside the caller's live context, the objects it
    // holds, and a table of the image.
    unsafe {
        let program = read::<usize>(context, places.bound_program_in_context);
        if program == 0 {
            return Err(StateNotRead::NoProgramBound);
        }
        let pipeline = &places.pipeline;
        let (pipeline_object, told_object) = match read::<usize>(context, pipeline.object_in_context) {
            0 => (pipeline_of_the_key()?, None),
            _ => {
                let told = object_waited_for(pipeline, context);
                match read::<usize>(told, pipeline.pipeline_in_object) {
                    0 => return Err(StateNotRead::ObjectWithoutPipeline),
                    object => (PipelineObject(object), Some(told)),
                }
            }
        };

        let index_buffer = index_buffer_told(&places.buffer, read::<usize>(context, places.index_buffer_in_context));

        let slots = &places.vertex_buffers;
        let slot_count = read::<u32>(context, slots.count_in_context) as usize;
        let vertex_buffers = (0..slot_count)
            .map(|slot| {
                let word = slot * size_of::<u64>();
                let buffer = read::<usize>(context, slots.buffers_in_context + word);
                if buffer == 0 {
                    return None;
                }
                let stride_and_offset = read::<u64>(context, slots.strides_and_offsets_in_context + word);
                let offset = stride_and_offset >> slots.offset_shift;
                let (address, byte_count, _) = buffer_told(&places.buffer, buffer);
                Some(BoundVertexBuffer {
                    buffer: BoundBuffer {
                        address: address.wrapping_add(offset),
                        byte_count: byte_count.wrapping_sub(offset as u32),
                    },
                    stride: stride_and_offset as u32,
                })
            })
            .collect();

        let bounds = &places.depth_bounds;
        let state_number = usize::from(read::<u16>(context, bounds.state_number_in_context));
        let depth_state = read::<usize>(bounds.states, bounds.first_state_in_states + state_number * size_of::<usize>());
        let depth_bounds = match read::<u32>(depth_state, bounds.tests_bounds_in_state) {
            0 => None,
            _ => Some(read::<[f32; 2]>(context, bounds.told_in_context)),
        };

        Ok(BoundDrawState {
            pipeline: pipeline_object,
            primitive: read(context, places.primitive_in_context),
            index_buffer,
            vertex_buffers,
            viewport: BoundViewport(read(context, places.viewport_in_context)),
            scissor: BoundScissor(read(context, places.scissor_in_context)),
            stencil_reference: read(context, places.stencil_reference_in_context),
            blend_factor: read(context, places.blend_factor_in_context),
            quad_mask: read(context, places.sample_mask_in_context),
            depth_bounds,
            shading_rate: read(context, places.shading_rate_in_context),
            prepared_states: prepared_states_of(told_object),
            arguments: arguments_of(program),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::translation::fixed_state::prepared_states_that_test_nothing;

    const WORD: usize = size_of::<u64>();
    /// Places in the test context, in bytes.
    const PROGRAM: usize = 8;
    const PRIMITIVE: usize = 16;
    const AWAITED: usize = 18;
    const DEPTH_STATE_NUMBER: usize = 20;
    const SHADING_RATE: usize = 24;
    const PIPELINE_OBJECT: usize = 32;
    const SAMPLE_MASK: usize = 56;
    const INDEX_BUFFER: usize = 72;
    const VERTEX_BUFFER_COUNT: usize = 80;
    const VERTEX_BUFFERS: usize = 88;
    const STRIDES_AND_OFFSETS: usize = 104;
    const STENCIL_REFERENCE: usize = 120;
    const BLEND_FACTOR: usize = 128;
    const DEPTH_BOUNDS: usize = 160;
    const VIEWPORT: usize = 176;
    const SCISSOR: usize = 224;
    const CONTEXT_BYTE_COUNT: usize = 256;
    /// Places in the test pipeline object.
    const PIPELINE_IN_OBJECT: usize = 0;
    const READY_IN_OBJECT: usize = 8;
    const AWAITED_VALUE: u8 = 1;
    const PROGRAM_OF_THE_TEST: usize = 0x9000;
    const PIPELINE_OF_THE_TEST: usize = 0x7000;
    /// Words of the test image.
    const QUADS_LIST_WORD: usize = 0;
    const POLYGON_LIST_WORD: usize = 3;

    #[repr(C, align(8))]
    struct Bytes<const COUNT: usize>([u8; COUNT]);

    fn write<Value: Copy>(base: usize, place: usize, value: Value) {
        // SAFETY: every caller writes inside a block of the test it owns.
        unsafe { ((base + place) as *mut Value).write_unaligned(value) }
    }

    /// What stands in for the game: a context, the table of depth states in its image, one
    /// depth state, and a pipeline object.
    struct Game {
        context: Box<Bytes<CONTEXT_BYTE_COUNT>>,
        /// The table of the image: one word before the first state, as in the game. Its first
        /// and its last word stand in for the words that hold the game's two index lists.
        depth_states: Box<[usize; 4]>,
        depth_state: Box<[u32; 2]>,
        pipeline_object: Box<Bytes<16>>,
        buffers: Vec<Box<Bytes<24>>>,
    }

    impl Game {
        /// A program bound, a ready pipeline object given, depth state number 1 chosen.
        fn new() -> Self {
            let mut game = Self {
                context: Box::new(Bytes([0; CONTEXT_BYTE_COUNT])),
                depth_states: Box::new([0; 4]),
                depth_state: Box::new([0, 0]),
                pipeline_object: Box::new(Bytes([0; 16])),
                buffers: Vec::new(),
            };
            game.depth_states[2] = game.depth_state.as_ptr() as usize;
            game.set(DEPTH_STATE_NUMBER, 1u16);
            game.set(PROGRAM, PROGRAM_OF_THE_TEST);
            game.set(PIPELINE_OBJECT, game.pipeline_object.0.as_ptr() as usize);
            let object = game.pipeline_object.0.as_mut_ptr() as usize;
            write(object, PIPELINE_IN_OBJECT, PIPELINE_OF_THE_TEST);
            write(object, READY_IN_OBJECT, 0x80u8);
            game
        }

        fn context(&self) -> usize {
            self.context.0.as_ptr() as usize
        }

        fn set<Value: Copy>(&mut self, place: usize, value: Value) {
            write(self.context.0.as_mut_ptr() as usize, place, value);
        }

        /// A buffer of sga (address at 0, element count at 8, element size word at 12), kept alive.
        fn buffer(&mut self, address: u64, element_count: u32, element_byte_count: u16) -> usize {
            let mut bytes = Box::new(Bytes([0; 24]));
            let base = bytes.0.as_mut_ptr() as usize;
            write(base, 0, address);
            write(base, 8, element_count);
            // The bits above the size are other flags of the buffer.
            write(base, 12, element_byte_count | 0xf000);
            self.buffers.push(bytes);
            base
        }

        /// The image is taken to start at the table of depth states.
        fn places(&self) -> DrawStatePlaces {
            let fields = [
                ("draw_bound_program", PROGRAM),
                ("primitive_type", PRIMITIVE),
                ("draw_shading_rate", SHADING_RATE),
                ("draw_pipeline_object", PIPELINE_OBJECT),
                ("draw_pipeline_awaited", AWAITED),
                ("draw_pipeline_awaited_value", usize::from(AWAITED_VALUE)),
                ("pipeline_object_ready", READY_IN_OBJECT),
                ("pipeline_object_pipeline", PIPELINE_IN_OBJECT),
                ("draw_sample_mask", SAMPLE_MASK),
                ("buffer_address", 0),
                ("buffer_element_count", 8),
                ("buffer_element_size_word", 12),
                ("buffer_element_size_bits", 0xfff),
                ("draw_index_buffer", INDEX_BUFFER),
                ("quads_index_list", QUADS_LIST_WORD * WORD),
                ("polygon_index_list", POLYGON_LIST_WORD * WORD),
                ("draw_vertex_buffer_count", VERTEX_BUFFER_COUNT),
                ("draw_vertex_buffers", VERTEX_BUFFERS),
                ("draw_vertex_buffer_strides_and_offsets", STRIDES_AND_OFFSETS),
                ("vertex_buffer_offset_shift", 32),
                ("draw_stencil_reference", STENCIL_REFERENCE),
                ("draw_blend_factor", BLEND_FACTOR),
                ("draw_depth_state_number", DEPTH_STATE_NUMBER),
                ("depth_states", 0),
                ("depth_states_first", WORD),
                ("depth_state_tests_bounds", 4),
                ("draw_depth_bounds", DEPTH_BOUNDS),
                ("draw_viewport", VIEWPORT),
                ("draw_scissor", SCISSOR),
            ];
            DrawStatePlaces::from_fields(
                |name| fields.iter().find(|(field, _)| *field == name).map(|(_, value)| *value as i64),
                self.depth_states.as_ptr() as usize,
            )
            .unwrap()
        }

        fn state(&self) -> Result<BoundDrawState, StateNotRead> {
            // SAFETY: the context, its objects and the table are blocks this test owns, laid
            // out as the places say.
            unsafe {
                bound_draw_state_from(
                    &self.places(),
                    self.context(),
                    || Err(StateNotRead::ObjectWithoutPipeline),
                    |_| prepared_states_that_test_nothing(),
                    |_| Vec::new(),
                )
            }
        }
    }

    #[test]
    fn a_field_discovery_did_not_read_is_named() {
        assert_eq!(
            DrawStatePlaces::from_fields(|_| None, 0),
            Err(PlacesError::FieldNotKnown {
                field: "draw_bound_program"
            })
        );
    }

    #[test]
    fn without_a_program_nothing_is_read() {
        let mut game = Game::new();
        game.set(PROGRAM, 0usize);
        assert_eq!(game.state(), Err(StateNotRead::NoProgramBound));
    }

    #[test]
    fn a_caller_that_knows_the_pipeline_of_the_key_is_asked_only_without_an_object() {
        const OF_THE_KEY: PipelineObject = PipelineObject(0x7700);
        let mut game = Game::new();
        let state = |game: &Game, asked: &std::cell::Cell<u32>| {
            let of_the_key = || {
                asked.set(asked.get() + 1);
                Ok(OF_THE_KEY)
            };
            // SAFETY: as in `Game::state`.
            unsafe {
                bound_draw_state_from(
                    &game.places(),
                    game.context(),
                    of_the_key,
                    |_| prepared_states_that_test_nothing(),
                    |_| Vec::new(),
                )
            }
        };
        let asked = std::cell::Cell::new(0);
        assert_ne!(state(&game, &asked).unwrap().pipeline, OF_THE_KEY);
        assert_eq!(asked.get(), 0);
        game.set(PIPELINE_OBJECT, 0usize);
        // The context is read and never written: what the game's flush notes in it of its own
        // lookup (the object it got, the pipeline it set last) stays the game's.
        let context_before = game.context.0;
        assert_eq!(state(&game, &asked).unwrap().pipeline, OF_THE_KEY);
        assert_eq!(asked.get(), 1);
        assert!(game.context.0 == context_before);
    }

    #[test]
    fn an_object_that_holds_no_pipeline_is_refused() {
        let game = Game::new();
        write(game.pipeline_object.0.as_ptr() as usize, PIPELINE_IN_OBJECT, 0usize);
        assert_eq!(game.state(), Err(StateNotRead::ObjectWithoutPipeline));
    }

    #[test]
    fn an_object_that_is_not_ready_is_taken_once_the_context_no_longer_waits() {
        let mut game = Game::new();
        write(game.pipeline_object.0.as_ptr() as usize, READY_IN_OBJECT, 0u8);
        // The context does not wait (any value but the awaited one): the object is taken as it is.
        game.set(AWAITED, 0u8);
        assert_eq!(game.state().unwrap().pipeline, PipelineObject(PIPELINE_OF_THE_TEST));
        // It waits and the object is ready: taken at once.
        write(game.pipeline_object.0.as_ptr() as usize, READY_IN_OBJECT, 0x80u8);
        game.set(AWAITED, AWAITED_VALUE);
        assert_eq!(game.state().unwrap().pipeline, PipelineObject(PIPELINE_OF_THE_TEST));
    }

    #[test]
    fn what_the_context_was_told_is_read_as_told() {
        let mut game = Game::new();
        game.set(PRIMITIVE, 4u8);
        game.set(SHADING_RATE, 0x0001_0205u32);
        game.set(SAMPLE_MASK, 0xfu64);
        game.set(STENCIL_REFERENCE, 0x7fu32);
        game.set(BLEND_FACTOR, [0.25f32, 0.5, 0.75, 1.0]);
        game.set(VIEWPORT, [1.0f32, 2.0, 640.0, 360.0, 0.0, 1.0]);
        game.set(SCISSOR, [3i32, 4, 100, 50]);
        let state = game.state().unwrap();
        assert_eq!(state.pipeline, PipelineObject(PIPELINE_OF_THE_TEST));
        assert_eq!(state.primitive, 4);
        assert_eq!(state.shading_rate, 0x0001_0205);
        assert_eq!(state.quad_mask, 0xf);
        assert_eq!(state.stencil_reference, 0x7f);
        assert_eq!(state.blend_factor, [0.25, 0.5, 0.75, 1.0]);
        assert_eq!(state.viewport, BoundViewport([1.0, 2.0, 640.0, 360.0, 0.0, 1.0]));
        assert_eq!(state.scissor, BoundScissor([3, 4, 100, 50]));
        assert_eq!(state.index_buffer, None);
        assert!(state.vertex_buffers.is_empty());
        assert!(state.arguments.is_empty());
    }

    #[test]
    fn the_index_buffer_comes_with_its_size_and_the_size_of_an_index() {
        let mut game = Game::new();
        let buffer = game.buffer(0x1_0000, 300, 2);
        game.set(INDEX_BUFFER, buffer);
        assert_eq!(
            game.state().unwrap().index_buffer,
            Some(BoundIndexBuffer {
                buffer: BoundBuffer {
                    address: 0x1_0000,
                    byte_count: 600
                },
                index_byte_count: 2,
            })
        );
    }

    #[test]
    fn the_games_own_index_lists_are_read_from_the_image_and_not_from_the_context() {
        let mut game = Game::new();
        let of_the_context = game.buffer(0x1_0000, 3, 2);
        game.set(INDEX_BUFFER, of_the_context);
        // SAFETY: as in `Game::state`.
        let lists = |game: &Game| unsafe { games_index_lists(&game.places()) };
        assert_eq!(lists(&game), GamesIndexLists::default());

        game.depth_states[QUADS_LIST_WORD] = game.buffer(0x5_0000, 6000, 2);
        game.depth_states[POLYGON_LIST_WORD] = game.buffer(0x6_0000, 900, 4);
        let list = |address, byte_count, index_byte_count| {
            Some(BoundIndexBuffer {
                buffer: BoundBuffer { address, byte_count },
                index_byte_count,
            })
        };
        assert_eq!(
            lists(&game),
            GamesIndexLists {
                quads: list(0x5_0000, 12_000, 2),
                polygon: list(0x6_0000, 3600, 4),
            }
        );
    }

    #[test]
    fn vertex_buffers_start_at_their_first_vertex_and_an_empty_slot_stays_empty() {
        let mut game = Game::new();
        let buffer = game.buffer(0x2_0000, 10, 16);
        game.set(VERTEX_BUFFER_COUNT, 2u32);
        game.set(VERTEX_BUFFERS + WORD, buffer);
        // Stride 16, first vertex 32 bytes into the buffer.
        game.set(STRIDES_AND_OFFSETS + WORD, 32u64 << 32 | 16);
        assert_eq!(
            game.state().unwrap().vertex_buffers,
            vec![
                None,
                Some(BoundVertexBuffer {
                    buffer: BoundBuffer {
                        address: 0x2_0020,
                        byte_count: 128
                    },
                    stride: 16,
                })
            ]
        );
    }

    #[test]
    fn depth_bounds_are_read_only_when_the_depth_state_tests_them() {
        let mut game = Game::new();
        game.set(DEPTH_BOUNDS, [0.25f32, 0.75]);
        assert_eq!(game.state().unwrap().depth_bounds, None);
        game.depth_state[1] = 1;
        assert_eq!(game.state().unwrap().depth_bounds, Some([0.25, 0.75]));
    }

    #[test]
    fn the_prepared_states_are_asked_for_the_object_the_context_was_told_or_for_none() {
        let mut game = Game::new();
        let asked_for = |game: &Game| {
            let mut asked_for = None;
            let of_the_key = || Ok(PipelineObject(0x7700));
            let prepared = |told: Option<usize>| {
                asked_for = Some(told);
                prepared_states_that_test_nothing()
            };
            // SAFETY: as in `Game::state`.
            unsafe { bound_draw_state_from(&game.places(), game.context(), of_the_key, prepared, |_| Vec::new()) }.unwrap();
            asked_for.unwrap()
        };
        assert_eq!(asked_for(&game), Some(game.pipeline_object.0.as_ptr() as usize));
        game.set(PIPELINE_OBJECT, 0usize);
        assert_eq!(asked_for(&game), None);
    }

    #[test]
    fn the_arguments_are_asked_for_the_program_bound() {
        let game = Game::new();
        let mut asked_for = None;
        // SAFETY: as in `Game::state`.
        let state = unsafe {
            bound_draw_state_from(
                &game.places(),
                game.context(),
                || Err(StateNotRead::ObjectWithoutPipeline),
                |_| prepared_states_that_test_nothing(),
                |program| {
                    asked_for = Some(program);
                    Vec::new()
                },
            )
        };
        assert!(state.is_ok());
        assert_eq!(asked_for, Some(PROGRAM_OF_THE_TEST));
    }
}
