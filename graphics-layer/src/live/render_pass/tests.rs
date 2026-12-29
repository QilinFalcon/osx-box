//! The keeping of passes against a host and a context that are made up: which draws begin a
//! pass, which go on with the one held, which are left out and why, and what is put into
//! the game's list when a pass ends or goes on in a list of its own.
//! Each test runs on a thread of its own, since a thread holds one pass and counts its own.
use super::*;
use crate::pass::bound::{
    BoundBuffer, BoundScissor, BoundTarget, BoundVertexBuffer, BoundViewport, PartRange, PipelineObject, ResourceObject, ViewObject,
    ViewOfTheHost,
};
use crate::pass::host::{MemoryUseOfStages, RenderPipeline, UseOfMemory};
use crate::pass::render_run::{ColourFacts, TextureOfATarget};
use crate::translation::viewport_scissor::TargetExtent;
use graphics_layer_metal::arguments::{LaidOutParameter, LaidOutStage, WordSource};
use graphics_layer_metal::list::{Command, PipelineHandle, RenderStage};
use graphics_layer_metal::pass_list::InPass;
use graphics_layer_metal::render_pass::{AtEnd, AtStart, PassCommand, PassTargets, TextureHandle};
use std::cell::Cell;
use std::sync::Mutex;

const CONTEXT: usize = 0x1000;
const LIST: ListObject = ListObject(0x7000);
const OTHER_LIST: ListObject = ListObject(0x7100);

/// A vertex and a fragment stage, no vertex buffer read.
const MAKES_ITS_VERTICES: PipelineObject = PipelineObject(1);
const READS_A_VERTEX_BUFFER: PipelineObject = PipelineObject(2);
const NOT_THE_HOSTS: PipelineObject = PipelineObject(3);
/// As `MAKES_ITS_VERTICES`, with arguments the host cannot stage.
const ARGUMENTS_NOT_EXPRESSIBLE: PipelineObject = PipelineObject(4);
const MESH: PipelineObject = PipelineObject(5);
/// As `MAKES_ITS_VERTICES`, with a stage that writes to a buffer.
const VERTEX_STAGE_WRITES: PipelineObject = PipelineObject(6);
const FRAGMENT_STAGE_WRITES: PipelineObject = PipelineObject(7);
/// As `MAKES_ITS_VERTICES`, with a fragment stage that stores into a texture and loads none.
const FRAGMENT_STAGE_STORES: PipelineObject = PipelineObject(8);
/// As `MAKES_ITS_VERTICES`, with a fragment stage that loads from a texture and writes nothing.
const FRAGMENT_STAGE_LOADS: PipelineObject = PipelineObject(9);

const VERTICES: AskedDraw = AskedDraw::Vertices {
    vertex_count: 3,
    instance_count: 1,
    first_vertex: 0,
};

/// What the made-up host was asked, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Asked {
    InsertPass {
        list: ListObject,
    },
    /// The game's own function sent what the context had gathered to the host's list.
    BarriersOfTheGame {
        groups: u32,
    },
}

#[derive(Debug, Default)]
struct MadeUpHost {
    asked: Mutex<Vec<Asked>>,
    /// The targets of every pass inserted, as its list says them.
    targets_of_the_passes: Mutex<Vec<graphics_layer_metal::render_pass::PassTargets>>,
    /// How many draws the list of every pass inserted holds.
    draw_counts_of_the_passes: Mutex<Vec<usize>>,
}

impl MadeUpHost {
    fn asked(&self) -> Vec<Asked> {
        self.asked.lock().unwrap().clone()
    }
}

/// What the host keeps with a pipeline object of the game.
impl MadeUpHost {
    fn render_pipeline(&self, pipeline: PipelineObject) -> Option<RenderPipeline> {
        if pipeline == NOT_THE_HOSTS {
            return None;
        }
        Some(RenderPipeline {
            handle: PipelineHandle(0x100 + pipeline.0 as u64),
            raster_sample_count: 1,
            stages: match pipeline {
                MESH => vec![RenderStage::Mesh, RenderStage::Fragment],
                _ => vec![RenderStage::Vertex, RenderStage::Fragment],
            },
            mesh_threads: (pipeline == MESH).then_some([[1, 1, 1], [32, 1, 1]]),
            vertex_buffer_bindings: match pipeline {
                READS_A_VERTEX_BUFFER => vec![Some(6)],
                _ => Vec::new(),
            },
            memory_use_before_the_fragment_stage: if pipeline == VERTEX_STAGE_WRITES {
                MemoryUseOfStages::NOT_KNOWN
            } else {
                MemoryUseOfStages::default()
            },
            memory_use_of_the_fragment_stage: match pipeline {
                FRAGMENT_STAGE_WRITES => MemoryUseOfStages::NOT_KNOWN,
                FRAGMENT_STAGE_STORES | FRAGMENT_STAGE_LOADS => MemoryUseOfStages {
                    textures: UseOfMemory {
                        stores: pipeline == FRAGMENT_STAGE_STORES,
                        loads: pipeline == FRAGMENT_STAGE_LOADS,
                        ..UseOfMemory::NONE
                    },
                    ..MemoryUseOfStages::default()
                },
                _ => MemoryUseOfStages::default(),
            },
            completes_rectangles: None,
        })
    }

    fn layout_of_stage(&self, pipeline: PipelineObject, _: Option<RenderStage>) -> Option<std::sync::Arc<LaidOutStage>> {
        (pipeline != ARGUMENTS_NOT_EXPRESSIBLE).then(|| {
            std::sync::Arc::new(LaidOutStage {
                parameters: vec![LaidOutParameter::Words(vec![WordSource::Zero; 6])],
                takes_views_by_number: false,
                traces: false,
                fixed_samplers: Vec::new(),
            })
        })
    }
}

impl PassHost for MadeUpHost {
    fn make_depth_stencil_state(
        &self,
        description: &graphics_layer_metal::render_pass::DepthStencilDescription,
    ) -> Result<graphics_layer_metal::render_pass::DepthStencilStateHandle, graphics_layer_metal::depth_stencil::DepthStencilStatus> {
        Ok(crate::pass::depth_stencil_states::made_up_handle_of(description))
    }

    fn pipeline_of_the_layer(&self, pipeline: PipelineObject) -> Option<std::sync::Arc<crate::pipelines::PipelineOfTheLayer>> {
        let layout_of = |stage| self.layout_of_stage(pipeline, Some(stage));
        Some(crate::pipelines::made_up::render_pipeline_of_the_layer(
            self.render_pipeline(pipeline)?,
            layout_of,
        ))
    }
}

impl PlaceInAList for MadeUpHost {
    fn put(&self, list: ListObject, work: Work) {
        let Work::Pass(finished) = work else {
            panic!("a pass is put: {work:?}")
        };
        let read =
            graphics_layer_metal::pass_list::read_pass_list(finished.words(), finished.upload_bytes().len()).expect("a list that reads back");
        self.targets_of_the_passes.lock().unwrap().push(read.targets);
        let is_a_draw = |command: &&InPass| {
            matches!(
                command,
                InPass::Render(Command::DrawMeshThreadgroups { .. })
                    | InPass::Pass(
                        PassCommand::Draw { .. }
                            | PassCommand::DrawIndexed { .. }
                            | PassCommand::DrawOfAStep { .. }
                            | PassCommand::DrawMeshThreadgroupsOfAStep { .. }
                    )
            )
        };
        self.draw_counts_of_the_passes
            .lock()
            .unwrap()
            .push(read.commands.iter().filter(is_a_draw).count());
        self.asked.lock().unwrap().push(Asked::InsertPass { list });
    }
}

/// A context whose state a test sets: the pipeline bound, or why the state cannot be read.
struct MadeUpContext {
    pipeline: Cell<Result<PipelineObject, StateNotRead>>,
    /// How often the state was asked for: each time the game may be asked for something.
    states_read: Cell<u32>,
    /// How often the layer had the game's function send what is gathered.
    sendings: Cell<u32>,
    /// The groups of barriers the game has gathered and not sent.
    gathered_groups: Cell<u32>,
    /// The host the game's function sends them to.
    host_of_the_list: Cell<Option<&'static MadeUpHost>>,
    /// The depth bounds the next draw tests, if it tests them.
    depth_bounds: Cell<Option<[f32; 2]>>,
    /// A view the program writes through lies on a plane of depth.
    writes_a_plane_of_depth: Cell<bool>,
    /// The targets are refused: their texture is attached in no format.
    targets_refused: Cell<bool>,
}

impl MadeUpContext {
    fn with(pipeline: PipelineObject) -> Self {
        Self {
            pipeline: Cell::new(Ok(pipeline)),
            states_read: Cell::new(0),
            sendings: Cell::new(0),
            gathered_groups: Cell::new(0),
            host_of_the_list: Cell::new(None),
            depth_bounds: Cell::new(None),
            writes_a_plane_of_depth: Cell::new(false),
            targets_refused: Cell::new(false),
        }
    }
}

impl ContextAtADraw for MadeUpContext {
    fn games_index_lists(&self) -> GamesIndexLists {
        GamesIndexLists::default()
    }

    fn bound_state(&self, _: &mut NotesOfAPass) -> Result<BoundDrawState, StateNotRead> {
        self.states_read.set(self.states_read.get() + 1);
        let pipeline = self.pipeline.get()?;
        // The vertices below lie in a commit the layer has a buffer over.
        crate::live::memory_of_the_game::a_commit_stands_in_a_test(
            crate::pass::host::BytesOfTheGame {
                address: 0x3000,
                byte_count: 4096,
            },
            0x7000_0000,
        );
        Ok(BoundDrawState {
            pipeline,
            primitive: 4,
            index_buffer: None,
            vertex_buffers: match pipeline {
                READS_A_VERTEX_BUFFER => vec![Some(BoundVertexBuffer {
                    buffer: BoundBuffer {
                        address: 0x3000,
                        byte_count: 4096,
                    },
                    stride: 20,
                })],
                _ => Vec::new(),
            },
            viewport: BoundViewport([0.0, 0.0, 1920.0, 1080.0, 0.0, 1.0]),
            scissor: BoundScissor([0, 0, 1920, 1080]),
            stencil_reference: 0,
            blend_factor: [0.0; 4],
            quad_mask: u64::MAX,
            depth_bounds: self.depth_bounds.get(),
            shading_rate: 0,
            prepared_states: crate::translation::fixed_state::prepared_states_that_test_nothing(),
            arguments: Vec::new(),
        })
    }

    fn targets_asked(&self, targets: &BoundTargets) -> TargetsAsked {
        let colour = ColourFacts {
            texture: TextureOfATarget {
                extent: TargetExtent { width: 1920, height: 1080 },
                mip_count: 1,
                layer_count: 1,
                attached: Ok(crate::target_textures::AttachedTexture {
                    handle: TextureHandle(0x500),
                    pixel_format: graphics_layer_metal::pixel_format::TargetPixelFormat::Colour(
                        graphics_layer_metal::pixel_format::ColourPixelFormat::Rgba8Unorm,
                    ),
                }),
            },
            at_start: AtStart::Kept,
            at_end: AtEnd::Stored,
        };
        TargetsAsked {
            bound: targets.clone(),
            colours: match self.targets_refused.get() {
                true => Vec::new(),
                false => targets.colours.iter().map(|target| target.as_ref().map(|_| colour)).collect(),
            },
            depth: None,
            sample_count: Some(1),
        }
    }

    fn gathered_barriers(&self) -> GatheredBarriers {
        GatheredBarriers {
            groups: self.gathered_groups.get(),
            of_textures: self.gathered_groups.get(),
            ..GatheredBarriers::default()
        }
    }

    fn writes_a_plane_of_depth(&self) -> bool {
        self.writes_a_plane_of_depth.get()
    }

    fn send_the_gathered_barriers(&self) {
        self.sendings.set(self.sendings.get() + 1);
        let groups = self.gathered_groups.replace(0);
        if let (Some(host), true) = (self.host_of_the_list.get(), groups > 0) {
            host.asked.lock().unwrap().push(Asked::BarriersOfTheGame { groups });
        }
    }
}

/// A view of the one level and layer of a texture of one level and one layer, as sga packs it.
fn target(resource: usize) -> BoundTarget {
    BoundTarget {
        view: ViewObject(resource + 0x40),
        of_the_host: ViewOfTheHost(resource as u64 + 0x80),
        resource: ResourceObject(resource),
        parts: PartRange([0, 1 | 1 << 5, 1 | 1 << 12]),
    }
}

fn one_colour(resource: usize) -> BoundTargets {
    BoundTargets {
        colours: vec![Some(target(resource))],
        depth: None,
    }
}

/// What one test works with: a host that lives as long as the process, as a host does.
struct Bench {
    host: &'static MadeUpHost,
}

impl Bench {
    fn new() -> Self {
        Self {
            host: Box::leak(Box::new(MadeUpHost::default())),
        }
    }

    fn draw(&self, list: ListObject, targets: &BoundTargets, asked: AskedDraw, at: &MadeUpContext) -> Came {
        record_the_arriving_draw(self.host, self.host, CONTEXT, list, targets, asked, at)
    }

    fn passes_put(&self) -> usize {
        self.host
            .asked()
            .iter()
            .filter(|asked| matches!(asked, Asked::InsertPass { .. }))
            .count()
    }
}

fn left_out_for(came: &Came, what: &str) -> bool {
    matches!(came, Came::LeftOut(why) if why.contains(what))
}

fn on_a_thread_of_its_own(test: impl FnOnce() + Send + 'static) {
    std::thread::spawn(test).join().expect("the test's thread");
}

#[test]
fn a_draw_function_of_the_game_asks_what_its_call_says_and_no_first_instance() {
    let record = crate::pass::bound::CountsRecord {
        buffer_object: 0x9000,
        byte_offset: 24,
    };
    assert_eq!(
        asked_draw(DrawCall::Plain {
            vertex_count: 3,
            instance_count: 2,
            first_vertex: 1,
            first_instance: 0
        }),
        AskedDraw::Vertices {
            vertex_count: 3,
            instance_count: 2,
            first_vertex: 1
        }
    );
    assert_eq!(
        asked_draw(DrawCall::Indexed {
            index_count: 6,
            instance_count: 2,
            first_index: 3,
            base_vertex: -1,
            first_instance: 0
        }),
        AskedDraw::Indexed {
            index_count: 6,
            instance_count: 2,
            first_index: 3,
            base_vertex: -1
        }
    );
    assert_eq!(
        asked_draw(DrawCall::Mesh {
            threadgroup_counts: [4, 1, 1]
        }),
        AskedDraw::MeshThreadgroups([4, 1, 1])
    );
    let in_record = |kind| asked_draw(DrawCall::InRecord { kind, record });
    assert_eq!(in_record(RecordKind::Plain), AskedDraw::VerticesInRecord(record));
    assert_eq!(in_record(RecordKind::Indexed), AskedDraw::IndexedInRecord(record));
    assert_eq!(in_record(RecordKind::Mesh), AskedDraw::MeshThreadgroupsInRecord(record));
}

#[test]
fn a_pass_goes_on_while_context_list_and_targets_stay_and_is_put_once() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        let targets = one_colour(0x500);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        at.pipeline.set(Ok(READS_A_VERTEX_BUFFER));
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        assert_eq!(at.sendings.get(), 3);
        assert_eq!(bench.host.asked(), Vec::new());
        // Other work is about to be put for another list: not this pass's end.
        assert!(!insert_the_pass_held_for(OTHER_LIST));
        assert!(insert_the_pass_held_for(LIST));
        assert_eq!(bench.host.asked(), vec![Asked::InsertPass { list: LIST },]);
        assert_eq!(*bench.host.draw_counts_of_the_passes.lock().unwrap(), vec![3]);
        assert!(!insert_the_pass_held_for(LIST));
    });
}

#[test]
fn a_draw_with_other_targets_or_for_another_list_ends_the_pass_held_and_begins_its_own() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        assert_eq!(bench.draw(LIST, &one_colour(0x500), VERTICES, &at), Came::Recorded);
        assert_eq!(bench.draw(LIST, &one_colour(0x510), VERTICES, &at), Came::Recorded);
        assert_eq!(bench.draw(OTHER_LIST, &one_colour(0x510), VERTICES, &at), Came::Recorded);
        assert_eq!(
            bench.host.asked(),
            vec![Asked::InsertPass { list: LIST }, Asked::InsertPass { list: LIST },]
        );
        // A dispatch of the layer is next on the thread: the pass held goes in first.
        insert_the_pass_this_thread_holds();
        assert_eq!(bench.host.asked()[2..], [Asked::InsertPass { list: OTHER_LIST },]);
    });
}

#[test]
fn a_draw_the_recorder_refuses_is_left_out_by_its_reason_and_the_pass_goes_on_whole() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        let targets = one_colour(0x500);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        at.pipeline.set(Ok(ARGUMENTS_NOT_EXPRESSIBLE));
        assert!(left_out_for(&bench.draw(LIST, &targets, VERTICES, &at), "NotStaged"));
        // Nothing was put for it: the pass is held as it was, and the next draw goes into it.
        assert_eq!(bench.host.asked(), Vec::new());
        at.pipeline.set(Ok(MAKES_ITS_VERTICES));
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        assert!(insert_the_pass_held_for(LIST));
        assert_eq!(*bench.host.draw_counts_of_the_passes.lock().unwrap(), vec![2]);
        // The game's function for the gathered barriers was called for all three.
        assert_eq!(at.sendings.get(), 3);
    });
}

#[test]
fn a_first_draw_that_is_refused_is_left_out_and_the_pass_begun_takes_the_next() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(ARGUMENTS_NOT_EXPRESSIBLE);
        let targets = one_colour(0x500);
        assert!(left_out_for(&bench.draw(LIST, &targets, VERTICES, &at), "NotStaged"));
        assert_eq!(at.sendings.get(), 1);
        at.pipeline.set(Ok(MAKES_ITS_VERTICES));
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        assert!(insert_the_pass_held_for(LIST));
        assert_eq!(*bench.host.draw_counts_of_the_passes.lock().unwrap(), vec![1]);
    });
}

#[test]
fn a_draw_without_a_program_is_left_out_and_the_pass_held_stays() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        let targets = one_colour(0x500);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        at.pipeline.set(Err(StateNotRead::NoProgramBound));
        assert!(left_out_for(&bench.draw(LIST, &targets, VERTICES, &at), "NoProgramBound"));
        assert!(OPEN.with_borrow(Option::is_some));
        assert_eq!(bench.host.asked(), Vec::new());
        // Without a pass held it is left out as well, and begins none.
        assert!(insert_the_pass_held_for(LIST));
        assert!(left_out_for(&bench.draw(LIST, &targets, VERTICES, &at), "NoProgramBound"));
        assert!(!OPEN.with_borrow(Option::is_some));
        assert_eq!(bench.passes_put(), 1);
    });
}

#[test]
fn a_draw_the_layer_has_no_pipeline_for_is_left_out_by_the_reason_there_is_none() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(NOT_THE_HOSTS);
        let targets = one_colour(0x500);
        assert!(left_out_for(
            &bench.draw(LIST, &targets, VERTICES, &at),
            "no pipeline: the game's object holds none"
        ));
        at.pipeline.set(Ok(MAKES_ITS_VERTICES));
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        at.pipeline.set(Ok(NOT_THE_HOSTS));
        assert!(left_out_for(
            &bench.draw(LIST, &targets, VERTICES, &at),
            "no pipeline: the game's object holds none"
        ));
        assert!(insert_the_pass_held_for(LIST));
        assert_eq!(*bench.host.draw_counts_of_the_passes.lock().unwrap(), vec![1]);
    });
}

#[test]
fn a_draw_on_targets_that_are_refused_is_left_out_and_begins_no_pass() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        at.targets_refused.set(true);
        let targets = one_colour(0x500);
        assert!(left_out_for(&bench.draw(LIST, &targets, VERTICES, &at), "the targets were refused"));
        assert!(!OPEN.with_borrow(Option::is_some));
        // The game's function sends the gathered barriers in front of such a draw as well.
        assert_eq!(at.sendings.get(), 1);
        // Each draw asks anew: once the targets are taken, a pass begins.
        at.targets_refused.set(false);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        assert_eq!(bench.host.asked(), Vec::new());
    });
}

#[test]
fn a_draw_whose_program_writes_a_view_on_a_plane_of_depth_is_left_out_by_that_name() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        at.writes_a_plane_of_depth.set(true);
        let targets = one_colour(0x500);
        // A pipeline whose stages write nothing is not asked.
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        at.pipeline.set(Ok(FRAGMENT_STAGE_STORES));
        assert!(left_out_for(
            &bench.draw(LIST, &targets, VERTICES, &at),
            "writes a view on a plane of depth"
        ));
        at.writes_a_plane_of_depth.set(false);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        assert!(insert_the_pass_held_for(LIST));
        assert_eq!(*bench.host.draw_counts_of_the_passes.lock().unwrap(), vec![2]);
    });
}

#[test]
fn a_draw_whose_pipeline_is_not_ready_is_left_out_under_its_own_name_and_the_pass_goes_on() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        let targets = one_colour(0x500);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        at.pipeline.set(Err(StateNotRead::ObjectWithoutPipeline));
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::PipelineNotReady);
        assert_eq!(bench.host.asked(), Vec::new());
        at.pipeline.set(Ok(MAKES_ITS_VERTICES));
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        assert!(insert_the_pass_held_for(LIST));
        assert_eq!(bench.host.asked(), vec![Asked::InsertPass { list: LIST },]);
        // The game's function for the gathered barriers was called for all three.
        assert_eq!(at.sendings.get(), 3);
        // The third draw is one the game may not have drawn. (The counts are the process's.)
        assert!(OUTCOMES.count_of(DRAWS_NEXT_AFTER_A_PIPELINE_NOT_READY) >= 1);
        assert!(OUTCOMES.count_of(DRAWS_LEFT_OUT_PIPELINE_NOT_READY) >= 1);
    });
}

#[test]
fn a_first_draw_whose_pipeline_is_not_ready_begins_no_pass() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        at.pipeline.set(Err(StateNotRead::ObjectWithoutPipeline));
        assert_eq!(bench.draw(LIST, &one_colour(0x500), VERTICES, &at), Came::PipelineNotReady);
        assert_eq!(bench.host.asked(), Vec::new());
        assert_eq!(at.sendings.get(), 1);
        assert!(!OPEN.with_borrow(Option::is_some));
    });
}

#[test]
fn the_lookup_is_asked_again_in_a_pass_only_for_another_key() {
    let lookups = Cell::new(0);
    let look_up = |object: usize| {
        let lookups = &lookups;
        move || {
            lookups.set(lookups.get() + 1);
            object
        }
    };
    let mut asked_last = None;
    assert_eq!(object_of_key(&mut asked_last, &[1, 2, 3], look_up(0x100)), 0x100);
    // The same key: the object noted, and the game is not asked.
    assert_eq!(object_of_key(&mut asked_last, &[1, 2, 3], look_up(0x999)), 0x100);
    assert_eq!(lookups.get(), 1);
    assert_eq!(object_of_key(&mut asked_last, &[1, 2, 4], look_up(0x200)), 0x200);
    // The key asked before the last is asked again: one note, not a store of objects.
    assert_eq!(object_of_key(&mut asked_last, &[1, 2, 3], look_up(0x300)), 0x300);
    assert_eq!(lookups.get(), 3);
}

#[test]
fn barriers_the_game_gathered_are_sent_in_front_of_the_pass_that_begins() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        at.host_of_the_list.set(Some(bench.host));
        at.gathered_groups.set(2);
        let targets = one_colour(0x500);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        assert!(insert_the_pass_held_for(LIST));
        assert_eq!(
            bench.host.asked(),
            vec![Asked::BarriersOfTheGame { groups: 2 }, Asked::InsertPass { list: LIST },]
        );
        assert_eq!(at.gathered_groups.get(), 0);
    });
}

#[test]
fn barriers_gathered_between_two_draws_stand_between_them_and_the_pass_goes_on_behind() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        at.host_of_the_list.set(Some(bench.host));
        let targets = one_colour(0x500);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        at.gathered_groups.set(1);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        // And once more in the same pass.
        at.gathered_groups.set(3);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        assert!(insert_the_pass_held_for(LIST));
        assert_eq!(
            bench.host.asked(),
            vec![
                Asked::InsertPass { list: LIST },
                Asked::BarriersOfTheGame { groups: 1 },
                Asked::InsertPass { list: LIST },
                Asked::BarriersOfTheGame { groups: 3 },
                Asked::InsertPass { list: LIST },
            ]
        );
        assert!(OUTCOMES.count_of(PASSES_GONE_ON) >= 2);
        assert!(OUTCOMES.count_of(WHY_BARRIERS) >= 2);
    });
}

#[test]
fn no_draw_leaves_barriers_of_the_game_gathered_whatever_comes_of_it() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        at.host_of_the_list.set(Some(bench.host));
        let targets = one_colour(0x500);
        // The game's draw function, which would send them, runs for none of these.
        for pipeline in [
            Ok(MAKES_ITS_VERTICES),
            Err(StateNotRead::ObjectWithoutPipeline),
            Err(StateNotRead::NoProgramBound),
            Ok(ARGUMENTS_NOT_EXPRESSIBLE),
            Ok(MAKES_ITS_VERTICES),
        ] {
            at.pipeline.set(pipeline);
            at.gathered_groups.set(1);
            bench.draw(LIST, &targets, VERTICES, &at);
            assert_eq!(at.gathered_groups.get(), 0, "a draw left barriers of the game unsent");
        }
        let sent = bench
            .host
            .asked()
            .iter()
            .filter(|asked| matches!(asked, Asked::BarriersOfTheGame { .. }))
            .count();
        assert_eq!(sent, 5);
    });
}

#[test]
fn a_pass_whose_list_is_full_goes_in_and_goes_on_in_a_list_of_its_own_with_the_draw() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        let targets = one_colour(0x500);
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        // No room is left in the list for the bytes of one more draw.
        OPEN.with_borrow_mut(|open| {
            let pass = open.take().expect("a pass is held");
            *open = Some(OpenPass {
                run: pass.run.with_room_for_upload_bytes(0),
                ..pass
            });
        });
        assert_eq!(bench.draw(LIST, &targets, VERTICES, &at), Came::Recorded);
        assert_eq!(bench.host.asked(), vec![Asked::InsertPass { list: LIST },]);
        assert!(insert_the_pass_held_for(LIST));
        assert_eq!(*bench.host.draw_counts_of_the_passes.lock().unwrap(), vec![1, 1]);
        // The pass keeps its targets between the two lists.
        for pass in bench.host.targets_of_the_passes.lock().unwrap().iter() {
            let [Some(colour)] = pass.colours.as_slice() else {
                panic!("one colour target: {pass:?}");
            };
            assert_eq!((colour.at_start, colour.at_end), (AtStart::Kept, AtEnd::Stored));
        }
    });
}

#[test]
fn only_a_full_list_and_a_record_after_writes_are_ended_by_a_list_of_its_own() {
    assert_eq!(ended_by_a_list_of_its_own(&DrawRefused::ListIsFull), Some(WHY_FULL));
    assert_eq!(
        ended_by_a_list_of_its_own(&DrawRefused::RecordAfterStagesThatWrite),
        Some(WHY_A_RECORD_AFTER_WRITES)
    );
    assert_eq!(
        ended_by_a_list_of_its_own(&DrawRefused::RecordAfterStagesThatWriteInAnotherState),
        Some(WHY_A_RECORD_AFTER_WRITES)
    );
    assert_eq!(ended_by_a_list_of_its_own(&DrawRefused::NoPipeline), None);
    assert_eq!(ended_by_a_list_of_its_own(&DrawRefused::NoIndexBuffer), None);
}

/// A context with no target bound draws a pass all the same: one pass for its draws, which
/// goes on while nothing else is bound.
#[test]
fn a_pass_without_a_target_goes_on_as_any_other() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        let no_target = BoundTargets {
            colours: Vec::new(),
            depth: None,
        };
        let before = OUTCOMES.count_of(PASSES_WITHOUT_A_TARGET);
        for _ in 0..2 {
            assert_eq!(bench.draw(LIST, &no_target, VERTICES, &at), Came::Recorded);
        }
        insert_the_pass_this_thread_holds();
        assert_eq!(bench.host.asked(), vec![Asked::InsertPass { list: LIST },]);
        assert!(OUTCOMES.count_of(PASSES_WITHOUT_A_TARGET) > before);
        // Without a pipeline nothing says how many samples a pixel of the area has.
        at.pipeline.set(Ok(NOT_THE_HOSTS));
        assert!(left_out_for(&bench.draw(LIST, &no_target, VERTICES, &at), "no pipeline"));
        assert!(!OPEN.with_borrow(Option::is_some));
    });
}

fn a_clear_of(texture: u64) -> (PassTargets, graphics_layer_metal::list::RecordedList) {
    let targets = PassTargets {
        colours: vec![Some(graphics_layer_metal::render_pass::ColourTarget {
            part: graphics_layer_metal::render_pass::TexturePart {
                texture: TextureHandle(texture),
                mip_level: 0,
                layer: 0,
            },
            at_start: AtStart::Cleared([0.0, 0.0, 0.0, 1.0]),
            at_end: AtEnd::Stored,
        })],
        depth: None,
        array_length: 0,
    };
    let pass = graphics_layer_metal::pass_list::PassListRecorder::new(&targets).finish();
    (targets, pass)
}

fn starts_of_the_passes(bench: &Bench) -> Vec<(u64, bool)> {
    let passes = bench.host.targets_of_the_passes.lock().unwrap();
    passes
        .iter()
        .map(|targets| {
            let colour = targets.colours[0].expect("a colour target");
            (colour.part.texture.0, matches!(colour.at_start, AtStart::Cleared(_)))
        })
        .collect()
}

#[test]
fn a_clear_that_waits_becomes_the_start_of_the_pass_that_keeps_its_target() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        let (targets, pass) = a_clear_of(0x500);
        super::super::clears_that_wait::hold(bench.host, LIST, targets, pass);
        assert_eq!(bench.draw(LIST, &one_colour(0x500), VERTICES, &at), Came::Recorded);
        assert_eq!(bench.host.asked(), Vec::new());
        assert!(crate::live::compute_pass::put_in_what_this_thread_holds_for(LIST));
        // One pass, the game's draw in it, cleared at its start.
        assert_eq!(starts_of_the_passes(&bench), vec![(0x500, true)]);
        assert_eq!(*bench.host.draw_counts_of_the_passes.lock().unwrap(), vec![1]);
        // The pass after it keeps what it finds.
        assert_eq!(bench.draw(LIST, &one_colour(0x500), VERTICES, &at), Came::Recorded);
        assert!(insert_the_pass_held_for(LIST));
        assert_eq!(starts_of_the_passes(&bench), vec![(0x500, true), (0x500, false)]);
    });
}

#[test]
fn a_clear_of_another_texture_or_before_other_work_goes_in_alone_where_it_stood() {
    on_a_thread_of_its_own(|| {
        let bench = Bench::new();
        let at = MadeUpContext::with(MAKES_ITS_VERTICES);
        // Another texture than the pass attaches: the clear first, then the pass as it was.
        let (targets, pass) = a_clear_of(0x700);
        super::super::clears_that_wait::hold(bench.host, LIST, targets, pass);
        assert_eq!(bench.draw(LIST, &one_colour(0x500), VERTICES, &at), Came::Recorded);
        assert!(insert_the_pass_held_for(LIST));
        assert_eq!(starts_of_the_passes(&bench), vec![(0x700, true), (0x500, false)]);
        assert_eq!(*bench.host.draw_counts_of_the_passes.lock().unwrap(), vec![0, 1]);

        // Other work follows in the list, or it closes: the clear goes in at the notice, and a pass
        // for another list does not take it.
        let (targets, pass) = a_clear_of(0x500);
        super::super::clears_that_wait::hold(bench.host, LIST, targets, pass);
        assert_eq!(bench.draw(OTHER_LIST, &one_colour(0x500), VERTICES, &at), Came::Recorded);
        assert!(insert_the_pass_held_for(OTHER_LIST));
        assert_eq!(starts_of_the_passes(&bench)[2..], [(0x500, false)]);
        assert!(!crate::live::compute_pass::put_in_what_this_thread_holds_for(LIST));
        assert_eq!(starts_of_the_passes(&bench)[3..], [(0x500, true)]);
        assert_eq!(bench.host.draw_counts_of_the_passes.lock().unwrap()[3..], [0]);
        // Nothing waits any more.
        assert!(!crate::live::compute_pass::put_in_what_this_thread_holds_for(LIST));
        assert_eq!(starts_of_the_passes(&bench).len(), 4);
    });
}
