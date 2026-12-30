//! `samples.txt`: where every thread of the game stands, looked at again and again for some
//! seconds, asked for by a file `samples.wanted` in the same folder that holds the seconds (30
//! where it holds none). For reading which functions of the game a frame's time goes to: a tool,
//! and nothing runs before it is asked for.
//!
//! `dips.txt`: the same looks, but kept only round the moments no frame was shown for
//! `DIP` or longer, asked for by a file `dips.wanted` that holds the minutes to watch (10 where it
//! holds none). For play: what the threads did in the frames that stood, without a file of hours.
use super::the_stop;
use super::what_happened::THREAD_OF_THE_WINDOW;
use graphics_layer::live::threads_of_the_game;
use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

const BETWEEN_ASKS: Duration = Duration::from_millis(500);
const BETWEEN_LOOKS: Duration = Duration::from_millis(3);
const SECONDS_UNLESS_SAID: u64 = 30;
/// An end to the file whatever the request says.
const MOST_SECONDS: u64 = 120;

fn look(file: &mut impl Write, since: Instant) -> std::io::Result<()> {
    writeln!(file, "@ {} {}", since.elapsed().as_micros(), graphics_layer::frame_book::frames_shown())?;
    let first = (THREAD_OF_THE_WINDOW.load(Ordering::Relaxed), "the first".to_string());
    for (number, name) in std::iter::once(first).chain(threads_of_the_game::known()) {
        if let Some(stack) = the_stop::short_stack(number) {
            write!(file, "{name} {number:04x}{stack}")?;
        }
    }
    Ok(())
}

fn sample(folder: &Path, seconds: u64) -> std::io::Result<()> {
    let mut file = BufWriter::new(File::create(folder.join("samples.txt"))?);
    let (since, mut looks) = (Instant::now(), 0_u64);
    while since.elapsed() < Duration::from_secs(seconds) {
        look(&mut file, since)?;
        looks += 1;
        std::thread::sleep(BETWEEN_LOOKS);
    }
    writeln!(file, "= {looks} looks in {} ms", since.elapsed().as_millis())?;
    file.flush()
}

/// No frame shown for this long is a dip: about three frames of 25 a second with made ones between.
const DIP: Duration = Duration::from_millis(60);
const BETWEEN_LOOKS_FOR_DIPS: Duration = Duration::from_millis(5);
/// A frame that stands longer is a load or a pause, not a dip: no more looks at it.
const LONGEST_DIP_LOOKED_AT: Duration = Duration::from_millis(1500);
const MINUTES_UNLESS_SAID: u64 = 10;
const MOST_MINUTES: u64 = 90;
const MOST_DIPS: u64 = 400;
const MOST_BYTES_OF_DIPS: u64 = 64 << 20;

/// Frames shown before the world stands (the water patch waits for the same number).
const FRAMES_OF_LOADING: u64 = 3000;

fn dips(folder: &Path, minutes: u64) -> std::io::Result<()> {
    // Not while the game loads: every look stops all threads, and run rays-1 faulted at frame 1760 with looks
    // every 5 ms from frame 0 (no frames come then anyway). Gives up after ten minutes without the game's world.
    let asked = Instant::now();
    while graphics_layer::frame_book::frames_shown() < FRAMES_OF_LOADING {
        if asked.elapsed() > Duration::from_secs(600) {
            return Ok(());
        }
        std::thread::sleep(BETWEEN_ASKS);
    }
    let mut file = BufWriter::new(File::create(folder.join("dips.txt"))?);
    let since = Instant::now();
    let (mut shown, mut shown_at) = (graphics_layer::frame_book::frames_shown(), Instant::now());
    let (mut count, mut bytes, mut in_a_dip) = (0_u64, 0_u64, false);
    // Looks are taken only while a frame stands: with looks all the time (every 5 ms, to keep what came before a
    // dip) the game faulted twice in two runs (rays-1, dips-1), and each look stops every thread of the game.
    while since.elapsed() < Duration::from_secs(60 * minutes) && count < MOST_DIPS && bytes < MOST_BYTES_OF_DIPS {
        let now = graphics_layer::frame_book::frames_shown();
        if now != shown {
            if in_a_dip {
                writeln!(file, "# its frame came after {} ms", shown_at.elapsed().as_millis())?;
                file.flush()?;
                in_a_dip = false;
            }
            (shown, shown_at) = (now, Instant::now());
        } else if shown_at.elapsed() >= DIP && shown_at.elapsed() < LONGEST_DIP_LOOKED_AT {
            if !in_a_dip {
                count += 1;
                in_a_dip = true;
                writeln!(file, "# dip {count}: no frame for {} ms at frame {shown}", shown_at.elapsed().as_millis())?;
            }
            let mut a_look = Vec::with_capacity(4096);
            look(&mut a_look, since)?;
            bytes += a_look.len() as u64;
            file.write_all(&a_look)?;
        }
        std::thread::sleep(BETWEEN_LOOKS_FOR_DIPS);
    }
    writeln!(file, "= {count} dips in {} s", since.elapsed().as_secs())?;
    file.flush()
}

pub fn watch(folder: &Path) {
    let folder = folder.to_path_buf();
    // One thread for both requests: a second one that wakes twice a second was one more thing to run into the
    // game's end (run interp-5 faulted at its close).
    std::thread::spawn(move || {
        let (wanted, dips_wanted) = (folder.join("samples.wanted"), folder.join("dips.wanted"));
        loop {
            std::thread::sleep(BETWEEN_ASKS);
            if let Ok(said) = std::fs::read_to_string(&wanted) {
                let _ = std::fs::remove_file(&wanted);
                let seconds = said.trim().parse().unwrap_or(SECONDS_UNLESS_SAID).min(MOST_SECONDS);
                if let Err(why) = sample(&folder, seconds) {
                    eprintln!("host: the samples are not written down: {why}");
                }
            }
            if let Ok(said) = std::fs::read_to_string(&dips_wanted) {
                let _ = std::fs::remove_file(&dips_wanted);
                let minutes = said.trim().parse().unwrap_or(MINUTES_UNLESS_SAID).min(MOST_MINUTES);
                if let Err(why) = dips(&folder, minutes) {
                    eprintln!("host: the dips are not written down: {why}");
                }
            }
        }
    });
}
