//! Step 1 of the app: the game's data converted by `light-packs make` (`asset-converter`), with its
//! progress on the screen. It only reads the game's files, and what stands is not made again: stopped
//! here, it goes on at the next start. Never while the game runs, which adds to the same files.
use crate::app::game::PROGRAM;
use crate::app::places::Bundle;
use crate::app::screen::Screen;
use crate::app::state::Tile;
use crate::progress_window::Progress;
use std::io::{self, BufRead, BufReader, Read};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, TryRecvError};
use std::time::{Duration, Instant};

pub const STOP: Tile = Tile { action: "stop", label: "Pause" };

pub fn game_runs() -> bool {
    let found = Command::new("/usr/bin/pgrep").args(["-f", PROGRAM]).stdout(Stdio::null()).status();
    found.is_ok_and(|found| found.success())
}

fn time_left(seconds: f64) -> String {
    let minutes = (seconds / 60.0).ceil() as u64;
    match minutes {
        _ if seconds < 60.0 => "less than a minute left".to_owned(),
        minutes if minutes < 90 => format!("about {minutes} min left"),
        minutes => match (minutes / 60, minutes % 60 / 10 * 10) {
            (hours, 0) => format!("about {hours} h left"),
            (hours, minutes) => format!("about {hours} h {minutes} min left"),
        },
    }
}

/// `progress` counts megabytes of the game's files. `first` was done when this run began, `since` then:
/// only what came after it says how fast this Mac is.
pub fn in_words(progress: Progress, first: usize, since: Duration) -> String {
    let gigabytes = |megabytes: usize| megabytes as f64 / 1000.0;
    let left = match progress.done.saturating_sub(first) {
        0 => "working out how long it takes".to_owned(),
        made => time_left(since.as_secs_f64() * (progress.all - progress.done) as f64 / made as f64),
    };
    format!("{:.1} of {:.1} GB  ·  {left}", gigabytes(progress.done), gigabytes(progress.all))
}

pub enum End {
    Made,
    /// By the user.
    Stopped,
    /// With the converter's last words.
    Failed(String),
}

/// The shaders converted while the data is: `host-ahead` reads them from the game's own archive, so it waits for
/// nothing the data's converter makes, and the start finds them all there (2 of 7 minutes less, 2 Jan 2027).
pub struct ShadersBeside(Child);

impl ShadersBeside {
    /// Without it the start converts them, as before.
    fn begun(bundle: &Bundle, shader_converter: &Path, game: &Path, own: &Path) -> Option<Self> {
        std::fs::create_dir_all(own).ok()?;
        let mut ahead = Command::new(bundle.host().join("host-ahead"));
        ahead.env("HOST_CONVERTER_PROGRAM", bundle.host().join("host-converter")).env("WINMAC_MSC_LIB", shader_converter);
        ahead.arg("--game").arg(game).arg("--own").arg(own);
        ahead.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok().map(Self)
    }

    /// What it has made stays: the start converts the rest.
    fn stop(mut self) {
        drop(self.0.kill());
        drop(self.0.wait());
    }

    /// Until all of them are there: two converters at once would make the same ones twice.
    fn end(mut self) {
        drop(self.0.wait());
    }
}

/// Converts the data of the game in `game` into `into`, until it is made or the user stops it, and the shaders into
/// `own` beside it.
pub fn convert(screen: &Screen, bundle: &Bundle, game: &Path, into: &Path, shader_converter: &Path, own: &Path) -> io::Result<End> {
    std::fs::create_dir_all(into)?;
    let shaders = ShadersBeside::begun(bundle, shader_converter, game, own);
    let mut converter = Command::new(bundle.data_converter());
    converter.arg("make").arg(game).arg(into).arg(bundle.bcpack_tables());
    let mut converter = converter.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    let (lines, mut complaints) = (converter.stdout.take(), converter.stderr.take());
    let (sender, progress) = mpsc::channel();
    std::thread::spawn(move || {
        for line in lines.into_iter().flat_map(|lines| BufReader::new(lines).lines().map_while(Result::ok)) {
            // With the other end gone the user has stopped it.
            if Progress::of(&line).is_some_and(|progress| sender.send(progress).is_err()) {
                break;
            }
        }
    });
    let complaints = std::thread::spawn(move || {
        let mut said = String::new();
        if let Some(complaints) = &mut complaints {
            // What is no text is not said.
            drop(complaints.read_to_string(&mut said));
        }
        said
    });
    let began = Instant::now();
    let mut first = None;
    loop {
        if matches!(screen.heard().as_deref(), Some("stop" | "quit")) {
            // It may be stopped at any time: what is whole stays, the rest is made again.
            converter.kill()?;
            converter.wait()?;
            shaders.map(ShadersBeside::stop);
            return Ok(End::Stopped);
        }
        let mut last = None;
        let ended = loop {
            match progress.try_recv() {
                Ok(progress) => last = Some(progress),
                Err(TryRecvError::Empty) => break false,
                Err(TryRecvError::Disconnected) => break true,
            }
        };
        if let Some(progress) = last {
            let first = *first.get_or_insert(progress.done);
            screen.progress(progress, &in_words(progress, first, began.elapsed()));
        }
        if ended {
            break;
        }
    }
    let said = complaints.join().unwrap_or_default();
    let is_made = converter.wait()?.success();
    match (is_made, shaders) {
        (true, Some(shaders)) => shaders.end(),
        (false, Some(shaders)) => shaders.stop(),
        (_, None) => {}
    }
    match is_made {
        true => Ok(End::Made),
        false => Ok(End::Failed(said.lines().last().unwrap_or("the converter ended without a word").to_owned())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_time_left_follows_from_what_this_run_made() {
        let words = |done, first, seconds| in_words(Progress { done, all: 209_000 }, first, Duration::from_secs(seconds));
        assert_eq!(words(0, 0, 0), "0.0 of 209.0 GB  ·  working out how long it takes");
        assert_eq!(words(57_300, 57_300, 5), "57.3 of 209.0 GB  ·  working out how long it takes");
        // 6 GB in 100 s, with 149 GB to go: what was there at the start made nothing faster.
        assert_eq!(words(60_000, 54_000, 100), "60.0 of 209.0 GB  ·  about 42 min left");
        assert_eq!(words(1_000, 0, 60), "1.0 of 209.0 GB  ·  about 3 h 20 min left");
        assert_eq!(words(208_990, 100_000, 3_000), "209.0 of 209.0 GB  ·  less than a minute left");
    }

    #[test]
    fn a_time_left_is_said_in_minutes_then_in_hours() {
        let said = [59.0, 61.0, 89.0 * 60.0, 90.0 * 60.0, 125.0 * 60.0, 7200.0].map(time_left);
        assert_eq!(said, ["less than a minute left", "about 2 min left", "about 89 min left", "about 1 h 30 min left", "about 2 h left", "about 2 h left"]);
    }
}
