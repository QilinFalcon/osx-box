//! One recorded list: what the Windows side hands to the native side in one crossing. Its
//! commands as words (`crate::words`), and beside them the list's own upload bytes: small data
//! only this list reads (argument buffers), which the host copies once into memory the GPU sees
//! and which lives as long as the list's command buffer. A command names such data by its offset.
//!
//! `native/metal4_encoder.h` holds the same numbers for the native side; a test compares the
//! two files.
//!
//! A list is for one encoder: a compute encoder or a render encoder. Each command belongs to
//! one of the two (`Command::encoder`), and the native side refuses a list that holds a command
//! of the other. A render list is encoded into a pass the host has open, with the host's
//! pipeline and fixed state; the list brings the arguments of each stage and the draws. A list
//! that is a whole render pass is `crate::pass_list`.
//!
//! A compute list also holds copies between textures. They are work of the blit stage of the
//! same encoder, so a barrier of the list orders them against its dispatches.
use crate::GpuAddress;
use crate::arguments::ArgumentTableIndex;
use crate::ray_words::{RayCommand, read_ray_command, write_ray_command};
use crate::render_pass::TextureHandle;
use crate::stages::{Stages, Visibility};
pub use crate::words::{AddressWord, FORMAT_MARK, LateWords, ListError, RecordedList, UPLOAD_PIECE_ALIGNMENT_BYTE_COUNT, UploadOffset};
use crate::words::{ListWriter, RawCommand, raw_commands};

const KIND_SET_COMPUTE_PIPELINE: u64 = 1;
const KIND_SET_ARGUMENT_ADDRESS: u64 = 2;
const KIND_BARRIER: u64 = 3;
const KIND_DISPATCH: u64 = 4;
const KIND_SET_ARGUMENT_TO_UPLOAD: u64 = 6;
const KIND_SET_STAGE_ARGUMENT_ADDRESS: u64 = 7;
const KIND_SET_STAGE_ARGUMENT_TO_UPLOAD: u64 = 8;
const KIND_DRAW_MESH_THREADGROUPS: u64 = 9;
// 10 to 26 are the commands of a list that is a whole render pass (`crate::pass_words`).
const KIND_COPY_TEXTURE: u64 = 27;
const KIND_COPY_TEXTURE_LEVEL: u64 = 28;
const KIND_COPY_TEXTURE_BOX: u64 = 29;
const KIND_COPY_TEXTURE_BOX_AS_BYTES: u64 = 31;
const KIND_COPY_BUFFER: u64 = 32;
const KIND_COPY_BUFFER_TO_TEXTURE: u64 = 33;
const KIND_COPY_TEXTURE_TO_BUFFER: u64 = 34;
// 35 is a command of a pass list.
const KIND_DISPATCH_BY_A_BOUNDED_RECORD: u64 = 36;
// 37 is a command of a pass list.
const KIND_BOUND_A_RECORD: u64 = 38;

/// What the GPU writes for a dispatch by a bounded record starts at a multiple of this in the
/// list's upload bytes, and no other piece shares such a stretch with it: what the GPU writes
/// lies apart from what was written for it.
pub const BOUNDED_RECORD_ALIGNMENT_BYTE_COUNT: usize = 64;
/// The parameters of the bound: three numbers of 32 bits (`BoundsOfADispatchRecord::parameters`).
pub const BOUND_PARAMETERS_BYTE_COUNT: usize = 12;
/// The bounded copy: the three threadgroup counts.
pub const BOUNDED_RECORD_BYTE_COUNT: usize = 12;
/// The word a list adds the threads of its dispatches by bounded records up in.
pub const THREADS_OF_THE_LIST_BYTE_COUNT: usize = 4;

/// What a record of a dispatch is held against before anything runs by it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundsOfADispatchRecord {
    /// The most the three counts multiplied may be.
    pub most_threadgroups: u32,
    /// The most threads all dispatches by bounded records of one list may run together.
    pub most_threads_of_the_list: u32,
}

/// Where a dispatch by a bounded record has its bounds, its copy and the word of its list, in
/// the list's upload bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlacesOfABoundedRecord {
    pub parameters: UploadOffset,
    pub results: UploadOffset,
    pub threads_of_the_list: UploadOffset,
}

impl BoundsOfADispatchRecord {
    /// The parameters as the kernel reads them: the most threadgroups, the threads of one
    /// threadgroup, the most threads of the list. Nothing where the most threadgroups of
    /// such threadgroups are more threads than a number of 32 bits says.
    fn parameters(self, threads_per_threadgroup: Size) -> Option<[u32; 3]> {
        let [x, y, z] = threads_per_threadgroup;
        let threads_of_a_threadgroup = x.checked_mul(y)?.checked_mul(z)?;
        self.most_threadgroups.checked_mul(threads_of_a_threadgroup)?;
        Some([self.most_threadgroups, threads_of_a_threadgroup, self.most_threads_of_the_list])
    }
}

/// A compute pipeline state, by the name the host has for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PipelineHandle(pub u64);

/// A stage of a render pipeline that has an argument table of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RenderStage {
    Vertex = 0,
    Fragment = 1,
    Mesh = 2,
    Object = 3,
}

impl RenderStage {
    pub const ALL: [RenderStage; 4] = [RenderStage::Vertex, RenderStage::Fragment, RenderStage::Mesh, RenderStage::Object];

    fn from_word(word: u64) -> Option<RenderStage> {
        Self::ALL.into_iter().find(|stage| *stage as u64 == word)
    }
}

/// The sort of encoder a command is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Encoder {
    Compute,
    Render,
}

/// Three counts, along x, y and z.
pub type Size = [u32; 3];

/// One mip level of one slice of a texture, as a copy names it. A slice is a layer of an array
/// or a face of a cube (six for every cube of an array); a 3D texture has slice 0 alone, and
/// its depth is a direction of the level.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct TextureLevel {
    pub texture: TextureHandle,
    pub slice: u32,
    pub mip_level: u32,
}
/// Which work a barrier orders.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BarrierScope {
    /// Work of this encoder waits for work submitted to the queue before this encoder.
    QueueToEncoder = 1,
    /// Later work of this encoder waits for its earlier work.
    EncoderToEncoder = 2,
    /// Work submitted to the queue after this encoder waits for this encoder's work.
    EncoderToQueue = 3,
}

impl BarrierScope {
    fn from_word(word: u64) -> Option<BarrierScope> {
        [Self::QueueToEncoder, Self::EncoderToEncoder, Self::EncoderToQueue]
            .into_iter()
            .find(|scope| *scope as u64 == word)
    }
}

/// A buffer as a copy names it: what the host knows it by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BufferHandle(pub u64);

/// Bytes of a buffer, from `first_byte` on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BufferBytes {
    pub buffer: BufferHandle,
    pub first_byte: u64,
}

impl BufferBytes {
    /// Left open, as an address is (`crate::Address::Late`): for memory of a game, which a
    /// list names by nothing that holds until it runs. `ListRecorder::record` says where the
    /// two words stand (`LateWords`), and whoever submits the list fills in the buffer that
    /// holds the memory then and the first byte in it. A list whose place is still open is
    /// refused: the host knows no buffer by the empty word.
    pub const LATE: Self = Self {
        buffer: BufferHandle(0),
        first_byte: 0,
    };
}

/// How a box of texels lies in the bytes of a buffer: row after row of `row_byte_count` bytes,
/// and for a box with depth image after image of `image_byte_count`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BoxBytes {
    pub bytes: BufferBytes,
    pub row_byte_count: u32,
    pub image_byte_count: u32,
}

/// A copy between two textures, as one command of a list (`Command::CopyTexture`,
/// `CopyTextureLevel`, `CopyTextureBox`, `CopyTextureBoxAsBytes`, where each is described).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextureCopy {
    Whole {
        source: TextureHandle,
        target: TextureHandle,
    },
    Level {
        source: TextureLevel,
        target: TextureLevel,
    },
    Box {
        source: TextureLevel,
        source_origin: Size,
        size: Size,
        target: TextureLevel,
        target_origin: Size,
    },
    BoxAsBytes {
        source: TextureLevel,
        source_origin: Size,
        size: Size,
        target: TextureLevel,
        target_origin: Size,
    },
}

impl TextureCopy {
    /// The texture read.
    pub fn source(&self) -> TextureHandle {
        match *self {
            TextureCopy::Whole { source, .. } => source,
            TextureCopy::Level { source, .. } | TextureCopy::Box { source, .. } | TextureCopy::BoxAsBytes { source, .. } => source.texture,
        }
    }

    /// The texture written.
    pub fn target(&self) -> TextureHandle {
        match *self {
            TextureCopy::Whole { target, .. } => target,
            TextureCopy::Level { target, .. } | TextureCopy::Box { target, .. } | TextureCopy::BoxAsBytes { target, .. } => target.texture,
        }
    }
}

impl From<TextureCopy> for Command {
    fn from(copy: TextureCopy) -> Command {
        match copy {
            TextureCopy::Whole { source, target } => Command::CopyTexture { source, target },
            TextureCopy::Level { source, target } => Command::CopyTextureLevel { source, target },
            TextureCopy::Box {
                source,
                source_origin,
                size,
                target,
                target_origin,
            } => Command::CopyTextureBox {
                source,
                source_origin,
                size,
                target,
                target_origin,
            },
            TextureCopy::BoxAsBytes {
                source,
                source_origin,
                size,
                target,
                target_origin,
            } => Command::CopyTextureBoxAsBytes {
                source,
                source_origin,
                size,
                target,
                target_origin,
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Barrier {
    pub scope: BarrierScope,
    /// The stages whose earlier work must be finished.
    pub after_stages: Stages,
    /// The stages whose later work waits.
    pub before_stages: Stages,
    pub visibility: Visibility,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    SetComputePipeline(PipelineHandle),
    SetArgumentAddress {
        index: ArgumentTableIndex,
        address: GpuAddress,
    },
    /// As `SetArgumentAddress`, with the address of a piece of the list's own upload bytes.
    SetArgumentToUpload {
        index: ArgumentTableIndex,
        offset: UploadOffset,
    },
    Barrier(Barrier),
    /// A dispatch of no threadgroups in some direction runs nothing.
    Dispatch {
        threadgroup_counts: Size,
        threads_per_threadgroup: Size,
    },
    /// A step in front of a dispatch by a bounded record (`DispatchByABoundedRecord`). The
    /// GPU reads the record of the game at `record` once, holds it against the bounds at
    /// `parameters`, and writes the copy at `results`. A record beyond a bound, or one that
    /// would take the threads at `threads_of_the_list` past the list's budget, gives a copy of
    /// zeros, which runs nothing, and is counted by the native side. The three places are in
    /// the list's upload bytes (`ListRecorder::places_of_a_bounded_record` makes them). A step
    /// with no address for its `record` is left out and counted: the copy stays zeros.
    ///
    /// It is work of the dispatch stage, and the list orders it: it waits for what writes the
    /// record, and the dispatch for it, only by barriers of the list. Steps may run side by
    /// side.
    BoundARecord { record: GpuAddress, places: PlacesOfABoundedRecord },
    /// A dispatch whose three threadgroup counts stand in the copy a step of this list wrote
    /// at `results` in the list's upload bytes, with a barrier between the two.
    DispatchByABoundedRecord {
        threads_per_threadgroup: Size,
        results: UploadOffset,
    },
    /// Every level of every slice of `source` to the same level and slice of `target`. The
    /// native side refuses the list unless the two are different textures of one kind, format
    /// and size, with as many levels and slices.
    CopyTexture {
        source: TextureHandle,
        target: TextureHandle,
    },
    /// One whole level to another level of the same format and size, of another texture or of
    /// another slice or level of the same one.
    CopyTextureLevel {
        source: TextureLevel,
        target: TextureLevel,
    },
    /// A box of `size` texels, from `source_origin` in one level to `target_origin` in another
    /// level of the same format. The box holds a texel in every direction and lies inside
    /// both levels; in a format of blocks its corners are corners of blocks or of the level.
    CopyTextureBox {
        source: TextureLevel,
        source_origin: Size,
        size: Size,
        target: TextureLevel,
        target_origin: Size,
    },
    /// A box between two formats whose texels (or blocks) take the same bytes: the bytes of
    /// `size` texels of the source, from `source_origin`, become the texels of the target
    /// from `target_origin`, block for block, through scratch of the host. Metal copies
    /// nothing between two textures of two formats.
    ///
    /// One side may be a plane of a format of depth or stencil, the other then a format of
    /// one texel a block with as many bytes: two for a depth of 16 bits, four for a depth of
    /// floats, one for stencil. Of a format with both planes the plane is the one that fits
    /// the other side's bytes. Never a plane on both sides.
    CopyTextureBoxAsBytes {
        source: TextureLevel,
        source_origin: Size,
        size: Size,
        target: TextureLevel,
        target_origin: Size,
    },
    /// Bytes of one buffer to another, or to another place of the same buffer that does not
    /// overlap them. The native side refuses the list if the host does not know a buffer or
    /// the bytes go on past its end.
    CopyBuffer {
        source: BufferBytes,
        target: BufferBytes,
        byte_count: u64,
    },
    /// A box of `size` texels, laid in the bytes of a buffer, to `target_origin` in a level.
    /// The format holds no depth or stencil; in a format of blocks the box's corners are
    /// corners of blocks or of the level, and a row is whole blocks.
    CopyBufferToTexture {
        source: BoxBytes,
        size: Size,
        target: TextureLevel,
        target_origin: Size,
    },
    /// The other way: a box of a level into the bytes of a buffer.
    CopyTextureToBuffer {
        source: TextureLevel,
        source_origin: Size,
        size: Size,
        target: BoxBytes,
    },
    /// As `SetArgumentAddress`, in the argument table of one stage of the render pipeline, at
    /// a place that stage reads (`ArgumentTableIndex::is_read_by`).
    SetStageArgumentAddress {
        stage: RenderStage,
        index: ArgumentTableIndex,
        address: GpuAddress,
    },
    /// As `SetArgumentToUpload`, in the argument table of one stage of the render pipeline.
    SetStageArgumentToUpload {
        stage: RenderStage,
        index: ArgumentTableIndex,
        offset: UploadOffset,
    },
    /// Threadgroups of the mesh pipeline the host has set. None in some direction draws nothing.
    DrawMeshThreadgroups {
        threadgroup_counts: Size,
        threads_per_object_threadgroup: Size,
        threads_per_mesh_threadgroup: Size,
    },
    /// What makes ray structures (`crate::ray_words`), as work of the acceleration structure
    /// stage and, for the triangles, of the dispatch stage.
    Ray(RayCommand),
}

impl Command {
    pub fn encoder(&self) -> Encoder {
        match self {
            Command::SetComputePipeline(_)
            | Command::SetArgumentAddress { .. }
            | Command::SetArgumentToUpload { .. }
            | Command::Barrier(_)
            | Command::Dispatch { .. }
            | Command::BoundARecord { .. }
            | Command::DispatchByABoundedRecord { .. }
            | Command::CopyTexture { .. }
            | Command::CopyTextureLevel { .. }
            | Command::CopyTextureBox { .. }
            | Command::CopyTextureBoxAsBytes { .. }
            | Command::CopyBuffer { .. }
            | Command::CopyBufferToTexture { .. }
            | Command::CopyTextureToBuffer { .. }
            | Command::Ray(_) => Encoder::Compute,
            Command::SetStageArgumentAddress { .. } | Command::SetStageArgumentToUpload { .. } | Command::DrawMeshThreadgroups { .. } => {
                Encoder::Render
            }
        }
    }
}

/// Collects the commands of one list in the order they are to run.
#[derive(Clone, Debug)]
pub struct ListRecorder {
    writer: ListWriter,
    /// The word the list adds the threads of its dispatches by bounded records up in, once
    /// one was recorded.
    threads_of_the_list: Option<UploadOffset>,
}

impl Default for ListRecorder {
    fn default() -> Self {
        Self::new()
    }
}

impl ListRecorder {
    pub fn new() -> Self {
        Self {
            writer: ListWriter::new(),
            threads_of_the_list: None,
        }
    }

    /// A zeroed piece of the list's upload bytes to fill in, and its place. Nothing if the
    /// list's upload bytes would outgrow what an offset can name.
    pub fn upload(&mut self, byte_count: usize) -> Option<(&mut [u8], UploadOffset)> {
        self.writer.upload(byte_count)
    }

    /// Appends `command`. What comes back says where its open operands stand
    /// (`Address::Late`); for a command without one it holds nothing.
    pub fn record(&mut self, command: Command) -> LateWords {
        self.writer.counted.a_command(&command);
        write_command(&mut self.writer, command)
    }

    /// The places a dispatch by a bounded record (`Command::DispatchByABoundedRecord`) of
    /// threadgroups of this many threads needs in the list's upload bytes, the bounds written.
    /// Nothing if those bytes would outgrow what an offset can name, or the bounds allow more
    /// threads than a number of 32 bits says.
    pub fn places_of_a_bounded_record(
        &mut self,
        threads_per_threadgroup: Size,
        bounds: BoundsOfADispatchRecord,
    ) -> Option<PlacesOfABoundedRecord> {
        let numbers = bounds.parameters(threads_per_threadgroup)?;
        let threads_of_the_list = match self.threads_of_the_list {
            Some(word) => word,
            None => {
                let (_, word) = self
                    .writer
                    .upload_apart(THREADS_OF_THE_LIST_BYTE_COUNT, BOUNDED_RECORD_ALIGNMENT_BYTE_COUNT)?;
                *self.threads_of_the_list.insert(word)
            }
        };
        let (bytes, parameters) = self.writer.upload(BOUND_PARAMETERS_BYTE_COUNT)?;
        for (word, number) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(numbers) {
            *word = number.to_le_bytes();
        }
        let (_, results) = self
            .writer
            .upload_apart(BOUNDED_RECORD_BYTE_COUNT, BOUNDED_RECORD_ALIGNMENT_BYTE_COUNT)?;
        Some(PlacesOfABoundedRecord {
            parameters,
            results,
            threads_of_the_list,
        })
    }

    /// Appends a dispatch by a bounded copy of the record at `record`, with its step, behind
    /// all dispatches recorded before: a barrier on either side of the step. Nothing, and nothing recorded, where `places_of_a_bounded_record` gives nothing.
    pub fn dispatch_by_a_bounded_record(
        &mut self,
        record: GpuAddress,
        threads_per_threadgroup: Size,
        bounds: BoundsOfADispatchRecord,
    ) -> Option<()> {
        let places = self.places_of_a_bounded_record(threads_per_threadgroup, bounds)?;
        let wait = Command::Barrier(Barrier {
            scope: BarrierScope::EncoderToEncoder,
            after_stages: Stages::DISPATCH,
            before_stages: Stages::DISPATCH,
            visibility: Visibility::DeviceAndResourceAlias,
        });
        self.record(wait);
        self.record(Command::BoundARecord { record, places });
        self.record(wait);
        self.record(Command::DispatchByABoundedRecord {
            threads_per_threadgroup,
            results: places.results,
        });
        Some(())
    }

    pub fn is_empty(&self) -> bool {
        self.writer.has_no_command()
    }

    /// A program the list runs traces rays (`RecordedList::waits_for_ray_structures`).
    pub fn a_program_traces(&mut self) {
        self.writer.a_program_traces = true;
    }

    pub fn finish(self) -> RecordedList {
        self.writer.finish()
    }
}

/// Appends one command to a list as its words.
pub(crate) fn write_command(writer: &mut ListWriter, command: Command) -> LateWords {
    let operands = match command {
        Command::Ray(ray) => write_ray_command(writer, ray),
        Command::SetComputePipeline(pipeline) => writer.push_command(KIND_SET_COMPUTE_PIPELINE, &[pipeline.0]),
        Command::SetArgumentAddress { index, address } => writer.push_command(KIND_SET_ARGUMENT_ADDRESS, &[index as u64, address.0]),
        Command::SetArgumentToUpload { index, offset } => {
            writer.push_command(KIND_SET_ARGUMENT_TO_UPLOAD, &[index as u64, u64::from(offset.0)])
        }
        Command::Barrier(barrier) => writer.push_command(
            KIND_BARRIER,
            &[
                barrier.scope as u64,
                barrier.after_stages.bits(),
                barrier.before_stages.bits(),
                barrier.visibility.bits(),
            ],
        ),
        Command::Dispatch {
            threadgroup_counts,
            threads_per_threadgroup,
        } => {
            let [x, y, z] = threadgroup_counts.map(u64::from);
            let [threads_x, threads_y, threads_z] = threads_per_threadgroup.map(u64::from);
            writer.push_command(KIND_DISPATCH, &[x, y, z, threads_x, threads_y, threads_z])
        }
        Command::BoundARecord { record, places } => {
            let [parameters, results, threads_of_the_list] =
                [places.parameters, places.results, places.threads_of_the_list].map(|place| u64::from(place.0));
            writer.push_command(KIND_BOUND_A_RECORD, &[record.0, parameters, results, threads_of_the_list])
        }
        Command::DispatchByABoundedRecord {
            threads_per_threadgroup,
            results,
        } => {
            let [threads_x, threads_y, threads_z] = threads_per_threadgroup.map(u64::from);
            let operands = [threads_x, threads_y, threads_z, u64::from(results.0)];
            writer.push_command(KIND_DISPATCH_BY_A_BOUNDED_RECORD, &operands)
        }
        Command::CopyTexture { source, target } => writer.push_command(KIND_COPY_TEXTURE, &[source.0, target.0]),
        Command::CopyTextureLevel { source, target } => {
            let operands = [level_words(source), level_words(target)].concat();
            writer.push_command(KIND_COPY_TEXTURE_LEVEL, &operands)
        }
        Command::CopyTextureBox {
            source,
            source_origin,
            size,
            target,
            target_origin,
        } => {
            let operands = [
                level_words(source),
                source_origin.map(u64::from),
                size.map(u64::from),
                level_words(target),
                target_origin.map(u64::from),
            ]
            .concat();
            writer.push_command(KIND_COPY_TEXTURE_BOX, &operands)
        }
        Command::CopyTextureBoxAsBytes {
            source,
            source_origin,
            size,
            target,
            target_origin,
        } => {
            let operands = [
                level_words(source),
                source_origin.map(u64::from),
                size.map(u64::from),
                level_words(target),
                target_origin.map(u64::from),
            ]
            .concat();
            writer.push_command(KIND_COPY_TEXTURE_BOX_AS_BYTES, &operands)
        }
        Command::CopyBuffer {
            source,
            target,
            byte_count,
        } => writer.push_command(
            KIND_COPY_BUFFER,
            &[source.buffer.0, source.first_byte, target.buffer.0, target.first_byte, byte_count],
        ),
        Command::CopyBufferToTexture {
            source,
            size,
            target,
            target_origin,
        } => {
            let operands = [
                &box_bytes_words(source)[..],
                &size.map(u64::from),
                &level_words(target),
                &target_origin.map(u64::from),
            ]
            .concat();
            writer.push_command(KIND_COPY_BUFFER_TO_TEXTURE, &operands)
        }
        Command::CopyTextureToBuffer {
            source,
            source_origin,
            size,
            target,
        } => {
            let operands = [
                &level_words(source)[..],
                &source_origin.map(u64::from),
                &size.map(u64::from),
                &box_bytes_words(target),
            ]
            .concat();
            writer.push_command(KIND_COPY_TEXTURE_TO_BUFFER, &operands)
        }
        Command::SetStageArgumentAddress { stage, index, address } => {
            writer.push_command(KIND_SET_STAGE_ARGUMENT_ADDRESS, &[stage as u64, index as u64, address.0])
        }
        Command::SetStageArgumentToUpload { stage, index, offset } => writer.push_command(
            KIND_SET_STAGE_ARGUMENT_TO_UPLOAD,
            &[stage as u64, index as u64, u64::from(offset.0)],
        ),
        Command::DrawMeshThreadgroups {
            threadgroup_counts,
            threads_per_object_threadgroup,
            threads_per_mesh_threadgroup,
        } => {
            let sizes = [threadgroup_counts, threads_per_object_threadgroup, threads_per_mesh_threadgroup];
            let operands: Vec<u64> = sizes.iter().flatten().map(|count| u64::from(*count)).collect();
            writer.push_command(KIND_DRAW_MESH_THREADGROUPS, &operands)
        }
    };
    match command {
        Command::CopyBuffer { source, target, .. } => LateWords {
            source_bytes: operands.late_bytes(0, source),
            target_bytes: operands.late_bytes(2, target),
            ..LateWords::default()
        },
        Command::CopyBufferToTexture { source, .. } => LateWords {
            source_bytes: operands.late_bytes(0, source.bytes),
            ..LateWords::default()
        },
        Command::CopyTextureToBuffer { target, .. } => LateWords {
            target_bytes: operands.late_bytes(9, target.bytes),
            ..LateWords::default()
        },
        _ => LateWords::default(),
    }
}

fn box_bytes_words(of_a_box: BoxBytes) -> [u64; 4] {
    [
        of_a_box.bytes.buffer.0,
        of_a_box.bytes.first_byte,
        u64::from(of_a_box.row_byte_count),
        u64::from(of_a_box.image_byte_count),
    ]
}

fn level_words(level: TextureLevel) -> [u64; 3] {
    [level.texture.0, u64::from(level.slice), u64::from(level.mip_level)]
}

/// One command of this file from its words. `upload_byte_count` is how many upload bytes come
/// with the words.
pub(crate) fn read_command(raw: &RawCommand, upload_byte_count: usize) -> Result<Command, ListError> {
    let bad_operand = raw.bad_operand();
    let count = |word: &u64| raw.count(*word);
    let thread_count = |word: &u64| raw.count(*word).ok().filter(|threads| *threads != 0).ok_or(bad_operand);
    let upload_offset = |offset: &u64| raw.upload_offset(*offset, upload_byte_count);
    // A place the GPU writes stands apart, and each place holds its bytes whole.
    let place_of_a_bound = |offset: &u64, byte_count: usize, apart: bool| {
        let place = upload_offset(offset)?;
        let start = place.0 as usize;
        let fits = start.checked_add(byte_count).is_some_and(|end| end <= upload_byte_count);
        let is_apart = !apart || start.is_multiple_of(BOUNDED_RECORD_ALIGNMENT_BYTE_COUNT);
        if fits && is_apart { Ok(place) } else { Err(bad_operand) }
    };
    let place_read_by = |stage: Option<RenderStage>, index: &u64| {
        ArgumentTableIndex::from_index(*index)
            .filter(|place| place.is_read_by(stage))
            .ok_or(bad_operand)
    };
    let stage_and_place = |stage: &u64, index: &u64| {
        let stage = RenderStage::from_word(*stage).ok_or(bad_operand)?;
        Ok((stage, place_read_by(Some(stage), index)?))
    };
    let level = |words: &[u64]| {
        Ok(TextureLevel {
            texture: TextureHandle(words[0]),
            slice: count(&words[1])?,
            mip_level: count(&words[2])?,
        })
    };
    let size = |words: &[u64]| Ok::<Size, ListError>([count(&words[0])?, count(&words[1])?, count(&words[2])?]);
    let buffer_bytes = |words: &[u64]| BufferBytes {
        buffer: BufferHandle(words[0]),
        first_byte: words[1],
    };
    let box_bytes = |words: &[u64]| {
        Ok::<BoxBytes, ListError>(BoxBytes {
            bytes: buffer_bytes(&words[..2]),
            row_byte_count: count(&words[2])?,
            image_byte_count: count(&words[3])?,
        })
    };
    match (raw.kind, raw.operands) {
        (KIND_COPY_BUFFER, [sides @ .., byte_count]) if sides.len() == 4 && *byte_count != 0 => Ok(Command::CopyBuffer {
            source: buffer_bytes(&sides[..2]),
            target: buffer_bytes(&sides[2..]),
            byte_count: *byte_count,
        }),
        (KIND_COPY_BUFFER, [_, _, _, _, _]) => Err(bad_operand),
        (KIND_COPY_BUFFER_TO_TEXTURE, operands) if operands.len() == 13 => {
            let texels = size(&operands[4..7])?;
            if texels.contains(&0) {
                return Err(bad_operand);
            }
            Ok(Command::CopyBufferToTexture {
                source: box_bytes(&operands[..4])?,
                size: texels,
                target: level(&operands[7..10])?,
                target_origin: size(&operands[10..])?,
            })
        }
        (KIND_COPY_TEXTURE_TO_BUFFER, operands) if operands.len() == 13 => {
            let texels = size(&operands[6..9])?;
            if texels.contains(&0) {
                return Err(bad_operand);
            }
            Ok(Command::CopyTextureToBuffer {
                source: level(&operands[..3])?,
                source_origin: size(&operands[3..6])?,
                size: texels,
                target: box_bytes(&operands[9..])?,
            })
        }
        (KIND_COPY_TEXTURE, [source, target]) if source != target => Ok(Command::CopyTexture {
            source: TextureHandle(*source),
            target: TextureHandle(*target),
        }),
        (KIND_COPY_TEXTURE, [_, _]) => Err(bad_operand),
        (KIND_COPY_TEXTURE_LEVEL, operands) if operands.len() == 6 => {
            let (source, target) = (level(&operands[..3])?, level(&operands[3..])?);
            if source == target {
                return Err(bad_operand);
            }
            Ok(Command::CopyTextureLevel { source, target })
        }
        (KIND_COPY_TEXTURE_BOX, operands) if operands.len() == 15 => {
            let copy = Command::CopyTextureBox {
                source: level(&operands[..3])?,
                source_origin: size(&operands[3..6])?,
                size: size(&operands[6..9])?,
                target: level(&operands[9..12])?,
                target_origin: size(&operands[12..])?,
            };
            match copy {
                Command::CopyTextureBox { source, target, size, .. } if source != target && !size.contains(&0) => Ok(copy),
                _ => Err(bad_operand),
            }
        }
        (KIND_COPY_TEXTURE_BOX_AS_BYTES, operands) if operands.len() == 15 => {
            let (source, target, texels) = (level(&operands[..3])?, level(&operands[9..12])?, size(&operands[6..9])?);
            if source == target || texels.contains(&0) {
                return Err(bad_operand);
            }
            Ok(Command::CopyTextureBoxAsBytes {
                source,
                source_origin: size(&operands[3..6])?,
                size: texels,
                target,
                target_origin: size(&operands[12..])?,
            })
        }
        (KIND_SET_COMPUTE_PIPELINE, [pipeline]) => Ok(Command::SetComputePipeline(PipelineHandle(*pipeline))),
        (KIND_SET_ARGUMENT_ADDRESS, [index, address]) => Ok(Command::SetArgumentAddress {
            index: place_read_by(None, index)?,
            address: GpuAddress(*address),
        }),
        (KIND_SET_ARGUMENT_TO_UPLOAD, [index, offset]) => Ok(Command::SetArgumentToUpload {
            index: place_read_by(None, index)?,
            offset: upload_offset(offset)?,
        }),
        (KIND_SET_STAGE_ARGUMENT_ADDRESS, [stage, index, address]) => {
            let (stage, index) = stage_and_place(stage, index)?;
            Ok(Command::SetStageArgumentAddress {
                stage,
                index,
                address: GpuAddress(*address),
            })
        }
        (KIND_SET_STAGE_ARGUMENT_TO_UPLOAD, [stage, index, offset]) => {
            let (stage, index) = stage_and_place(stage, index)?;
            Ok(Command::SetStageArgumentToUpload {
                stage,
                index,
                offset: upload_offset(offset)?,
            })
        }
        (KIND_DRAW_MESH_THREADGROUPS, [x, y, z, object_threads @ .., mesh_x, mesh_y, mesh_z]) if object_threads.len() == 3 => {
            Ok(Command::DrawMeshThreadgroups {
                threadgroup_counts: [count(x)?, count(y)?, count(z)?],
                threads_per_object_threadgroup: [
                    thread_count(&object_threads[0])?,
                    thread_count(&object_threads[1])?,
                    thread_count(&object_threads[2])?,
                ],
                threads_per_mesh_threadgroup: [thread_count(mesh_x)?, thread_count(mesh_y)?, thread_count(mesh_z)?],
            })
        }
        (KIND_BARRIER, [scope, after_stages, before_stages, visibility]) => Ok(Command::Barrier(Barrier {
            scope: BarrierScope::from_word(*scope).ok_or(bad_operand)?,
            after_stages: Stages::from_bits(*after_stages).ok_or(bad_operand)?,
            before_stages: Stages::from_bits(*before_stages).ok_or(bad_operand)?,
            visibility: Visibility::from_bits(*visibility).ok_or(bad_operand)?,
        })),
        (KIND_DISPATCH, [x, y, z, threads_x, threads_y, threads_z]) => Ok(Command::Dispatch {
            threadgroup_counts: [count(x)?, count(y)?, count(z)?],
            threads_per_threadgroup: [thread_count(threads_x)?, thread_count(threads_y)?, thread_count(threads_z)?],
        }),
        (KIND_DISPATCH_BY_A_BOUNDED_RECORD, [threads_x, threads_y, threads_z, results]) => Ok(Command::DispatchByABoundedRecord {
            threads_per_threadgroup: [thread_count(threads_x)?, thread_count(threads_y)?, thread_count(threads_z)?],
            results: place_of_a_bound(results, BOUNDED_RECORD_BYTE_COUNT, true)?,
        }),
        (KIND_BOUND_A_RECORD, [record, parameters, results, threads_of_the_list]) => {
            let command = Command::BoundARecord {
                record: GpuAddress(*record),
                places: PlacesOfABoundedRecord {
                    parameters: place_of_a_bound(parameters, BOUND_PARAMETERS_BYTE_COUNT, false)?,
                    results: place_of_a_bound(results, BOUNDED_RECORD_BYTE_COUNT, true)?,
                    threads_of_the_list: place_of_a_bound(threads_of_the_list, THREADS_OF_THE_LIST_BYTE_COUNT, true)?,
                },
            };
            if results == threads_of_the_list {
                Err(bad_operand)
            } else {
                Ok(command)
            }
        }
        (
            KIND_SET_COMPUTE_PIPELINE
            | KIND_SET_ARGUMENT_ADDRESS
            | KIND_SET_ARGUMENT_TO_UPLOAD
            | KIND_BARRIER
            | KIND_DISPATCH
            | KIND_DISPATCH_BY_A_BOUNDED_RECORD
            | KIND_BOUND_A_RECORD
            | KIND_SET_STAGE_ARGUMENT_ADDRESS
            | KIND_SET_STAGE_ARGUMENT_TO_UPLOAD
            | KIND_DRAW_MESH_THREADGROUPS
            | KIND_COPY_TEXTURE
            | KIND_COPY_TEXTURE_LEVEL
            | KIND_COPY_TEXTURE_BOX
            | KIND_COPY_TEXTURE_BOX_AS_BYTES
            | KIND_COPY_BUFFER
            | KIND_COPY_BUFFER_TO_TEXTURE
            | KIND_COPY_TEXTURE_TO_BUFFER,
            _,
        ) => Err(raw.wrong_operand_count()),
        _ => match read_ray_command(raw, upload_byte_count) {
            Some(ray) => ray.map(Command::Ray),
            None => Err(raw.unknown()),
        },
    }
}

/// Reads a list back, with the checks the native side makes before it encodes anything.
/// `upload_byte_count` is how many upload bytes come with the words.
pub fn read_list(words: &[u64], upload_byte_count: usize) -> Result<Vec<Command>, ListError> {
    raw_commands(words)?
        .iter()
        .map(|raw| read_command(raw, upload_byte_count))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ray_structures::{GeometryTriangles, StructureHandle, StructureUsage};
    use crate::ray_words::Scratch;
    use crate::words::{HEADER_WORD_COUNT, OPERAND_COUNT_SHIFT, WORD_COUNT_HEADER_INDEX};

    const A_SCRATCH: Scratch = Scratch {
        address: GpuAddress(0x20_0000),
        byte_count: 4096,
    };

    fn every_kind_of_command() -> Vec<Command> {
        vec![
            Command::SetComputePipeline(PipelineHandle(0x1234_5678_9ABC)),
            Command::SetArgumentAddress {
                index: ArgumentTableIndex::ResourceHeap,
                address: GpuAddress(0x10_0000),
            },
            Command::SetArgumentAddress {
                index: ArgumentTableIndex::ArgumentBuffer,
                address: GpuAddress(u64::MAX),
            },
            Command::Barrier(Barrier {
                scope: BarrierScope::QueueToEncoder,
                after_stages: Stages::ALL,
                before_stages: Stages::DISPATCH,
                visibility: Visibility::Device,
            }),
            Command::Dispatch {
                threadgroup_counts: [64, 1, u32::MAX],
                threads_per_threadgroup: [8, 8, 1],
            },
            Command::Barrier(Barrier {
                scope: BarrierScope::EncoderToEncoder,
                after_stages: Stages::DISPATCH,
                before_stages: Stages::DISPATCH | Stages::BLIT,
                visibility: Visibility::DeviceAndResourceAlias,
            }),
            Command::SetStageArgumentAddress {
                stage: RenderStage::Fragment,
                index: ArgumentTableIndex::SamplerHeap,
                address: GpuAddress(0x30_0000),
            },
            Command::DrawMeshThreadgroups {
                threadgroup_counts: [12, 1, 1],
                threads_per_object_threadgroup: [1, 1, 1],
                threads_per_mesh_threadgroup: [32, 1, 1],
            },
            Command::CopyTexture {
                source: TextureHandle(0x7000_0000_1000),
                target: TextureHandle(0x7000_0000_2000),
            },
            Command::CopyTextureLevel {
                source: level_of(1, 5, 2),
                target: level_of(1, 5, 3),
            },
            A_BOX,
            // The ray commands that need none of the list's upload bytes (`crate::ray_words`
            // tests each of them and the one that does).
            Command::Ray(RayCommand::GeometryOfTheNextBottomLevel(GeometryTriangles {
                first_triangle: 3,
                triangle_count: 5,
                is_opaque: true,
            })),
            Command::Ray(RayCommand::BuildBottomLevel {
                structure: StructureHandle(0x7100_0000_1000),
                triangles: GpuAddress(0x30_0000),
                geometry_count: 1,
                usage: StructureUsage::REFIT,
                scratch: A_SCRATCH,
                refits: false,
            }),
            Command::Ray(RayCommand::BuildTopLevel {
                structure: StructureHandle(0x7100_0000_2000),
                records: GpuAddress(0x40_0000),
                instance_count: GpuAddress(0x50_0000),
                most_instance_count: 64,
                usage: StructureUsage::NONE,
                scratch: A_SCRATCH,
            }),
            Command::Ray(RayCommand::CopyStructure {
                source: StructureHandle(0x7100_0000_1000),
                target: StructureHandle(0x7100_0000_3000),
                compacts: true,
            }),
            Command::Ray(RayCommand::WriteCompactedSize {
                structure: StructureHandle(0x7100_0000_1000),
                at: GpuAddress(0x60_0000),
            }),
        ]
    }

    const fn level_of(texture: u64, slice: u32, mip_level: u32) -> TextureLevel {
        TextureLevel {
            texture: TextureHandle(texture),
            slice,
            mip_level,
        }
    }

    const A_BOX: Command = Command::CopyTextureBox {
        source: level_of(1, 0, 0),
        source_origin: [4, 8, 0],
        size: [16, 12, 1],
        target: level_of(2, 3, 1),
        target_origin: [0, 4, 0],
    };

    #[test]
    fn the_copies_with_a_buffer_come_back_as_recorded_and_empty_ones_are_refused() {
        let of = |buffer, first_byte| BufferBytes {
            buffer: BufferHandle(buffer),
            first_byte,
        };
        let bytes = BoxBytes {
            bytes: of(3, 0x4000),
            row_byte_count: 256,
            image_byte_count: 1024,
        };
        let level = TextureLevel {
            texture: TextureHandle(7),
            slice: 2,
            mip_level: 1,
        };
        let between_buffers = Command::CopyBuffer {
            source: of(1, 0x1000),
            target: of(2, 0x2000),
            byte_count: 48,
        };
        let into_a_texture = Command::CopyBufferToTexture {
            source: bytes,
            size: [8, 4, 1],
            target: level,
            target_origin: [4, 0, 0],
        };
        let out_of_a_texture = Command::CopyTextureToBuffer {
            source: level,
            source_origin: [4, 0, 0],
            size: [8, 4, 1],
            target: bytes,
        };
        // A place left open stands where its command has it, and reads back open.
        let mut recorder = ListRecorder::new();
        let open = recorder.record(Command::CopyBuffer {
            source: of(1, 0x1000),
            target: BufferBytes::LATE,
            byte_count: 48,
        });
        let open_in_a_box = recorder.record(Command::CopyTextureToBuffer {
            source: level,
            source_origin: [4, 0, 0],
            size: [8, 4, 1],
            target: BoxBytes {
                bytes: BufferBytes::LATE,
                ..bytes
            },
        });
        let first_operand = HEADER_WORD_COUNT + 1;
        assert_eq!(
            (open.source_bytes, open.target_bytes.map(AddressWord::index_in_words)),
            (None, Some(first_operand + 2))
        );
        let copy_buffer_word_count = 6;
        assert_eq!(
            open_in_a_box.target_bytes.map(AddressWord::index_in_words),
            Some(first_operand + copy_buffer_word_count + 9)
        );
        let list = recorder.finish();
        assert!(matches!(
            read_without_upload(list.words()).as_deref(),
            Ok([
                Command::CopyBuffer {
                    target: BufferBytes::LATE,
                    ..
                },
                _
            ])
        ));

        let list = recorded(&[between_buffers, into_a_texture, out_of_a_texture]);
        assert_eq!(
            read_without_upload(list.words()),
            Ok(vec![between_buffers, into_a_texture, out_of_a_texture])
        );
        let refused = |command| read_without_upload(recorded(&[command]).words()).is_err();
        assert!(refused(Command::CopyBuffer {
            source: of(1, 0x1000),
            target: of(2, 0x2000),
            byte_count: 0,
        }));
        assert!(refused(Command::CopyBufferToTexture {
            source: bytes,
            size: [8, 0, 1],
            target: level,
            target_origin: [0, 0, 0],
        }));
    }

    #[test]
    fn a_copy_onto_what_it_reads_or_of_an_empty_box_is_refused() {
        let read_back = |command| read_without_upload(recorded(&[command]).words());
        let refused = Err(ListError::BadOperand { word_index: 2 });
        let same = TextureHandle(1);
        assert_eq!(
            read_back(Command::CopyTexture {
                source: same,
                target: same
            }),
            refused
        );
        let a_level = level_of(1, 2, 3);
        assert_eq!(
            read_back(Command::CopyTextureLevel {
                source: a_level,
                target: a_level
            }),
            refused
        );
        let Command::CopyTextureBox {
            source,
            source_origin,
            size,
            target,
            target_origin,
        } = A_BOX
        else {
            unreachable!()
        };
        let onto_itself = Command::CopyTextureBox {
            source,
            source_origin,
            size,
            target: source,
            target_origin,
        };
        assert_eq!(read_back(onto_itself), refused);
        for direction in 0..3 {
            let mut flat = size;
            flat[direction] = 0;
            let empty = Command::CopyTextureBox {
                source,
                source_origin,
                size: flat,
                target,
                target_origin,
            };
            assert_eq!(read_back(empty), refused);
        }
        let as_bytes = Command::CopyTextureBoxAsBytes {
            source,
            source_origin,
            size,
            target,
            target_origin,
        };
        assert_eq!(read_back(as_bytes), Ok(vec![as_bytes]));
        let as_bytes_onto_itself = Command::CopyTextureBoxAsBytes {
            source,
            source_origin,
            size,
            target: source,
            target_origin,
        };
        assert_eq!(read_back(as_bytes_onto_itself), refused);
        // Another slice or level of the same texture is another level.
        let to_the_next_slice = Command::CopyTextureLevel {
            source: a_level,
            target: level_of(1, 3, 3),
        };
        assert_eq!(read_back(to_the_next_slice), Ok(vec![to_the_next_slice]));
    }

    #[test]
    fn every_command_is_for_one_sort_of_encoder() {
        let render_count = every_kind_of_command()
            .iter()
            .filter(|command| command.encoder() == Encoder::Render)
            .count();
        assert_eq!(render_count, 2);
        assert_eq!(every_kind_of_command().len() - render_count, 14);
    }

    #[test]
    fn a_stage_argument_names_its_stage_and_a_piece_of_the_upload() {
        let mut recorder = ListRecorder::new();
        let (_, offset) = recorder.upload(24).unwrap();
        let to_upload = Command::SetStageArgumentToUpload {
            stage: RenderStage::Mesh,
            index: ArgumentTableIndex::ArgumentBuffer,
            offset,
        };
        recorder.record(to_upload);
        let list = recorder.finish();
        assert_eq!(read_list(list.words(), 24), Ok(vec![to_upload]));
        assert_eq!(read_list(list.words(), 0), Err(ListError::BadOperand { word_index: 2 }));
        let mut no_such_stage = list.words().to_vec();
        no_such_stage[HEADER_WORD_COUNT + 1] = RenderStage::ALL.len() as u64;
        assert_eq!(read_list(&no_such_stage, 24), Err(ListError::BadOperand { word_index: 2 }));
    }

    fn read_without_upload(words: &[u64]) -> Result<Vec<Command>, ListError> {
        read_list(words, 0)
    }

    #[test]
    fn upload_pieces_are_zeroed_aligned_and_named_by_their_offset() {
        let mut recorder = ListRecorder::new();
        let (first_piece, first_offset) = recorder.upload(3).unwrap();
        first_piece.copy_from_slice(&[1, 2, 3]);
        let (second_piece, second_offset) = recorder.upload(4).unwrap();
        assert_eq!(second_piece, [0; 4]);
        second_piece.fill(9);
        assert_eq!((first_offset, second_offset), (UploadOffset(0), UploadOffset(16)));
        let to_second_piece = Command::SetArgumentToUpload {
            index: ArgumentTableIndex::ArgumentBuffer,
            offset: second_offset,
        };
        recorder.record(to_second_piece);
        let list = recorder.finish();
        assert_eq!(list.upload_bytes(), [&[1u8, 2, 3][..], &[0; 13], &[9; 4]].concat());
        assert_eq!(read_list(list.words(), list.upload_bytes().len()), Ok(vec![to_second_piece]));
    }

    #[test]
    fn an_upload_offset_outside_the_upload_bytes_or_unaligned_is_refused() {
        let mut recorder = ListRecorder::new();
        let (_, offset) = recorder.upload(40).unwrap();
        recorder.record(Command::SetArgumentToUpload {
            index: ArgumentTableIndex::ArgumentBuffer,
            offset,
        });
        let list = recorder.finish();
        assert_eq!(read_list(list.words(), 0), Err(ListError::BadOperand { word_index: 2 }));
        let mut unaligned = list.words().to_vec();
        *unaligned.last_mut().unwrap() = 8;
        assert_eq!(read_list(&unaligned, 40), Err(ListError::BadOperand { word_index: 2 }));
    }

    fn recorded(commands: &[Command]) -> RecordedList {
        let mut recorder = ListRecorder::new();
        commands.iter().for_each(|command| {
            recorder.record(*command);
        });
        recorder.finish()
    }

    #[test]
    fn a_list_reads_back_as_it_was_recorded() {
        let commands = every_kind_of_command();
        assert_eq!(read_without_upload(recorded(&commands).words()), Ok(commands));
    }

    const BOUNDS: BoundsOfADispatchRecord = BoundsOfADispatchRecord {
        most_threadgroups: 1 << 20,
        most_threads_of_the_list: 1 << 27,
    };

    #[test]
    fn dispatches_by_bounded_records_share_the_lists_word_of_threads_and_have_results_apart() {
        let mut recorder = ListRecorder::new();
        recorder.upload(3).unwrap();
        recorder
            .dispatch_by_a_bounded_record(GpuAddress(0x2000), [8, 8, 1], BOUNDS)
            .unwrap();
        recorder
            .dispatch_by_a_bounded_record(GpuAddress(0x4000), [64, 1, 1], BOUNDS)
            .unwrap();
        let list = recorder.finish();
        let commands = read_list(list.words(), list.upload_bytes().len()).unwrap();
        let places = |command: &Command| match *command {
            Command::BoundARecord { places, .. } => (places.parameters, places.results, places.threads_of_the_list),
            other => panic!("{other:?}"),
        };
        let ((first_parameters, first_results, word), (second_parameters, second_results, second_word)) =
            (places(&commands[1]), places(&commands[5]));
        for (dispatch, of_its_step) in [(&commands[3], first_results), (&commands[7], second_results)] {
            assert!(matches!(dispatch, Command::DispatchByABoundedRecord { results, .. } if *results == of_its_step));
        }
        assert!(commands.iter().step_by(2).all(|command| matches!(command, Command::Barrier(_))));
        assert_eq!(word, second_word);
        let apart = [word, first_results, second_results].map(|place| place.0 as usize);
        assert!(apart.iter().all(|place| place.is_multiple_of(BOUNDED_RECORD_ALIGNMENT_BYTE_COUNT)));
        assert!(apart[0] < apart[1] && apart[1] < apart[2]);
        let numbers = |place: UploadOffset| -> Vec<u32> {
            list.upload_bytes()[place.0 as usize..][..BOUND_PARAMETERS_BYTE_COUNT]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|word| u32::from_le_bytes(*word))
                .collect()
        };
        assert_eq!(numbers(first_parameters), [1 << 20, 64, 1 << 27]);
        assert_eq!(numbers(second_parameters), [1 << 20, 64, 1 << 27]);
        // What the GPU writes is zeros when the list is recorded.
        assert!(list.upload_bytes()[apart[0]..][..4].iter().all(|byte| *byte == 0));
    }

    #[test]
    fn bounds_that_allow_more_threads_than_a_number_says_record_nothing() {
        let mut recorder = ListRecorder::new();
        assert!(
            recorder
                .dispatch_by_a_bounded_record(GpuAddress(0x2000), [1024, 1024, 1], BOUNDS)
                .is_none()
        );
        assert!(recorder.is_empty());
    }

    #[test]
    fn a_bound_of_a_record_with_a_place_not_apart_or_outside_is_refused() {
        let mut recorder = ListRecorder::new();
        recorder
            .dispatch_by_a_bounded_record(GpuAddress(0x2000), [8, 8, 1], BOUNDS)
            .unwrap();
        let list = recorder.finish();
        let upload_byte_count = list.upload_bytes().len();
        assert!(read_list(list.words(), upload_byte_count).is_ok());
        const WORDS_OF_A_BARRIER: usize = 1 + 4;
        const RESULTS_OPERAND: usize = HEADER_WORD_COUNT + WORDS_OF_A_BARRIER + 1 + 2;
        for wrong in [
            list.words()[RESULTS_OPERAND] + 8,
            upload_byte_count as u64,
            list.words()[RESULTS_OPERAND + 1],
        ] {
            let mut words = list.words().to_vec();
            words[RESULTS_OPERAND] = wrong;
            assert!(read_list(&words, upload_byte_count).is_err(), "{wrong}");
        }
    }

    #[test]
    fn an_empty_list_is_a_list() {
        let recorder = ListRecorder::new();
        assert!(recorder.is_empty());
        assert_eq!(read_without_upload(recorder.finish().words()), Ok(Vec::new()));
    }

    /// A copy between buffers may take a compacted size.
    #[test]
    fn a_list_waits_for_the_ray_structures_if_it_reads_what_building_writes() {
        let waits = |command: Command| {
            let mut recorder = ListRecorder::new();
            recorder.record(command);
            recorder.finish().waits_for_ray_structures()
        };
        for command in every_kind_of_command() {
            let reads = matches!(command, Command::Ray(_) | Command::CopyBuffer { .. });
            assert_eq!(waits(command), reads, "{command:?}");
        }
        let mut recorder = ListRecorder::new();
        recorder.a_program_traces();
        assert!(recorder.finish().waits_for_ray_structures());
    }

    #[test]
    fn words_that_are_no_list_are_refused() {
        assert_eq!(read_without_upload(&[]), Err(ListError::NotAList));
        assert_eq!(read_without_upload(&[FORMAT_MARK + 1, 2]), Err(ListError::NotAList));
    }

    #[test]
    fn a_list_cut_short_or_grown_is_refused() {
        let list = recorded(&every_kind_of_command());
        let words = list.words();
        let cut = &words[..words.len() - 1];
        assert_eq!(
            read_without_upload(cut),
            Err(ListError::WordCountDiffers {
                declared: words.len() as u64,
                given: cut.len()
            })
        );
    }

    #[test]
    fn a_command_that_claims_more_operands_than_there_are_is_refused() {
        let dispatch = Command::Dispatch {
            threadgroup_counts: [1, 1, 1],
            threads_per_threadgroup: [1, 1, 1],
        };
        let mut words = recorded(&[dispatch]).words().to_vec();
        words[HEADER_WORD_COUNT] = KIND_DISPATCH | 7 << OPERAND_COUNT_SHIFT;
        assert_eq!(read_without_upload(&words), Err(ListError::Truncated { word_index: 2 }));
    }

    #[test]
    fn unknown_commands_and_wrong_operands_are_refused() {
        let with_head = |head: u64, operands: &[u64]| {
            let mut words = vec![FORMAT_MARK, 0, head | (operands.len() as u64) << OPERAND_COUNT_SHIFT];
            words.extend_from_slice(operands);
            words[WORD_COUNT_HEADER_INDEX] = words.len() as u64;
            words
        };
        assert_eq!(
            read_without_upload(&with_head(99, &[])),
            Err(ListError::UnknownCommand { word_index: 2, kind: 99 })
        );
        assert_eq!(
            read_without_upload(&with_head(KIND_DISPATCH, &[1, 1])),
            Err(ListError::WrongOperandCount { word_index: 2 })
        );
        assert_eq!(
            read_without_upload(&with_head(KIND_DISPATCH, &[1, 1, 1 << 32, 1, 1, 1])),
            Err(ListError::BadOperand { word_index: 2 })
        );
        assert_eq!(
            read_without_upload(&with_head(KIND_DISPATCH, &[1, 1, 1, 8, 0, 1])),
            Err(ListError::BadOperand { word_index: 2 }),
            "a threadgroup has at least one thread in every direction"
        );
        assert_eq!(
            read_without_upload(&with_head(KIND_SET_ARGUMENT_ADDRESS, &[ArgumentTableIndex::COUNT, 0])),
            Err(ListError::BadOperand { word_index: 2 })
        );
        assert_eq!(
            read_without_upload(&with_head(KIND_BARRIER, &[BarrierScope::EncoderToEncoder as u64, 1 << 40, 1, 1])),
            Err(ListError::BadOperand { word_index: 2 })
        );
    }

    #[test]
    fn the_places_of_a_geometry_pipeline_are_read_only_for_the_stages_that_read_them() {
        let to_stage = |stage, index| Command::SetStageArgumentAddress {
            stage,
            index,
            address: GpuAddress(0x40),
        };
        let read_back = |command| read_without_upload(recorded(&[command]).words());
        let sound = [
            to_stage(RenderStage::Object, ArgumentTableIndex::GeometryDraw),
            to_stage(RenderStage::Object, ArgumentTableIndex::GeometryDrawInfo),
            to_stage(RenderStage::Mesh, ArgumentTableIndex::GeometryDrawInfo),
        ];
        for command in sound {
            assert_eq!(read_back(command), Ok(vec![command]));
        }
        let refused = [
            to_stage(RenderStage::Mesh, ArgumentTableIndex::GeometryDraw),
            to_stage(RenderStage::Vertex, ArgumentTableIndex::GeometryDrawInfo),
            to_stage(RenderStage::Fragment, ArgumentTableIndex::GeometryDrawInfo),
            Command::SetArgumentAddress {
                index: ArgumentTableIndex::GeometryDrawInfo,
                address: GpuAddress(0x40),
            },
        ];
        for command in refused {
            assert_eq!(read_back(command), Err(ListError::BadOperand { word_index: 2 }));
        }
    }
}
