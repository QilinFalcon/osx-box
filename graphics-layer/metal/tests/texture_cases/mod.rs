//! Cases of `gpu_pass` about a texture set at a texture binding of a stage's argument table.
use crate::header_values::header_value;
use crate::pass_host::{FRAGMENT_TABLE_TEXTURE_BINDING_COUNT, assert_picture, colour_target_no_shader_reads, run};
use crate::pass_scene::{FIRST_VERTEX_OF_THE_LEFT_HALF, FIRST_VERTEX_OF_THE_WHOLE, Paint, Scene, first_part_of, record_paint, strip};
use crate::picture::{Area, BLACK, BLUE, LEFT_HALF, Picture, RED, SIDE, TOP_HALF, WHITE, as_doubles};
use graphics_layer_metal::list::RenderStage;
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{AtEnd, AtStart, ColourTarget, PassCommand, PassTargets, TextureHandle};

fn one_colour_target_cleared(texture: TextureHandle, colour: [u8; 4]) -> PassTargets {
    PassTargets {
        colours: vec![Some(ColourTarget {
            part: first_part_of(texture),
            at_start: AtStart::Cleared(as_doubles(colour)),
            at_end: AtEnd::Stored,
        })],
        depth: None,
        array_length: 0,
    }
}

fn shown_at_the_fragment_stage(binding: u32, texture: TextureHandle) -> PassCommand {
    PassCommand::SetStageTexture {
        stage: RenderStage::Fragment,
        binding,
        texture,
    }
}

/// A first pass paints the left half of a texture red on black. A second pass, on another
/// texture cleared blue, shows the first texture under a scissor of the top half: the top half
/// of the second holds the top half of the first, and the bottom half keeps the clear.
pub fn a_fragment_stage_reads_the_texture_set_at_a_binding(scene: &Scene) {
    let mut painted = scene.pass_of_strips(&one_colour_target_cleared(scene.colour, BLACK), scene.colour_alone_pipeline, None);
    record_paint(&mut painted, RenderStage::Vertex, &Paint::plain(RED));
    painted.record(strip(FIRST_VERTEX_OF_THE_LEFT_HALF));
    run(&scene.host, &painted.finish()).assert_ran_to_the_end();

    let mut shown = scene.pass_of_strips(&one_colour_target_cleared(scene.second_colour, BLUE), scene.showing_pipeline, None);
    shown.record(PassCommand::SetScissor(TOP_HALF.scissor()));
    record_paint(&mut shown, RenderStage::Vertex, &Paint::plain(WHITE));
    shown.record(shown_at_the_fragment_stage(0, scene.colour));
    shown.record(strip(FIRST_VERTEX_OF_THE_WHOLE));
    run(&scene.host, &shown.finish()).assert_ran_to_the_end();

    let top_left_quarter = Area {
        height: SIDE / 2,
        ..LEFT_HALF
    };
    let expected = Picture::of_one_colour(BLUE).with(TOP_HALF, BLACK).with(top_left_quarter, RED);
    assert_picture(
        &scene.host,
        scene.second_colour,
        0,
        &expected,
        "a texture shown by the fragment stage",
    );
}

/// A texture at a binding the stage's table does not have, a texture no shader may read and a
/// texture the host does not know are refused with the whole list.
pub fn a_texture_no_stage_can_read_where_it_is_set_never_reaches_the_gpu(scene: &Scene) {
    let status = |name: &str| header_value(include_str!("../../native/metal4_encoder.h"), name) as u32;
    let refused = |command: PassCommand, status_name: &str, what: &str| {
        let mut recorder = PassListRecorder::new(&one_colour_target_cleared(scene.second_colour, BLUE));
        recorder.record(command);
        let run = run(&scene.host, &recorder.finish());
        assert_eq!((run.list_status, run.sent_to_the_gpu), (status(status_name), false), "{what}");
    };
    let cannot_be_read_there = "GRAPHICS_LAYER_LIST_TEXTURE_CANNOT_BE_READ_THERE";
    refused(
        shown_at_the_fragment_stage(FRAGMENT_TABLE_TEXTURE_BINDING_COUNT, scene.colour),
        cannot_be_read_there,
        "a binding beyond the table of the fragment stage",
    );
    refused(
        PassCommand::SetStageTexture {
            stage: RenderStage::Vertex,
            binding: 0,
            texture: scene.colour,
        },
        cannot_be_read_there,
        "a stage whose table has no texture bindings",
    );
    refused(
        shown_at_the_fragment_stage(0, colour_target_no_shader_reads(&scene.host)),
        cannot_be_read_there,
        "a texture no shader may read",
    );
    refused(
        shown_at_the_fragment_stage(0, TextureHandle(1000)),
        "GRAPHICS_LAYER_LIST_UNKNOWN_TEXTURE",
        "no such texture",
    );
}
