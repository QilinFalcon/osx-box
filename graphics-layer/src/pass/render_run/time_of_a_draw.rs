//! How long the recorder takes for a draw as most of the game's are: mesh threadgroups counted
//! in a record, two stages with arguments. Run by hand: `cargo test --release -- --ignored time_of`.
use super::tests::*;
use super::*;
use crate::pass::bound::{BoundArgument, BoundBuffer, CountsRecord, Parameter, PipelineObject};
use crate::pipelines::PipelineOfTheLayer;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug)]
struct KeepsItsPipelines(Vec<Arc<PipelineOfTheLayer>>);

impl PassHost for KeepsItsPipelines {
    fn pipeline_of_the_layer(&self, pipeline: PipelineObject) -> Option<Arc<PipelineOfTheLayer>> {
        self.0.get(pipeline.0).cloned()
    }
}

fn draws(host: &KeepsItsPipelines, count: u32) -> f64 {
    let buffer = BoundBuffer { address: 0x70_0000, byte_count: 1 << 20 };
    let mut state = state(MESH);
    state.index_buffer = None;
    state.vertex_buffers.clear();
    let mut best = f64::MAX;
    for _ in 0..12 {
        let mut run = RenderRun::begin(&colour_and_depth()).unwrap();
        let begun = Instant::now();
        for draw in 0..count {
            state.pipeline = PipelineObject((draw / 3 % 8) as usize);
            state.arguments = vec![(Parameter(9), BoundArgument::Constants(vec![draw / 2, 7]))];
            let beside = ReadBesideTheState {
                record_as_the_game_wrote_it: Some(RecordAsTheGameWroteIt { buffer, byte_offset: u64::from(draw % 1000) * 16 }),
                ..NO_LISTS
            };
            let asked = AskedDraw::MeshThreadgroupsInRecord(CountsRecord { buffer_object: 0x9000, byte_offset: 16 });
            assert_eq!(run.draw(host, &state, asked, &beside), Ok(Drawn::Recorded));
        }
        best = best.min(begun.elapsed().as_secs_f64() * 1e9 / f64::from(count));
        let finished = run.finish();
        std::hint::black_box((finished.list.words().len(), finished.list.upload_bytes().len()));
    }
    best
}

#[test]
#[ignore = "a measurement"]
fn time_of_a_draw_alone_and_beside_others() {
    let fake = FakeHost::default();
    let host = KeepsItsPipelines((0..8).map(|_| fake.pipeline_of_the_layer(MESH).unwrap()).collect());
    println!("alone {:.0} ns a draw", draws(&host, 2000));
    for threads in [2, 4, 6] {
        let slowest = std::thread::scope(|scope| {
            let all: Vec<_> = (0..threads).map(|_| scope.spawn(|| draws(&host, 2000))).collect();
            all.into_iter().map(|one| one.join().unwrap()).fold(0.0, f64::max)
        });
        println!("{threads} threads {slowest:.0} ns a draw");
    }
}
