//! A render pipeline of the layer. Metal fixes the formats of the targets in a pipeline and
//! the game's object does not: one is made ahead for the formats the game named, and one more
//! for every other set a pass attaches, at its first draw.
use super::{NoPipeline, names};
use crate::pass::host::{RenderPipeline, SizesOfTheStages};
use crate::translation::pipeline_state::{AttachedFormats, TargetStates, VertexLayout, slots_named, topology_class, vertex_layout};
use crate::translation::rectangles::CornersOfAnObjectThreadgroup;
use graphics_layer_metal::arguments::LaidOutStage;
use graphics_layer_metal::list::{RenderStage, Size};
use graphics_layer_metal::memory_use::MemoryUseOfStages;
use graphics_layer_metal::pipeline_description::{EmulatedGeometry, GeometryStages, MadeRenderPipeline, PipelineMaker, RenderPipelineDescription};
use graphics_layer_metal::translated_pipeline::{DescribedState, TranslatedGeometry, TranslatedRectangles, TranslatedRenderPipeline};
use graphics_layer_metal::fast_hash::{Map as HashMap};
use std::sync::{Arc, Mutex, PoisonError};

/// The object stage of rectangles runs one thread a corner, and a rectangle is given by three.
const ONE_THREAD: Size = [1; 3];

#[derive(Debug)]
pub struct RenderPipelineOfTheLayer {
    maker: &'static dyn PipelineMaker,
    layouts: Vec<(RenderStage, Option<Arc<LaidOutStage>>)>,
    /// Also what could not be made, so that no draw asks Metal twice.
    by_formats: Mutex<HashMap<AttachedFormats, Result<Arc<RenderPipeline>, NoPipeline>>>,
    /// Of a pipeline the tests of the passes made up: it, whatever is attached.
    #[cfg(test)]
    made_up: Option<Arc<RenderPipeline>>,
}

#[cfg(test)]
impl RenderPipelineOfTheLayer {
    /// For the tests of the passes: `pipeline` as it is said, which no maker made.
    pub(crate) fn made_up(pipeline: RenderPipeline, layouts: Vec<(RenderStage, Option<Arc<LaidOutStage>>)>) -> Self {
        Self {
            maker: super::made_up::MadeUpMaker::leaked(),
            layouts,
            by_formats: Mutex::default(),
            made_up: Some(Arc::new(pipeline)),
        }
    }
}

impl RenderPipelineOfTheLayer {
    pub(super) fn make(maker: &'static dyn PipelineMaker, translated: TranslatedRenderPipeline) -> Result<Self, NoPipeline> {
        let targets = TargetStates::of(&translated.state)?;
        let made = made_for(maker, &translated, &targets, &targets.formats)?;
        let (stage, program) = match translated.geometry {
            TranslatedGeometry::Vertex { program, .. } => (RenderStage::Vertex, program),
            TranslatedGeometry::Mesh { program, .. } => (RenderStage::Mesh, program),
            TranslatedGeometry::Rectangles(rectangles) => (RenderStage::Object, rectangles.program),
        };
        let mut layouts = vec![(stage, program.layout)];
        layouts.extend(translated.fragment.map(|program| (RenderStage::Fragment, program.layout)));
        Ok(Self {
            maker,
            layouts,
            by_formats: Mutex::new(HashMap::from_iter([(targets.formats, Ok(Arc::new(made)))])),
            #[cfg(test)]
            made_up: None,
        })
    }

    /// For a pass with these formats attached. The programs are not kept beside the pipeline,
    /// so for a new set of formats the translation is asked for them once more, and the draws
    /// of the pipeline wait.
    pub fn for_a_pass(
        &self,
        attached: &AttachedFormats,
        translated_again: impl FnOnce() -> Option<TranslatedRenderPipeline>,
    ) -> Result<Arc<RenderPipeline>, NoPipeline> {
        #[cfg(test)]
        if let Some(made_up) = &self.made_up {
            return Ok(made_up.clone());
        }
        let mut by_formats = self.by_formats.lock().unwrap_or_else(PoisonError::into_inner);
        let make = || {
            let translated = translated_again().ok_or(NoPipeline::NotTranslatedAgain)?;
            let targets = TargetStates::of(&translated.state)?;
            made_for(self.maker, &translated, &targets, attached).map(Arc::new)
        };
        by_formats.entry(*attached).or_insert_with(make).clone()
    }

    pub fn layout_of(&self, stage: RenderStage) -> Option<&LaidOutStage> {
        self.layouts.iter().find(|(of, _)| *of == stage)?.1.as_deref()
    }
}

impl Drop for RenderPipelineOfTheLayer {
    fn drop(&mut self) {
        let by_formats = self.by_formats.get_mut().unwrap_or_else(PoisonError::into_inner);
        for made in by_formats.values().flatten() {
            names::a_pipeline_goes(made.handle);
            self.maker.let_a_pipeline_go(made.handle);
        }
    }
}

fn made_for(
    maker: &dyn PipelineMaker,
    translated: &TranslatedRenderPipeline,
    targets: &TargetStates,
    attached: &AttachedFormats,
) -> Result<RenderPipeline, NoPipeline> {
    let DescribedState {
        vertex_elements,
        topology,
        sample_count,
        alpha_to_coverage,
        ..
    } = &translated.state;
    let vertices = match &translated.geometry {
        TranslatedGeometry::Vertex { inputs, .. } => vertex_layout(vertex_elements, inputs)?,
        TranslatedGeometry::Mesh { .. } => VertexLayout::default(),
        TranslatedGeometry::Rectangles(_) => VertexLayout {
            buffer_bindings: slots_named(vertex_elements)?,
            ..VertexLayout::default()
        },
    };
    let fragment = translated.fragment.as_ref();
    let colours = targets.drawn_into(attached);
    let made = maker.make_render_pipeline(&RenderPipelineDescription {
        geometry: match &translated.geometry {
            TranslatedGeometry::Vertex { program, .. } => GeometryStages::Vertex {
                program: program.function.in_its_library(),
                attributes: &vertices.attributes,
                topology: topology_class(*topology)?,
            },
            TranslatedGeometry::Mesh {
                program,
                threads_per_threadgroup,
            } => GeometryStages::Mesh {
                program: program.function.in_its_library(),
                threads_per_threadgroup: *threads_per_threadgroup,
            },
            TranslatedGeometry::Rectangles(rectangles) => GeometryStages::Emulated(EmulatedGeometry {
                object: rectangles.program.function.in_its_library(),
                fetch_of_a_vertex: rectangles.fetch_of_a_vertex.as_ref().map(|fetch| fetch.in_its_library()),
                mesh: rectangles.mesh.in_its_library(),
                vertex_output_byte_count: rectangles.vertex_output_byte_count,
            }),
        },
        fragment: fragment.map(|program| program.function.in_its_library()),
        colours,
        raster_sample_count: *sample_count,
        alpha_to_coverage: *alpha_to_coverage,
    })?;
    let (stage, program, mesh_threads, completes_rectangles) = match &translated.geometry {
        TranslatedGeometry::Vertex { program, .. } => (RenderStage::Vertex, program, None, None),
        // The game's mesh programs have no object stage before them.
        TranslatedGeometry::Mesh {
            program,
            threads_per_threadgroup,
        } => (RenderStage::Mesh, program, Some([ONE_THREAD, *threads_per_threadgroup]), None),
        TranslatedGeometry::Rectangles(rectangles) => {
            let Some(sizes) = sizes_for_rectangles(rectangles, &made) else {
                maker.let_a_pipeline_go(made.handle);
                return Err(NoPipeline::NoRoomForARectangle);
            };
            (RenderStage::Object, &rectangles.program, Some(sizes.threads()), Some(sizes))
        }
    };
    let programs = std::iter::once(program).chain(fragment);
    names::a_pipeline_is_made(made.handle, programs.map(|program| program.name.clone()).collect());
    Ok(RenderPipeline {
        handle: made.handle,
        raster_sample_count: *sample_count,
        stages: std::iter::once(stage).chain(fragment.map(|_| RenderStage::Fragment)).collect(),
        mesh_threads,
        vertex_buffer_bindings: vertices.buffer_bindings,
        memory_use_before_the_fragment_stage: program.memory_use,
        memory_use_of_the_fragment_stage: fragment.map_or(MemoryUseOfStages::default(), |program| program.memory_use),
        completes_rectangles,
    })
}

/// The sizes of the object and the mesh stage: as many whole rectangles as the payload
/// between the stages has room for and Metal runs threads, and what the mesh stage takes.
/// A draw of the pipeline is told these and refuses none of them.
fn sizes_for_rectangles(rectangles: &TranslatedRectangles, made: &MadeRenderPipeline) -> Option<SizesOfTheStages> {
    let corners_in_a_payload = rectangles.payload_byte_count.checked_div(rectangles.vertex_output_byte_count)?;
    let corners = CornersOfAnObjectThreadgroup::the_most_within(corners_in_a_payload.min(made.most_threads_per_object_threadgroup))?;
    SizesOfTheStages::of(
        corners,
        rectangles.triangles_per_mesh_threadgroup,
        rectangles.runs_of_the_mesh_stage,
    )
}

#[cfg(test)]
mod tests {
    use super::super::made_up::{MadeUpMaker, function, program};
    use super::*;
    use crate::translation::pipeline_state::StateNotKnown;
    use graphics_layer_metal::list::PipelineHandle;
    use graphics_layer_metal::pipeline_description::PipelineNotMade;
    use graphics_layer_metal::pixel_format::ColourPixelFormat;
    use graphics_layer_metal::translated_pipeline::DescribedTarget;

    const RGBA8: u32 = 28;
    const TRIANGLES: u32 = 3;

    fn drawing(geometry: TranslatedGeometry) -> TranslatedRenderPipeline {
        TranslatedRenderPipeline {
            geometry,
            fragment: Some(program("fragment")),
            state: DescribedState {
                targets: vec![DescribedTarget {
                    format: RGBA8,
                    blending: None,
                    write_mask: 0xf,
                }],
                sample_count: 1,
                topology: TRIANGLES,
                ..DescribedState::default()
            },
        }
    }

    fn vertices() -> TranslatedRenderPipeline {
        drawing(TranslatedGeometry::Vertex {
            program: program("vertex"),
            inputs: Vec::new(),
        })
    }

    fn rectangles(payload_byte_count: u32) -> TranslatedRenderPipeline {
        drawing(TranslatedGeometry::Rectangles(TranslatedRectangles {
            program: program("object"),
            mesh: function("mesh"),
            fetch_of_a_vertex: None,
            vertex_output_byte_count: 32,
            payload_byte_count,
            triangles_per_mesh_threadgroup: 8,
            runs_of_the_mesh_stage: 1,
        }))
    }

    fn one(format: ColourPixelFormat) -> AttachedFormats {
        let mut attached = [None; 8];
        attached[0] = Some(format);
        attached
    }

    fn not_asked() -> Option<TranslatedRenderPipeline> {
        panic!("the translation is asked for nothing that is made already")
    }

    #[test]
    fn a_set_of_formats_is_made_once_and_everything_goes_with_the_holder() {
        let maker = MadeUpMaker::leaked();
        let made = RenderPipelineOfTheLayer::make(maker, vertices()).unwrap();
        let named = one(ColourPixelFormat::Rgba8Unorm);
        let other = one(ColourPixelFormat::Rg11B10Float);
        assert_eq!(made.for_a_pass(&named, not_asked).unwrap().handle, PipelineHandle(1));
        assert_eq!(made.for_a_pass(&other, || Some(vertices())).unwrap().handle, PipelineHandle(2));
        assert_eq!(made.for_a_pass(&other, not_asked).unwrap().handle, PipelineHandle(2));
        drop(made);
        let mut let_go = maker.let_go();
        let_go.sort_by_key(|pipeline| pipeline.0);
        assert_eq!(let_go, [PipelineHandle(1), PipelineHandle(2)]);
    }

    #[test]
    fn what_metal_refused_is_not_asked_of_it_again() {
        let maker = MadeUpMaker::leaked();
        let made = RenderPipelineOfTheLayer::make(maker, vertices()).unwrap();
        maker.refuse();
        let other = one(ColourPixelFormat::Rg11B10Float);
        let refused = NoPipeline::NotMade(PipelineNotMade("refused".into()));
        assert_eq!(made.for_a_pass(&other, || Some(vertices())), Err(refused.clone()));
        assert_eq!(made.for_a_pass(&other, not_asked), Err(refused));
    }

    #[test]
    fn an_object_threadgroup_takes_whole_rectangles_that_fit_the_payload_and_metals_threads() {
        // The made-up maker runs 64 threads of an object stage at most.
        for (payload_byte_count, corners) in [(32 * 10, 9), (32 * 1000, 63)] {
            let made = RenderPipelineOfTheLayer::make(MadeUpMaker::leaked(), rectangles(payload_byte_count)).unwrap();
            let made = made.for_a_pass(&one(ColourPixelFormat::Rgba8Unorm), not_asked).unwrap();
            assert_eq!(made.mesh_threads, Some([[corners, 1, 1], [8, 1, 1]]));
            assert_eq!(made.stages, [RenderStage::Object, RenderStage::Fragment]);
        }
    }

    #[test]
    fn stages_without_room_for_a_rectangle_are_refused_and_leave_nothing() {
        let maker = MadeUpMaker::leaked();
        let refused = RenderPipelineOfTheLayer::make(maker, rectangles(32 * 2));
        assert_eq!(refused.err(), Some(NoPipeline::NoRoomForARectangle));
        assert_eq!(maker.let_go(), [PipelineHandle(1)]);
    }

    #[test]
    fn a_state_nobody_knows_is_refused_before_metal_is_asked() {
        let maker = MadeUpMaker::leaked();
        let mut translated = vertices();
        translated.state.topology = 4;
        let refused = RenderPipelineOfTheLayer::make(maker, translated);
        assert_eq!(refused.err(), Some(NoPipeline::State(StateNotKnown::Topology(4))));
        assert_eq!(maker.made_count(), 0);
    }
}
