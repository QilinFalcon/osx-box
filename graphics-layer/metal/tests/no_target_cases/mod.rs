//! Cases of `gpu_pass` about a pass without targets (`PassListRecorder::without_targets`):
//! what its fragment stage writes to a buffer is all it leaves, so that is what is read.
use crate::pass_host::{Blending, DepthOfPipeline, Geometry, PipelineDescription, render_pipeline, run};
use crate::pass_scene::{Scene, fixed_state};
use graphics_layer_metal::arguments::{Argument, ArgumentLayout, ArgumentTableIndex, ArgumentValue};
use graphics_layer_metal::list::{Command, RenderStage};
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{AreaWithoutTargets, PassCommand, PrimitiveType, ScissorRectangle, Viewport};

/// One triangle that covers the whole viewport and more, and a fragment stage that adds, to
/// words of a buffer chosen by the draw's first instance, how many samples of its pixel are
/// covered and that it ran once. No loop.
const SHADER_SOURCE: &str = r#"
#include <metal_stdlib>
using namespace metal;
struct Covered { float4 position [[position]]; uint draw [[flat]]; };
vertex Covered beyond_every_side(uint number [[vertex_id]], uint draw [[instance_id]]) {
    float2 corners[3] = { float2(-1, -1), float2(3, -1), float2(-1, 3) };
    return Covered{ float4(corners[number], 0.5, 1), draw };
}
struct Sums { device atomic_uint *of_the_draws; };
fragment void add_the_covered_samples(Covered covered_by [[stage_in]], uint covered [[sample_mask]], constant Sums &sums [[buffer(2)]]) {
    uint draw = min(covered_by.draw, 1u);
    atomic_fetch_add_explicit(sums.of_the_draws + 2 * draw, popcount(covered), memory_order_relaxed);
    atomic_fetch_add_explicit(sums.of_the_draws + 2 * draw + 1, 1u, memory_order_relaxed);
}
"#;
/// `Sums` of the shader as root parameters.
const SUMS: [Argument; 1] = [Argument::Address];
/// For each of the two draws: the samples covered, and how often the fragment stage ran.
const SUM_WORD_COUNT: usize = 4;

const WIDTH: u32 = 16;
const HEIGHT: u32 = 8;
const UNDER_THE_SCISSOR: [u32; 2] = [4, 2];

/// What bounds the first draw beside the area of the pass.
#[derive(Clone, Copy, Debug)]
enum Around {
    /// A viewport twice the area in both directions and no scissor: the area alone cuts.
    ViewportTwiceTheArea,
    ViewportOfTheArea,
    /// The viewport twice the area, and a scissor of the whole area set before the first draw.
    ViewportTwiceTheAreaUnderAScissorOfTheArea,
}

/// The four sums of one pass without targets of `sample_count` samples: a triangle over the
/// whole viewport, then the same under a scissor of `UNDER_THE_SCISSOR`.
fn sums_of_a_pass(scene: &Scene, sum: &mut crate::gpu_host::SharedBuffer, sample_count: u32, around: Around) -> [u32; SUM_WORD_COUNT] {
    sum.numbers::<u32>().fill(0);
    let pipeline = render_pipeline(
        &scene.host,
        PipelineDescription {
            source: SHADER_SOURCE,
            geometry: Geometry::VerticesByTheirNumbers {
                function: "beyond_every_side",
            },
            fragment_function: "add_the_covered_samples",
            colour_target_count: 0,
            sample_count,
            blending: Blending::None,
            depth_target: DepthOfPipeline::None,
            first_colour_is_unsigned: false,
        },
    );
    let mut recorder = PassListRecorder::without_targets(AreaWithoutTargets {
        width: WIDTH,
        height: HEIGHT,
        sample_count,
    });
    recorder.record(PassCommand::SetPipeline(pipeline));
    recorder.record(fixed_state(None));
    let viewport_sides = match around {
        Around::ViewportOfTheArea => [WIDTH, HEIGHT],
        Around::ViewportTwiceTheArea | Around::ViewportTwiceTheAreaUnderAScissorOfTheArea => [2 * WIDTH, 2 * HEIGHT],
    };
    recorder.record(PassCommand::SetViewport(Viewport {
        origin: [0.0, 0.0],
        size: viewport_sides.map(f64::from),
        nearest_depth: 0.0,
        farthest_depth: 1.0,
    }));
    if matches!(around, Around::ViewportTwiceTheAreaUnderAScissorOfTheArea) {
        recorder.record(PassCommand::SetScissor(ScissorRectangle {
            origin: [0, 0],
            size: [WIDTH, HEIGHT],
        }));
    }
    let layout = ArgumentLayout::of(&SUMS).unwrap();
    let (piece, offset) = recorder.upload(layout.byte_count()).expect("room in the list's upload bytes");
    layout.write(&[ArgumentValue::Address(sum.gpu_address)], piece).unwrap();
    recorder.record_render(Command::SetStageArgumentToUpload {
        stage: RenderStage::Fragment,
        index: ArgumentTableIndex::ArgumentBuffer,
        offset,
    });
    let triangle_of_draw = |draw| PassCommand::Draw {
        primitive: PrimitiveType::Triangle,
        first_vertex: 0,
        vertex_count: 3,
        instance_count: 1,
        first_instance: draw,
    };
    recorder.record(triangle_of_draw(0));
    recorder.record(PassCommand::SetScissor(ScissorRectangle {
        origin: [0, 0],
        size: UNDER_THE_SCISSOR,
    }));
    recorder.record(triangle_of_draw(1));
    run(&scene.host, &recorder.finish()).assert_ran_to_the_end();
    sum.numbers::<u32>()[..SUM_WORD_COUNT].try_into().unwrap()
}

/// A pass without targets rasterises its area and nothing beyond it: the triangle covers
/// every pixel of the area once, whatever the viewport, and the second draw the pixels under
/// its scissor, and the fragment stage runs once for each. At one sample a pixel, the only
/// count the layer takes: at four Metal ran the stage for each sample (512 runs for the 128
/// pixels, 24 Dec), which a program that counts would count. Every form is run before any is
/// judged, so that one run says them all.
pub fn a_pass_without_targets_rasterises_its_area_once_a_pixel(scene: &Scene) {
    const SAMPLE_COUNT: u32 = 1;
    let mut sum = scene
        .host
        .buffer(SUM_WORD_COUNT * size_of::<u32>())
        .expect("room under the memory cap");
    let expected = [WIDTH * HEIGHT, UNDER_THE_SCISSOR[0] * UNDER_THE_SCISSOR[1]];
    let mut found = Vec::new();
    let mut wrong = false;
    for around in [
        Around::ViewportTwiceTheArea,
        Around::ViewportOfTheArea,
        Around::ViewportTwiceTheAreaUnderAScissorOfTheArea,
    ] {
        let [samples_first, ran_first, samples_second, ran_second] = sums_of_a_pass(scene, &mut sum, SAMPLE_COUNT, around);
        wrong |= [samples_first, samples_second] != expected || [ran_first, ran_second] != expected;
        found.push(format!(
            "{around:?}: samples {samples_first} and {samples_second}, the fragment stage ran {ran_first} and {ran_second} times"
        ));
    }
    assert!(
        !wrong,
        "passes of {WIDTH} by {HEIGHT} without targets, where {} and {} are expected of both:\n{}",
        expected[0],
        expected[1],
        found.join("\n")
    );
}
