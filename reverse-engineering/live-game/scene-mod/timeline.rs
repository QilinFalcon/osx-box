//! What the main and the render thread of the game do, frame by frame, to `timeline.csv`:
//! `time,what,value` in ticks of the performance counter (100 ns), which the layer's stall log is timed with too.
//! Only reads what the engine keeps itself: when the main thread began and ended its wait for the render thread
//! (0x1423CF6A0), the flag the render thread turns when a frame's passes are done (0x1423CF3E0), and
//! the count of its recording threads at work (0x1443C38A0).
use std::io::Write;
use std::time::{Duration, Instant};

const MAIN_WAITS_FROM: usize = 0xa210d98;
const MAIN_WAITS_TO: usize = 0xa210da0;
const FRAME_RENDERED: usize = 0xa210d14;
const RECORDERS_AT_WORK: usize = 0x9c3d7dc;
const PASSES_GIVEN_OUT: usize = 0x9c3d7d8;

#[link(name = "kernel32")]
unsafe extern "system" { fn QueryPerformanceCounter(ticks: *mut i64) -> i32; }

fn now() -> i64 { let mut ticks = 0; unsafe { QueryPerformanceCounter(&mut ticks) }; ticks }

pub fn write(path: String) {
    let Ok(file) = std::fs::File::create(path) else { return };
    let mut file = std::io::BufWriter::new(file);
    let places = [("waits", MAIN_WAITS_FROM, true), ("goes", MAIN_WAITS_TO, true), ("rendered", FRAME_RENDERED, false), ("recorders", RECORDERS_AT_WORK, false), ("passes", PASSES_GIVEN_OUT, false)];
    let mut last = [0_i64; 5];
    let mut flushed = Instant::now();
    loop {
        std::thread::sleep(Duration::from_micros(200));
        for ((name, at, is_time), last) in places.iter().zip(&mut last) {
            let value = if *is_time { crate::get::<i64>(*at) } else { i64::from(crate::get::<i32>(*at)) };
            if value != *last {
                *last = value;
                let _ = writeln!(file, "{},{name},{value}", if *is_time { value } else { now() });
            }
        }
        if flushed.elapsed() > Duration::from_secs(1) { let _ = file.flush(); flushed = Instant::now(); }
    }
}
