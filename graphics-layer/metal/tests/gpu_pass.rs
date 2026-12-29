//! Lists that are whole render passes, run on the GPU through the native pass encoder, with a
//! host made for the test. The pixels of the targets are compared with what the recorded
//! commands must give.
//!
//! Short and bounded on purpose: one process, one test that runs its cases one after the
//! other, targets of 16 by 16 pixels, a few draws a pass, a memory cap, no loop in a shader,
//! and a stop at the first GPU error or timeout.
//!   cargo test --offline --features gpu-tests --test gpu_pass
#![cfg(all(feature = "gpu-tests", target_os = "macos"))]

mod buffer_copy_cases;
mod copy_cases;
mod depth_bounds_cases;
mod depth_plane_cases;
mod depth_read_cases;
mod gpu_host;
mod header_values;
mod late_cases;
mod no_target_cases;
mod order_cases;
mod pass_host;
mod pass_scene;
mod picture;
mod present_cases;
mod raster_cases;
mod rectangle_cases;
mod sample_count_cases;
mod step_cases;
mod target_cases;
mod target_texture_cases;
mod texture_cases;

use pass_host::{
    TEXTURE_COLOUR, TEXTURE_DEPTH, VERTEX_BUFFER_BINDING, VERTEX_TABLE_BUFFER_BINDING_COUNT, assert_picture, render_target, run, texture,
};
use pass_scene::{
    FIRST_VERTEX_OF_THE_LEFT_HALF, FIRST_VERTEX_OF_THE_WHOLE, LAYER_COUNT, NARROW_STRIDE, Paint, STRIP_AS_TRIANGLES, STRIP_RECORD_WORD,
    STRIP_VERTEX_COUNT, Scene, THREADGROUPS_RECORD, THREADGROUPS_RECORD_WORD, TRIANGLES_RECORD_WORD, WIDE_STRIDE, first_part_of,
    fixed_state, part_of, record_paint, strip,
};
use picture::{Area, BLACK, BLUE, GREEN, LEFT_HALF, Picture, RED, SIDE, WHITE, WHOLE, YELLOW, as_doubles, as_floats, offset_by_pixels};
use graphics_layer_metal::Address;
use graphics_layer_metal::list::{Command, ListRecorder, PipelineHandle, RecordedList, RenderStage};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{
    AtEnd, AtStart, ColourTarget, DepthStencilStateHandle, DepthTarget, PassCommand, PassTargets, PrimitiveType, TextureHandle, TexturePart,
};

/// One pass with a draw of every sort that reads vertices, each with arguments of its own:
/// by given counts, indexed with a base vertex, from a record, indexed from a record. Depth is
/// tested, so the pixels show which draw was nearest; a scissor cuts one draw and a buffer of
/// another stride feeds one.
fn a_pass_draws_what_was_recorded(scene: &Scene) {
    let nearer_than_the_whole = 0.5;
    let the_whole = 0.75;
    let scissor = Area {
        x: 4,
        y: 0,
        width: 8,
        height: 4,
    };
    let mut recorder = PassListRecorder::new(&scene.cleared_targets());
    recorder.record(PassCommand::SetPipeline(scene.plain_pipeline));
    recorder.record(fixed_state(Some(scene.depth_less_and_written)));
    recorder.record(PassCommand::SetViewport(WHOLE.viewport()));
    recorder.record(PassCommand::SetScissor(WHOLE.scissor()));

    recorder.record(scene.narrow_vertex_buffer());
    record_paint(
        &mut recorder,
        RenderStage::Vertex,
        &Paint {
            depth: nearer_than_the_whole,
            ..Paint::plain(RED)
        },
    );
    recorder.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));

    // The whole target, farther away: it shows only where the left half is not.
    record_paint(
        &mut recorder,
        RenderStage::Vertex,
        &Paint {
            depth: the_whole,
            ..Paint::plain(GREEN)
        },
    );
    recorder.record(PassCommand::DrawIndexed {
        primitive: PrimitiveType::Triangle,
        index_buffer: scene.index_buffer(),
        index_count: STRIP_AS_TRIANGLES.len() as u32,
        instance_count: 1,
        base_vertex: FIRST_VERTEX_OF_THE_WHOLE as i32,
        first_instance: 0,
    });

    // The top half from the buffer of the other stride, nearest of all, cut by a scissor.
    recorder.record(PassCommand::SetVertexBuffer {
        binding: VERTEX_BUFFER_BINDING,
        address: Address::known(scene.wide_vertices.gpu_address),
        stride: WIDE_STRIDE,
    });
    recorder.record(PassCommand::SetScissor(scissor.scissor()));
    record_paint(
        &mut recorder,
        RenderStage::Vertex,
        &Paint {
            depth: 0.25,
            ..Paint::plain(BLUE)
        },
    );
    let results = step_cases::record_bounded_copy_of_a_draw(
        &mut recorder,
        scene.record_at(STRIP_RECORD_WORD),
        step_cases::MANY,
        None,
    );
    recorder.record(PassCommand::DrawOfAStep {
        primitive: PrimitiveType::TriangleStrip,
        index_buffer: None,
        results,
    });

    // The left half again, moved down so that only its top quarter is left on the target.
    let moved_down = 12;
    recorder.record(scene.narrow_vertex_buffer());
    recorder.record(PassCommand::SetScissor(WHOLE.scissor()));
    record_paint(
        &mut recorder,
        RenderStage::Vertex,
        &Paint {
            colour: WHITE,
            offset: offset_by_pixels(0, moved_down),
            depth: 0.125,
        },
    );
    let triangles = scene.record_at(TRIANGLES_RECORD_WORD);
    let results =
        step_cases::record_bounded_copy_of_a_draw(&mut recorder, triangles, step_cases::MANY, Some(STRIP_AS_TRIANGLES.len() as u32));
    recorder.record(PassCommand::DrawOfAStep {
        primitive: PrimitiveType::Triangle,
        index_buffer: Some(scene.index_buffer()),
        results,
    });

    // Draws of nothing leave the target alone.
    record_paint(
        &mut recorder,
        RenderStage::Vertex,
        &Paint {
            depth: 0.0,
            ..Paint::plain(YELLOW)
        },
    );
    recorder.record(PassCommand::Draw {
        primitive: PrimitiveType::TriangleStrip,
        first_vertex: FIRST_VERTEX_OF_THE_WHOLE,
        vertex_count: STRIP_VERTEX_COUNT,
        instance_count: 0,
        first_instance: 0,
    });
    recorder.record(PassCommand::DrawIndexed {
        primitive: PrimitiveType::Triangle,
        index_buffer: scene.index_buffer(),
        index_count: 0,
        instance_count: 1,
        base_vertex: FIRST_VERTEX_OF_THE_WHOLE as i32,
        first_instance: 0,
    });

    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    let moved_left_half = Area {
        x: 0,
        y: moved_down as u32,
        width: SIDE / 2,
        height: SIDE - moved_down as u32,
    };
    let expected = Picture::of_one_colour(GREEN)
        .with(LEFT_HALF, RED)
        .with(scissor, BLUE)
        .with(moved_left_half, WHITE);
    assert_picture(&scene.host, scene.colour, 0, &expected, "a pass with a draw of every sort");
}

/// Two passes on the same targets. The first writes stencil; the second keeps what the first
/// stored and tests against it, then draws through a smaller viewport, then with another
/// pipeline that multiplies by the blend colour, with no depth and stencil state at all.
fn a_second_pass_keeps_what_the_first_stored(scene: &Scene) {
    const MARK: u32 = 7;
    let mut first = PassListRecorder::new(&scene.cleared_targets());
    first.record(PassCommand::SetPipeline(scene.plain_pipeline));
    first.record(fixed_state(Some(scene.stencil_replaced)));
    first.record(PassCommand::SetStencilReference(MARK));
    first.record(scene.narrow_vertex_buffer());
    record_paint(&mut first, RenderStage::Vertex, &Paint::plain(RED));
    first.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));
    run(&scene.host, &first.finish()).assert_ran_to_the_end();
    let after_the_first = Picture::of_one_colour(BLACK).with(LEFT_HALF, RED);
    assert_picture(&scene.host, scene.colour, 0, &after_the_first, "the pass that marks stencil");

    let bottom_right_quarter = Area {
        x: SIDE / 2,
        y: SIDE / 2,
        width: SIDE / 2,
        height: SIDE / 2,
    };
    let top_left_corner = Area {
        x: 0,
        y: 0,
        width: 4,
        height: 4,
    };
    let mut second = PassListRecorder::new(&scene.kept_targets());
    second.record(PassCommand::SetPipeline(scene.plain_pipeline));
    second.record(fixed_state(Some(scene.stencil_equal)));
    second.record(scene.narrow_vertex_buffer());
    // The whole target, but only where the first pass left its mark.
    second.record(PassCommand::SetStencilReference(MARK));
    record_paint(&mut second, RenderStage::Vertex, &Paint::plain(GREEN));
    second.record(strip(FIRST_VERTEX_OF_THE_WHOLE));
    // The whole rectangle through a viewport of a quarter, where stencil is still as cleared.
    second.record(PassCommand::SetStencilReference(0));
    second.record(PassCommand::SetViewport(bottom_right_quarter.viewport()));
    record_paint(&mut second, RenderStage::Vertex, &Paint::plain(BLUE));
    second.record(strip(FIRST_VERTEX_OF_THE_WHOLE));
    // White times the blend colour, over what the draws before left, inside a scissor.
    second.record(PassCommand::SetPipeline(scene.blending_pipeline));
    second.record(fixed_state(None));
    second.record(PassCommand::SetViewport(WHOLE.viewport()));
    second.record(PassCommand::SetScissor(top_left_corner.scissor()));
    second.record(PassCommand::SetBlendColour(as_floats(YELLOW)));
    record_paint(&mut second, RenderStage::Vertex, &Paint::plain(WHITE));
    second.record(strip(FIRST_VERTEX_OF_THE_WHOLE));
    run(&scene.host, &second.finish()).assert_ran_to_the_end();

    let expected = Picture::of_one_colour(BLACK)
        .with(LEFT_HALF, GREEN)
        .with(bottom_right_quarter, BLUE)
        .with(top_left_corner, YELLOW);
    assert_picture(&scene.host, scene.colour, 0, &expected, "the pass that keeps what the first stored");
}

/// Mesh threadgroups by given counts and by counts in a record, each with arguments of the mesh
/// stage, with the viewport, the scissor and the fixed state a new pass has.
fn mesh_threadgroups_draw_by_given_counts_and_from_a_record(scene: &Scene) {
    const BLOCK_SIDE: u32 = SIDE / 4;
    let down = 2 * BLOCK_SIDE;
    let mut recorder = PassListRecorder::new(&scene.cleared_targets());
    recorder.record(PassCommand::SetPipeline(scene.mesh_pipeline));
    record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(RED));
    recorder.record_render(Command::DrawMeshThreadgroups {
        threadgroup_counts: [2, 1, 1],
        threads_per_object_threadgroup: [1, 1, 1],
        threads_per_mesh_threadgroup: [1, 1, 1],
    });
    record_paint(
        &mut recorder,
        RenderStage::Mesh,
        &Paint {
            offset: offset_by_pixels(0, down as i32),
            ..Paint::plain(GREEN)
        },
    );
    let results = step_cases::record_bounded_copy(
        &mut recorder,
        scene.record_at(THREADGROUPS_RECORD_WORD),
        step_cases::MANY,
    );
    recorder.record(step_cases::draw_of(results));
    record_paint(&mut recorder, RenderStage::Mesh, &Paint::plain(BLUE));
    recorder.record_render(Command::DrawMeshThreadgroups {
        threadgroup_counts: [0, 1, 1],
        threads_per_object_threadgroup: [1, 1, 1],
        threads_per_mesh_threadgroup: [1, 1, 1],
    });
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();

    let blocks = |count: u32, y: u32| Area {
        x: 0,
        y,
        width: count * BLOCK_SIDE,
        height: BLOCK_SIDE,
    };
    let expected = Picture::of_one_colour(BLACK)
        .with(blocks(2, 0), RED)
        .with(blocks(THREADGROUPS_RECORD[0], down), GREEN);
    assert_picture(&scene.host, scene.colour, 0, &expected, "mesh threadgroups");
}

/// Layered targets: the shader picks the layer of each instance. Then a pass on one layer of
/// the same textures.
fn layered_targets_take_what_the_shader_sends_to_each_layer(scene: &Scene) {
    let layered = PassTargets {
        colours: vec![Some(ColourTarget {
            part: first_part_of(scene.layered_colour),
            at_start: AtStart::Cleared(as_doubles(BLACK)),
            at_end: AtEnd::Stored,
        })],
        depth: Some(DepthTarget {
            part: first_part_of(scene.layered_depth_and_stencil),
            depth_at_start: AtStart::Cleared(1.0),
            depth_at_end: AtEnd::Discarded,
            stencil: Some((AtStart::Cleared(0), AtEnd::Discarded)),
        }),
        array_length: LAYER_COUNT,
    };
    let mut recorder = PassListRecorder::new(&layered);
    recorder.record(PassCommand::SetPipeline(scene.layered_pipeline));
    recorder.record(scene.narrow_vertex_buffer());
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(GREEN));
    // Instances 1 and 2: the layer of an instance is its number.
    recorder.record(PassCommand::Draw {
        primitive: PrimitiveType::TriangleStrip,
        first_vertex: FIRST_VERTEX_OF_THE_WHOLE,
        vertex_count: STRIP_VERTEX_COUNT,
        instance_count: 2,
        first_instance: 1,
    });
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    let cleared = Picture::of_one_colour(BLACK);
    let drawn = Picture::of_one_colour(GREEN);
    assert_picture(&scene.host, scene.layered_colour, 0, &cleared, "the layer no instance went to");
    assert_picture(
        &scene.host,
        scene.layered_colour,
        1,
        &drawn,
        "the layer of the first instance drawn",
    );
    assert_picture(
        &scene.host,
        scene.layered_colour,
        2,
        &drawn,
        "the layer of the second instance drawn",
    );

    const ONE_LAYER: u32 = 1;
    let one_layer = PassTargets {
        colours: vec![Some(ColourTarget {
            part: part_of(scene.layered_colour, ONE_LAYER),
            at_start: AtStart::Kept,
            at_end: AtEnd::Stored,
        })],
        depth: Some(DepthTarget {
            part: part_of(scene.layered_depth_and_stencil, ONE_LAYER),
            depth_at_start: AtStart::Undefined,
            depth_at_end: AtEnd::Discarded,
            stencil: Some((AtStart::Undefined, AtEnd::Discarded)),
        }),
        array_length: 0,
    };
    let mut recorder = PassListRecorder::new(&one_layer);
    recorder.record(PassCommand::SetPipeline(scene.plain_pipeline));
    recorder.record(scene.narrow_vertex_buffer());
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(RED));
    recorder.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    assert_picture(&scene.host, scene.layered_colour, 0, &cleared, "a layer the pass did not name");
    assert_picture(
        &scene.host,
        scene.layered_colour,
        1,
        &drawn.clone().with(LEFT_HALF, RED),
        "the layer the pass named",
    );
    assert_picture(&scene.host, scene.layered_colour, 2, &drawn, "a layer the pass did not name");
}

/// Passes of targets alone: a colour target without depth, and a depth target without stencil
/// and without colour.
fn a_pass_of_targets_alone_clears_them(scene: &Scene) {
    let colour_alone = PassTargets {
        colours: vec![
            None,
            Some(ColourTarget {
                part: first_part_of(scene.colour),
                at_start: AtStart::Cleared(as_doubles(YELLOW)),
                at_end: AtEnd::Stored,
            }),
        ],
        depth: None,
        array_length: 0,
    };
    run(&scene.host, &PassListRecorder::new(&colour_alone).finish()).assert_ran_to_the_end();
    assert_picture(
        &scene.host,
        scene.colour,
        0,
        &Picture::of_one_colour(YELLOW),
        "a pass that only clears",
    );

    let depth_without_stencil = render_target(&scene.host, TEXTURE_DEPTH, 0);
    let depth_alone = PassTargets {
        colours: Vec::new(),
        depth: Some(DepthTarget {
            part: first_part_of(depth_without_stencil),
            depth_at_start: AtStart::Cleared(0.0),
            depth_at_end: AtEnd::Stored,
            stencil: None,
        }),
        array_length: 0,
    };
    run(&scene.host, &PassListRecorder::new(&depth_alone).finish()).assert_ran_to_the_end();
}

/// The number the native header gives a status.
fn status(name: &str) -> u32 {
    header_values::header_value(include_str!("../native/metal4_encoder.h"), name) as u32
}

fn assert_refused(scene: &Scene, list: &RecordedList, status_name: &str, what: &str) {
    let run = run(&scene.host, list);
    assert_eq!((run.list_status, run.sent_to_the_gpu), (status(status_name), false), "{what}");
}

fn assert_targets_refused(scene: &Scene, targets: &PassTargets, status_name: &str, what: &str) {
    assert_refused(scene, &PassListRecorder::new(targets).finish(), status_name, what);
}

fn targets_the_host_cannot_make_a_pass_of_never_reach_the_gpu(scene: &Scene) {
    const DOES_NOT_FIT: &str = "GRAPHICS_LAYER_LIST_TEXTURE_DOES_NOT_FIT_ITS_TARGET";
    let good = scene.cleared_targets();
    let with_colour_part = |part: TexturePart| {
        let mut targets = good.clone();
        targets.colours[0].as_mut().unwrap().part = part;
        targets
    };
    let with_depth = |change: &dyn Fn(&mut DepthTarget)| {
        let mut targets = good.clone();
        change(targets.depth.as_mut().unwrap());
        targets
    };
    let with_array_length = |colour: TextureHandle, depth: TextureHandle, array_length: u32| {
        let mut targets = with_colour_part(first_part_of(colour));
        targets.depth.as_mut().unwrap().part = first_part_of(depth);
        targets.array_length = array_length;
        targets
    };
    let unknown = TextureHandle(1000);
    let depth_without_stencil = render_target(&scene.host, TEXTURE_DEPTH, 0);
    let not_a_render_target = texture(&scene.host, TEXTURE_COLOUR, 0, 1, false);
    let multisampled = texture(&scene.host, TEXTURE_COLOUR, 0, 4, true);

    assert_targets_refused(
        scene,
        &with_colour_part(first_part_of(unknown)),
        "GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE",
        "no such colour texture",
    );
    assert_targets_refused(
        scene,
        &with_depth(&|depth| depth.part = first_part_of(unknown)),
        "GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE",
        "no such depth texture",
    );
    let refusals = [
        ("depth as a colour target", with_colour_part(first_part_of(scene.depth_and_stencil))),
        (
            "colour as the depth target",
            with_depth(&|depth| depth.part = first_part_of(scene.colour)),
        ),
        (
            "stencil actions for a texture without stencil",
            with_depth(&|depth| depth.part = first_part_of(depth_without_stencil)),
        ),
        (
            "no stencil actions for a texture with stencil",
            with_depth(&|depth| depth.stencil = None),
        ),
        (
            "a mip level the texture has not",
            with_colour_part(TexturePart {
                texture: scene.colour,
                mip_level: 1,
                layer: 0,
            }),
        ),
        ("a layer of a texture without layers", with_colour_part(part_of(scene.colour, 1))),
        (
            "a layer beyond the last",
            with_colour_part(part_of(scene.layered_colour, LAYER_COUNT)),
        ),
        (
            "more layers than the textures have",
            with_array_length(scene.layered_colour, scene.layered_depth_and_stencil, LAYER_COUNT + 1),
        ),
        (
            "layered targets without layers",
            with_array_length(scene.colour, scene.depth_and_stencil, 1),
        ),
        (
            "a texture that is no render target",
            with_colour_part(first_part_of(not_a_render_target)),
        ),
        ("targets of different sample counts", with_colour_part(first_part_of(multisampled))),
    ];
    for (what, targets) in refusals {
        assert_targets_refused(scene, &targets, DOES_NOT_FIT, what);
    }
}

fn commands_the_host_cannot_encode_never_reach_the_gpu(scene: &Scene) {
    let refused_command = |command: PassCommand, status_name: &str, what: &str| {
        let mut recorder = PassListRecorder::new(&scene.cleared_targets());
        recorder.record(command);
        assert_refused(scene, &recorder.finish(), status_name, what);
    };
    refused_command(
        PassCommand::SetPipeline(PipelineHandle(1000)),
        "GRAPHICS_LAYER_LIST_UNKNOWN_PIPELINE",
        "no such pipeline",
    );
    refused_command(
        fixed_state(Some(DepthStencilStateHandle(std::num::NonZeroU64::new(1000).unwrap()))),
        "GRAPHICS_LAYER_LIST_UNKNOWN_DEPTH_STENCIL_STATE",
        "no such depth-stencil state",
    );
    let one_pixel_too_wide = Area {
        x: SIDE / 2,
        y: 0,
        width: SIDE / 2 + 1,
        height: SIDE,
    };
    refused_command(
        PassCommand::SetScissor(one_pixel_too_wide.scissor()),
        "GRAPHICS_LAYER_LIST_SCISSOR_OUTSIDE_THE_TARGETS",
        "a scissor beyond the right edge",
    );
    refused_command(
        PassCommand::SetVertexBuffer {
            binding: VERTEX_TABLE_BUFFER_BINDING_COUNT,
            address: Address::known(scene.narrow_vertices.gpu_address),
            stride: NARROW_STRIDE,
        },
        "GRAPHICS_LAYER_LIST_VERTEX_BUFFER_BEYOND_THE_TABLE",
        "a vertex buffer at a binding the table has not",
    );
    refused_command(
        strip(FIRST_VERTEX_OF_THE_WHOLE),
        "GRAPHICS_LAYER_LIST_DRAW_WITHOUT_PIPELINE",
        "a draw before any pipeline",
    );

    let mut with_a_compute_command = PassListRecorder::new(&scene.cleared_targets());
    with_a_compute_command.record_render(Command::Dispatch {
        threadgroup_counts: [1, 1, 1],
        threads_per_threadgroup: [1, 1, 1],
    });
    assert_refused(
        scene,
        &with_a_compute_command.finish(),
        "GRAPHICS_LAYER_LIST_COMMAND_OF_ANOTHER_ENCODER",
        "a command of a compute list",
    );
    let mut without_targets = ListRecorder::new();
    without_targets.record(Command::DrawMeshThreadgroups {
        threadgroup_counts: [1, 1, 1],
        threads_per_object_threadgroup: [1, 1, 1],
        threads_per_mesh_threadgroup: [1, 1, 1],
    });
    assert_refused(
        scene,
        &without_targets.finish(),
        "GRAPHICS_LAYER_LIST_NO_TARGETS_FIRST",
        "a list that is no pass",
    );
}

/// A good pass with one mistake at its end: neither its clear nor its draw may happen.
fn a_pass_with_one_mistake_at_its_end_leaves_its_targets_alone(scene: &Scene) {
    run(
        &scene.host,
        &PassListRecorder::new(&scene.targets(AtStart::Cleared(as_doubles(YELLOW)), AtStart::Cleared(1.0), AtStart::Cleared(0))).finish(),
    )
    .assert_ran_to_the_end();
    let mut recorder = PassListRecorder::new(&scene.cleared_targets());
    recorder.record(PassCommand::SetPipeline(scene.plain_pipeline));
    recorder.record(scene.narrow_vertex_buffer());
    record_paint(&mut recorder, RenderStage::Vertex, &Paint::plain(RED));
    recorder.record(strip(FIRST_VERTEX_OF_THE_WHOLE));
    recorder.record(PassCommand::SetPipeline(PipelineHandle(1000)));
    assert_refused(
        scene,
        &recorder.finish(),
        "GRAPHICS_LAYER_LIST_UNKNOWN_PIPELINE",
        "a mistake after a good draw",
    );
    assert_picture(
        &scene.host,
        scene.colour,
        0,
        &Picture::of_one_colour(YELLOW),
        "after a refused pass",
    );
}

/// One test, so that the cases run one after the other on one host.
#[test]
fn recorded_passes_run_on_the_gpu_as_recorded() {
    let mut scene = Scene::new();
    targets_the_host_cannot_make_a_pass_of_never_reach_the_gpu(&scene);
    commands_the_host_cannot_encode_never_reach_the_gpu(&scene);
    a_pass_draws_what_was_recorded(&scene);
    a_second_pass_keeps_what_the_first_stored(&scene);
    mesh_threadgroups_draw_by_given_counts_and_from_a_record(&scene);
    layered_targets_take_what_the_shader_sends_to_each_layer(&scene);
    a_pass_of_targets_alone_clears_them(&scene);
    raster_cases::a_face_is_culled_by_the_cull_mode_and_the_winding(&scene);
    raster_cases::depth_beyond_the_farthest_is_clipped_or_clamped(&scene);
    raster_cases::a_depth_bias_decides_between_equal_depths(&scene);
    raster_cases::indices_of_32_bits_and_a_line_are_drawn(&scene);
    target_cases::one_draw_writes_into_two_colour_targets(&scene);
    target_cases::a_draw_into_multisampled_targets_covers_samples(&scene);
    target_cases::a_list_tells_its_targets_without_being_encoded(&scene);
    target_texture_cases::a_texture_of_every_format_is_made_as_described(&scene.host);
    target_texture_cases::a_texture_programs_write_is_made_in_every_format_held_writable(&scene.host);
    target_texture_cases::a_texture_of_samples_is_made_as_described(&scene.host);
    target_texture_cases::a_description_the_maker_does_not_make_whole_makes_nothing(&scene.host);
    texture_cases::a_fragment_stage_reads_the_texture_set_at_a_binding(&scene);
    texture_cases::a_texture_no_stage_can_read_where_it_is_set_never_reaches_the_gpu(&scene);
    present_cases::the_picture_keeps_its_shape_in_the_middle_of_the_drawable();
    present_cases::a_present_list_draws_the_picture_into_the_drawable(&scene);
    present_cases::a_frame_with_a_refused_list_is_not_shown_and_ends_at_once(&scene);
    present_cases::a_frame_is_committed_and_presented_and_its_end_told_once(&scene);
    order_cases::a_barrier_lets_a_vertex_stage_read_what_an_earlier_one_wrote(&mut scene);
    order_cases::a_draw_under_a_scissor_without_area_runs_its_vertex_stage_and_draws_no_pixel(&mut scene);
    order_cases::a_draw_reads_the_record_a_compute_list_before_the_pass_wrote(&mut scene);
    order_cases::the_object_and_the_mesh_stage_read_the_places_of_a_geometry_pipeline(&scene);
    order_cases::the_host_is_called_for_the_order_of_a_pass_that_is_encoded(&scene);
    depth_bounds_cases::depth_bounds_keep_the_pixels_whose_held_depth_is_inside(&scene);
    depth_bounds_cases::a_list_with_depth_bounds_is_refused_where_the_gpu_has_no_test(&scene);
    no_target_cases::a_pass_without_targets_rasterises_its_area_once_a_pixel(&scene);
    sample_count_cases::a_pass_counts_the_samples_that_pass_between_two_of_its_commands(&scene);
    sample_count_cases::a_discarded_fragment_is_not_counted(&scene);
    sample_count_cases::a_pass_adds_to_its_places_and_leaves_the_others_alone(&scene);
    sample_count_cases::a_list_that_names_a_place_twice_is_refused(&scene);
    step_cases::a_step_before_the_pass_turns_a_draw_record_into_threadgroups(&scene);
    step_cases::the_object_stage_reads_the_numbers_of_the_draw_a_step_wrote(&scene);
    step_cases::a_draw_with_more_threadgroups_than_allowed_draws_nothing_and_is_counted(&scene);
    step_cases::a_list_with_a_step_is_refused_by_a_host_without_steps(&scene);
    step_cases::a_long_list_of_draws_by_steps_is_checked_in_one_walk(&scene);
    step_cases::a_mesh_draw_reads_the_bounded_copy_of_its_record(&scene);
    step_cases::primitives_read_the_bounded_copy_of_their_record(&scene);
    rectangle_cases::an_object_stage_fetches_the_corners_of_rectangles_from_the_buffers_it_is_told_of(&scene);
    rectangle_cases::a_record_of_indices_of_corners_is_held_against_the_index_list_by_its_step(&scene);
    copy_cases::copies_that_cannot_be_made_never_reach_the_gpu(&scene);
    copy_cases::a_box_between_two_formats_moves_its_bytes(&scene);
    copy_cases::a_box_between_formats_that_do_not_share_their_bytes_never_reaches_the_gpu(&scene);
    copy_cases::copies_between_textures_move_the_texels_asked(&scene);
    buffer_copy_cases::copies_with_buffers_move_the_bytes_asked(&scene);
    buffer_copy_cases::copies_with_buffers_that_cannot_be_made_never_reach_the_gpu(&scene);
    depth_plane_cases::a_plane_of_a_depth_texture_goes_through_bytes_and_comes_back(&scene);
    depth_plane_cases::a_pass_tests_against_the_depth_a_compute_list_wrote_through_bytes(&scene);
    depth_plane_cases::a_compute_list_reads_through_bytes_the_depth_a_pass_before_it_drew(&scene);
    depth_read_cases::a_program_declared_for_numbers_reads_a_plane_of_a_depth_texture(&scene);
    depth_read_cases::a_program_declared_for_numbers_reads_what_a_pass_drew_into_a_depth_texture(&scene);
    late_cases::a_draw_whose_index_buffer_has_no_address_is_left_out(&scene);
    late_cases::draws_wait_for_a_vertex_buffer_and_a_record_with_an_address(&scene);
    a_pass_with_one_mistake_at_its_end_leaves_its_targets_alone(&scene);
}
