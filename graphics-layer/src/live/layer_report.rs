//! The report of the layer: what every part has counted, written to the report file again
//! every few seconds from a thread of its own, behind the fixed lines of the start.
use std::fmt::Write as _;
use std::time::Duration;

const REPORT_INTERVAL: Duration = Duration::from_secs(5);

/// What every part of the layer has counted so far, but for the frame book, which asks this
/// for the rows that changed in a frame.
pub(super) fn counted_by_the_layer() -> Vec<crate::report::StageReport> {
    let stages = super::dispatch_functions::dispatch_reports()
        .into_iter()
        .chain(super::render_pass::reports());
    let stages = stages
        .chain(super::streamed_texture_calls::report())
        .chain(super::occlusion_counts::report())
        .chain(super::streamed_textures_of_the_layer::report())
        .chain(super::written_depth_planes::report())
        .chain(super::locks_for_the_cpu::report())
        .chain(super::textures_of_the_game::TEXTURES.report())
        .chain(super::upscaling::report())
        .chain(super::records_bounded_on_the_gpu::report())
        .chain(crate::platform::start::started().map(|started| started.queues.surroundings().presenting.report()))
        .chain(crate::platform::device_methods::report_of_the_frame_events())
        .chain(super::memory_of_the_game::report())
        .chain(super::copies_between_addresses::report())
        .chain(super::samplers_of_the_layer::report())
        .chain(super::heap_of_views::report())
        .chain(crate::rays::live::report())
        .chain(super::ray_inputs_of_the_book::report());
    let stages = stages
        .chain(super::records_after_writes::report())
        .chain(super::target_textures_of_the_layer::report())
        .chain([super::views_of_target_textures::report()])
        .chain(super::making_clears::report())
        .chain(super::copy_function::report())
        .chain([super::rows_read_back::report(), super::textures_the_cpu_reads::report()])
        .chain(super::video_planes_written::report());
    stages.collect()
}

fn write_stage(text: &mut String, stage: &crate::report::StageReport) {
    let _ = write!(text, "watched {}:", stage.name);
    for (count_name, count) in &stage.counts {
        let _ = write!(text, " {count_name} {count},");
    }
    let _ = writeln!(text);
    if let Some(first_difference) = &stage.first_difference {
        let _ = writeln!(text, "first difference {}: {first_difference}", stage.name);
    }
}

/// Writes the report to `report_path` again and again, for as long as the process lives:
/// `header`, then a line for every part that has counted something, and the state of the queues. The scripts of the runs
/// read the two words the lines begin with.
pub(super) fn report_forever(report_path: String, header: String) -> ! {
    loop {
        let mut text = header.clone();
        let stages = counted_by_the_layer().into_iter().chain(crate::frame_book::report());
        for stage in stages {
            write_stage(&mut text, &stage);
        }
        // What the queues stand at is one more part, and a line of words for what it waits for.
        if let Some(stand) = super::queues_of_the_layer::stand_now() {
            write_stage(&mut text, &super::queues_of_the_layer::report_of(&stand));
            let _ = writeln!(text, "state {}: {}", super::queues_of_the_layer::NAME, stand.text());
        }
        let _ = std::fs::write(&report_path, text);
        std::thread::sleep(REPORT_INTERVAL);
    }
}
