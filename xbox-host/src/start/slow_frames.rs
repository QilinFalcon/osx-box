//! `slow_frames.txt`: where the game's threads stood while a frame was late, some looks at each
//! such frame. A frame that waits for a thread is seen only from inside while it waits.
use super::the_stop;
use super::what_happened::THREAD_OF_THE_WINDOW;
use crate::input::edge::has_begun;
use graphics_layer::live::threads_of_the_game;
use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const BETWEEN_LOOKS: Duration = Duration::from_millis(5);
/// About twice a frame of play.
const LATE: Duration = Duration::from_millis(100);
const BETWEEN_RECORDS: Duration = Duration::from_millis(100);
const MOST_RECORDS_OF_A_FRAME: usize = 6;
/// Enough to see what comes again, and an end to the file.
const MOST_RECORDS: usize = 600;

/// The threads the game made, and its first, which has the window.
fn threads() -> Vec<(u32, String)> {
    let first = (THREAD_OF_THE_WINDOW.load(Ordering::Relaxed), "the first".to_string());
    std::iter::once(first).chain(threads_of_the_game::known()).collect()
}

pub fn where_the_threads_stand() -> String {
    threads()
        .into_iter()
        .filter_map(|(number, name)| Some(format!("{name} {number:04x}\n{}", the_stop::short_stack(number)?)))
        .collect()
}

fn write(file: &mut File, frame: u64, late: Duration) {
    let text = where_the_threads_stand();
    let _ = writeln!(file, "== frame {frame}, {} ms after the one before\n{text}", late.as_millis());
}

pub fn watch(folder: &Path) -> std::io::Result<()> {
    let mut file = File::create(folder.join("slow_frames.txt"))?;
    std::thread::spawn(move || {
        let (mut frame, mut since, mut of_this_frame, mut records) = (0, Instant::now(), 0, 0);
        while records < MOST_RECORDS {
            std::thread::sleep(BETWEEN_LOOKS);
            let shown = graphics_layer::frame_book::frames_shown();
            if shown != frame {
                (frame, since, of_this_frame) = (shown, Instant::now(), 0);
            }
            let late = since.elapsed();
            if has_begun() && of_this_frame < MOST_RECORDS_OF_A_FRAME && late >= LATE + BETWEEN_RECORDS * of_this_frame as u32 {
                write(&mut file, frame, late);
                of_this_frame += 1;
                records += 1;
            }
        }
    });
    Ok(())
}
