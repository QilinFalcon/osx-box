//! The library as the maker of pipelines (`native/library_pipelines.h`, entries 24 and 25).
//! Any number of threads may ask at once; each waits for its own pipeline.
use super::{Entry, NativeLibrary};
use crate::list::{PipelineHandle, Size};
use crate::pipeline_description::{
    FinishedCode, FunctionInALibrary, GeometryStages, MOST_COLOURS, MadeRenderPipeline, PipelineColour, PipelineMaker, PipelineNotMade, RenderPipelineDescription,
    VertexAttribute,
};
use std::ffi::{CStr, c_char};
use std::path::Path;

/// As `GRAPHICS_LAYER_PIPELINE_MESSAGE_BYTE_COUNT`.
const MESSAGE_BYTE_COUNT: usize = 512;

#[repr(C)]
#[derive(Clone, Copy)]
struct FunctionWords {
    library: *const u8,
    library_byte_count: usize,
    name: *const c_char,
}

impl FunctionWords {
    const NONE: Self = Self { library: std::ptr::null(), library_byte_count: 0, name: std::ptr::null() };

    fn of(function: Option<FunctionInALibrary>) -> Self {
        function.map_or(Self::NONE, |function| Self {
            library: function.library.as_ptr(),
            library_byte_count: function.library.len(),
            name: function.name.as_ptr(),
        })
    }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct ProgramWords {
    function: FunctionWords,
    linked: FunctionWords,
    vertex_output_byte_count: u64,
}

impl ProgramWords {
    const NONE: Self = Self { function: FunctionWords::NONE, linked: FunctionWords::NONE, vertex_output_byte_count: 0 };

    fn of(function: FunctionInALibrary) -> Self {
        Self { function: FunctionWords::of(Some(function)), ..Self::NONE }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ColourWords {
    pixel_format: u64,
    blends: u64,
    colour: [u64; 3],
    alpha: [u64; 3],
    write_mask: u64,
}

impl From<Option<PipelineColour>> for ColourWords {
    fn from(colour: Option<PipelineColour>) -> Self {
        let Some(PipelineColour { pixel_format, blending, write_mask }) = colour else { return Self::default() };
        let blends = blending.is_some().into();
        let [colour, alpha] = blending.map_or([[0; 3]; 2], |blending| [blending.colour, blending.alpha]);
        Self { pixel_format, blends, colour, alpha, write_mask }
    }
}

#[repr(C)]
struct ComputePipelineWords {
    program: ProgramWords,
    threads_per_threadgroup: [u64; 3],
    pipeline: u64,
    message: [u8; MESSAGE_BYTE_COUNT],
}

#[repr(C)]
struct RenderPipelineWords {
    vertex: ProgramWords,
    object: ProgramWords,
    mesh: ProgramWords,
    fragment: ProgramWords,
    colours: [ColourWords; MOST_COLOURS],
    raster_sample_count: u64,
    alpha_to_coverage: u64,
    topology: u64,
    attributes: *const VertexAttribute,
    attribute_count: usize,
    threads_per_mesh_threadgroup: [u64; 3],
    pipeline: u64,
    most_threads_per_object_threadgroup: u64,
    message: [u8; MESSAGE_BYTE_COUNT],
}

/// As `GRAPHICS_LAYER_ARCHIVE_PATH_BYTE_COUNT` and `GRAPHICS_LAYER_ARCHIVE_NAME_BYTE_COUNT`.
const PATH_BYTE_COUNT: usize = 1024;
const NAME_BYTE_COUNT: usize = 128;

#[repr(C)]
struct ArchivesWords {
    folder: [u8; PATH_BYTE_COUNT],
    name: [u8; NAME_BYTE_COUNT],
    are_kept: u64,
    lost_count: u64,
}

#[repr(C)]
struct ArchivesWrittenWords {
    built_count: u64,
    all_are_kept: u64,
}

fn handle_of(pipeline: u64, message: &[u8]) -> Result<PipelineHandle, PipelineNotMade> {
    if pipeline != 0 {
        return Ok(PipelineHandle(pipeline));
    }
    let said = CStr::from_bytes_until_nul(message).unwrap_or_default();
    Err(PipelineNotMade(said.to_string_lossy().into_owned()))
}

impl PipelineMaker for NativeLibrary {
    fn make_compute_pipeline(&self, program: FunctionInALibrary, threads_per_threadgroup: Size) -> Result<PipelineHandle, PipelineNotMade> {
        let mut words = ComputePipelineWords {
            program: ProgramWords::of(program),
            threads_per_threadgroup: threads_per_threadgroup.map(u64::from),
            pipeline: 0,
            message: [0; MESSAGE_BYTE_COUNT],
        };
        self.enter(Entry::MakeComputePipeline, &mut words);
        handle_of(words.pipeline, &words.message)
    }

    fn make_render_pipeline(&self, asked: &RenderPipelineDescription) -> Result<MadeRenderPipeline, PipelineNotMade> {
        let mut words = RenderPipelineWords {
            vertex: ProgramWords::NONE,
            object: ProgramWords::NONE,
            mesh: ProgramWords::NONE,
            fragment: asked.fragment.map_or(ProgramWords::NONE, ProgramWords::of),
            colours: asked.colours.map(ColourWords::from),
            raster_sample_count: asked.raster_sample_count.into(),
            alpha_to_coverage: asked.alpha_to_coverage.into(),
            topology: 0,
            attributes: std::ptr::null(),
            attribute_count: 0,
            threads_per_mesh_threadgroup: [0; 3],
            pipeline: 0,
            most_threads_per_object_threadgroup: 0,
            message: [0; MESSAGE_BYTE_COUNT],
        };
        match &asked.geometry {
            GeometryStages::Vertex { program, attributes, topology } => {
                words.vertex = ProgramWords::of(*program);
                words.attributes = attributes.as_ptr();
                words.attribute_count = attributes.len();
                words.topology = *topology;
            }
            GeometryStages::Mesh { program, threads_per_threadgroup } => {
                words.mesh = ProgramWords::of(*program);
                words.threads_per_mesh_threadgroup = threads_per_threadgroup.map(u64::from);
            }
            GeometryStages::Emulated(stages) => {
                let vertex_output_byte_count = stages.vertex_output_byte_count.into();
                words.object = ProgramWords {
                    linked: FunctionWords::of(stages.fetch_of_a_vertex),
                    vertex_output_byte_count,
                    ..ProgramWords::of(stages.object)
                };
                words.mesh = ProgramWords { vertex_output_byte_count, ..ProgramWords::of(stages.mesh) };
            }
        }
        self.enter(Entry::MakeRenderPipeline, &mut words);
        Ok(MadeRenderPipeline {
            handle: handle_of(words.pipeline, &words.message)?,
            most_threads_per_object_threadgroup: words.most_threads_per_object_threadgroup as u32,
        })
    }

    fn keep_finished_code_in(&self, folder: &Path) -> Option<FinishedCode> {
        // Under Wine the Mac's own disk is Z:, and the native side is the Mac's.
        let path = folder.to_str()?.replace('\\', "/");
        let path = path.strip_prefix("Z:").unwrap_or(&path);
        let mut words = ArchivesWords { folder: [0; PATH_BYTE_COUNT], name: [0; NAME_BYTE_COUNT], are_kept: 0, lost_count: 0 };
        // The last byte stays the end of the text.
        words.folder[..PATH_BYTE_COUNT - 1].get_mut(..path.len())?.copy_from_slice(path.as_bytes());
        self.enter(Entry::KeepArchives, &mut words);
        let name = CStr::from_bytes_until_nul(&words.name).ok()?.to_str().ok()?;
        (words.are_kept != 0).then(|| FinishedCode { folder: folder.join(name), is_whole: words.lost_count == 0 })
    }

    fn write_finished_code(&self) -> Option<u64> {
        let mut words = ArchivesWrittenWords { built_count: 0, all_are_kept: 0 };
        self.enter(Entry::WriteArchives, &mut words);
        (words.all_are_kept != 0).then_some(words.built_count)
    }

    fn let_a_pipeline_go(&self, pipeline: PipelineHandle) {
        // SAFETY: a pipeline this library made, which its one holder lets go here.
        unsafe { self.give_back(pipeline.0) };
    }
}
