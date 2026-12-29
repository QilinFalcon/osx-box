//! `samples.txt`: where every thread of the game stands, looked at again and again for some
//! seconds, asked for by a file `samples.wanted` in the same folder that holds the seconds (30
//! where it holds none). For reading which functions of the game a frame's time goes to: a tool,
//! and nothing runs before it is asked for.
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

pub fn watch(folder: &Path) {
    let folder = folder.to_path_buf();
    std::thread::spawn(move || {
        let wanted = folder.join("samples.wanted");
        loop {
            std::thread::sleep(BETWEEN_ASKS);
            let Ok(said) = std::fs::read_to_string(&wanted) else { continue };
            let _ = std::fs::remove_file(&wanted);
            let seconds = said.trim().parse().unwrap_or(SECONDS_UNLESS_SAID).min(MOST_SECONDS);
            if let Err(why) = sample(&folder, seconds) {
                eprintln!("host: the samples are not written down: {why}");
            }
        }
    });
}
