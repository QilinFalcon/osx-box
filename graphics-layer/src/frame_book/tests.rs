use super::described::{Kind, piece_of};
use super::*;
use graphics_layer_metal::list::{BufferBytes, BufferHandle, Command, ListRecorder, PipelineHandle};
use graphics_layer_metal::native_library::TimesOfACommit;
use graphics_layer_metal::pass_list::PassListRecorder;
use graphics_layer_metal::render_pass::{AtEnd, AtStart, ColourTarget, PassCommand, PassTargets, PrimitiveType, TextureHandle, TexturePart};

const SAYS: TheLayerSays = TheLayerSays {
    target: |texture| (texture.0 == 0x70).then(|| "1920 x 1080".to_string()),
    ..TheLayerSays::NOTHING
};

fn a_pass() -> Work {
    let part = TexturePart {
        texture: TextureHandle(0x70),
        mip_level: 0,
        layer: 0,
    };
    let targets = PassTargets {
        colours: vec![Some(ColourTarget {
            part,
            at_start: AtStart::Cleared([0.0; 4]),
            at_end: AtEnd::Stored,
        })],
        depth: None,
        array_length: 0,
    };
    let mut pass = PassListRecorder::new(&targets);
    pass.record(PassCommand::SetPipeline(PipelineHandle(0x11)));
    let draw = |primitive, vertex_count, instance_count| PassCommand::Draw {
        primitive,
        first_vertex: 0,
        vertex_count,
        instance_count,
        first_instance: 0,
    };
    pass.record(draw(PrimitiveType::Triangle, 6, 10));
    pass.record(PassCommand::SetPipeline(PipelineHandle(0x11)));
    pass.record(draw(PrimitiveType::TriangleStrip, 4, 1));
    Work::Pass(pass.finish().from_the_place(0x1234))
}

fn a_compute_piece() -> Work {
    let mut list = ListRecorder::new();
    list.record(Command::SetComputePipeline(PipelineHandle(0x22)));
    list.record(Command::Dispatch {
        threadgroup_counts: [4, 2, 1],
        threads_per_threadgroup: [8, 8, 1],
    });
    let bytes = |buffer| BufferBytes {
        buffer: BufferHandle(buffer),
        first_byte: 0,
    };
    list.record(Command::CopyBuffer {
        source: bytes(1),
        target: bytes(2),
        byte_count: 4096,
    });
    Work::Compute(list.finish())
}

#[test]
fn a_pass_is_described_from_its_own_list() {
    let piece = piece_of(&a_pass(), true);
    assert_eq!(piece.kind, Kind::Pass);
    assert!(!piece.not_read);
    assert_eq!(piece.targets.len(), 1);
    assert_eq!((piece.targets[0].at_start, piece.targets[0].at_end), ("cleared", "stored"));
    assert_eq!(piece.counts.targets_cleared, 1);
    assert_eq!(piece.counts.draws, 2);
    assert_eq!(piece.counts.instances, 11);
    assert_eq!(piece.counts.vertices, 64);
    assert_eq!(piece.counts.triangles, 2 * 10 + 2, "a list of triangles and a strip");
    assert_eq!(piece.counts.pipelines_set, 2);
    assert_eq!(piece.pipelines, [0x11], "a pipeline set twice is one pipeline");
    assert_eq!(piece.works_of_the_pipelines, [2]);
    assert_eq!(piece.place, 0x1234);
    let not_whole = piece_of(&a_pass(), false);
    assert_eq!(
        not_whole.counts, piece.counts,
        "the counts are the recorder's, with or without the list read back"
    );
    assert!(not_whole.targets.is_empty() && not_whole.pipelines.is_empty());
}

#[test]
fn a_compute_piece_counts_its_dispatches_and_copies() {
    let piece = piece_of(&a_compute_piece(), true);
    assert_eq!(piece.kind, Kind::Compute);
    assert_eq!((piece.counts.dispatches, piece.counts.threadgroups), (1, 8));
    assert_eq!((piece.counts.buffer_copies, piece.counts.bytes_copied_between_buffers), (1, 4096));
}

#[test]
fn what_is_committed_between_two_frames_is_the_later_frames() {
    let mut book = Book::default();
    book.committed(&[a_pass(), a_compute_piece()]);
    assert_eq!(book.a_frame_was_shown(false, &SAYS), None);
    book.committed(&[a_pass()]);
    book.a_frame_was_shown(false, &SAYS);
    assert_eq!((book.last_frame.render_passes, book.last_frame.compute_pieces), (1, 0));
    assert_eq!(book.last_frame.counts.draws, 2);
    assert_eq!(
        (book.run.render_passes, book.run.counts.draws, book.run.counts.dispatches),
        (2, 4, 1)
    );
    assert_eq!(book.frames_shown, 2);
}

#[test]
fn a_whole_frame_is_written_only_when_asked_and_begins_at_a_frames_start() {
    let mut book = Book::default();
    book.committed(&[a_pass()]);
    assert_eq!(
        book.a_frame_was_shown(true, &SAYS),
        None,
        "the frame that ended was not asked for from its start"
    );
    book.committed(&[a_pass(), a_compute_piece()]);
    let text = book.a_frame_was_shown(false, &SAYS).expect("the frame asked for");
    assert!(text.starts_with("frame 2: 2 pieces of work"), "{text}");
    assert!(text.contains("render pass from 0x1234:"), "{text}");
    assert!(
        text.contains("colour 0: texture 0x70 (1920 x 1080) level 0 layer 0, cleared at the start, stored at the end"),
        "{text}"
    );
    assert!(
        text.contains("draws 2, vertices 64, instances 11, triangles 22, pipelines set 2"),
        "{text}"
    );
    assert!(
        text.contains("dispatches 1, threadgroups 8, buffer copies 1, bytes copied between buffers 4096"),
        "{text}"
    );
    assert!(text.contains("the frame: 1 render passes, 1 compute pieces, 0 upscales"), "{text}");
    book.committed(&[a_pass()]);
    assert_eq!(book.a_frame_was_shown(false, &SAYS), None);
}

#[test]
fn the_report_says_the_last_frame_and_the_run_and_what_the_book_cost() {
    let mut book = Book::default();
    book.committed(&[a_pass()]);
    book.a_frame_was_shown(false, &SAYS);
    let report = book.report();
    let count = |name: &str| report.counts.iter().find(|(counted, _)| *counted == name).map(|(_, count)| *count);
    assert_eq!(count("frames shown"), Some(1));
    assert_eq!(count("the frame shown last: draws"), Some(2));
    assert_eq!(count("the run: triangles"), Some(22));
    assert_eq!(count("the run: dispatches"), None, "a count of nothing has no row");
    assert!(count("microseconds the book took, all frames").is_some());
}

#[test]
fn a_whole_frame_ends_with_the_rows_that_grew_in_it_the_refusals_first() {
    let counted = |drawn, refused| {
        vec![StageReport {
            name: "render_passes".to_string(),
            counts: vec![
                ("draws recorded", drawn),
                ("DRAW REFUSED: no pipeline", refused),
                ("never changes", 7),
            ],
            first_difference: None,
        }]
    };
    let text = written::text_of_what_was_counted(&counted(10, 1), &counted(25, 3));
    let refused = text.find("       2  render_passes: DRAW REFUSED: no pipeline").expect(&text);
    let drawn = text.find("      15  render_passes: draws recorded").expect(&text);
    assert!(refused < drawn, "{text}");
    assert!(!text.contains("never changes"), "{text}");
    assert!(written::text_of_what_was_counted(&counted(1, 1), &counted(1, 1)).contains("nothing"));
}

#[test]
fn a_timed_frame_waits_for_the_gpu_and_says_each_piece_and_the_busy_time() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static HAS_RUN: AtomicBool = AtomicBool::new(false);
    let says = TheLayerSays {
        times: |commit, _| match (commit, HAS_RUN.load(Ordering::Relaxed)) {
            (_, false) => TimesOfACommit::NotRunYet,
            // Two pieces that overlap: 0 to 2 ms and 1 to 4 ms.
            (9, true) => TimesOfACommit::Given {
                ticks: vec![5_000, 7_000, 6_000, 9_000],
                ticks_a_second: 1_000_000,
            },
            _ => TimesOfACommit::None,
        },
        ..SAYS
    };
    let mut book = Book::default();
    book.a_frame_was_shown(true, &says);
    assert_eq!(
        book.committed(&[a_pass(), a_compute_piece()]),
        Some(0),
        "a piece of a whole frame is timed"
    );
    book.was_committed_as(9, 0, 2);
    assert_eq!(book.a_frame_was_shown(true, &says), None, "the GPU has not run the commit");
    assert_eq!(book.committed(&[a_pass()]), None, "no second frame is begun while one waits");
    assert_eq!(book.a_frame_was_shown(true, &says), None);
    HAS_RUN.store(true, Ordering::Relaxed);
    let text = book.a_frame_was_shown(false, &says).expect("the times came");
    assert!(text.starts_with("frame 2:"), "{text}");
    assert!(text.contains("on the GPU from 0.000 ms to 2.000 ms (2.000 ms)"), "{text}");
    assert!(text.contains("on the GPU from 1.000 ms to 4.000 ms (3.000 ms)"), "{text}");
    assert!(text.contains("busy 4.000 ms"), "{text}");
}

#[test]
fn the_busy_time_counts_overlapping_intervals_once() {
    assert_eq!(written::busy_time(&[(1.0, 4.0), (0.0, 2.0), (10.0, 11.0), (10.5, 10.75)]), 5.0);
    assert_eq!(written::busy_time(&[]), 0.0);
}
