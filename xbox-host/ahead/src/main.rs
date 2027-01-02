//! Converts the game's programs before the game asks for them, into the folder where the host
//! looks for them. What is there already is left, so it may be stopped and started again.
//!
//! Not covered: vertex programs that draw rectangles, since only the game's description of the
//! pipeline says which do and how their vertices lie; and Metal's own compilation of a pipeline.
mod packed_parts;
mod shader_database;

use host::files::game_file::GameFile;
use host::shader_conversion::converter::Target;
use host::shader_conversion::kept_parts::KeptParts;
use rayon::prelude::*;
use packed_parts::{PackedPart, parts};
use std::collections::{BTreeMap, HashSet};
use std::error::Error;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Instant;

const USAGE: &str = "host-ahead --game <folder> --own <folder> [--light-packs <folder>] [--threads <count>] [--only-count]
HOST_CONVERTER_PROGRAM names host-converter, WINMAC_MSC_LIB Apple's converter.";
const ARCHIVE: &str = "shaders.rpf";
/// The translator goes deep into large programs.
const STACK_BYTE_COUNT: usize = 16 << 20;

struct Asked {
    game: PathBuf,
    own: PathBuf,
    light_packs: Option<PathBuf>,
    /// 0: as many as there are cores.
    threads: usize,
    only_count: bool,
}

impl Asked {
    fn read() -> Result<Self, Box<dyn Error>> {
        use lexopt::prelude::*;
        let (mut game, mut own, mut light_packs, mut threads, mut only_count) = (None, None, None, 0, false);
        let mut words = lexopt::Parser::from_env();
        while let Some(word) = words.next()? {
            match word {
                Long("game") => game = Some(words.value()?.into()),
                Long("own") => own = Some(words.value()?.into()),
                Long("light-packs") => light_packs = Some(words.value()?.into()),
                Long("threads") => threads = words.value()?.parse()?,
                Long("only-count") => only_count = true,
                _ => return Err(word.unexpected().into()),
            }
        }
        let (Some(game), Some(own)) = (game, own) else { return Err(USAGE.into()) };
        Ok(Self { game, own, light_packs, threads, only_count })
    }
}

struct Work {
    target: Target,
    kept: KeptParts,
    only_count: bool,
    seen: Mutex<HashSet<[u8; 32]>>,
    done: AtomicUsize,
    refused: Mutex<BTreeMap<String, usize>>,
    begin: Instant,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    SeenBefore,
    KeptBefore,
    Converted,
    Missing,
    Refused,
}

impl Work {
    fn refuse(&self, why: impl ToString) -> Outcome {
        *self.refused.lock().unwrap_or_else(PoisonError::into_inner).entry(why.to_string()).or_default() += 1;
        Outcome::Refused
    }

    fn convert(&self, part: PackedPart<'_>) -> Outcome {
        let Some(part) = part.unpacked() else { return self.refuse("a program of the archive is damaged") };
        let key = part.key(self.target);
        if !self.seen.lock().unwrap_or_else(PoisonError::into_inner).insert(*key.as_bytes()) {
            return Outcome::SeenBefore;
        }
        if self.kept.get(key).is_some() {
            return Outcome::KeptBefore;
        }
        if self.only_count {
            return Outcome::Missing;
        }
        let converted = part.translated(self.target).map_err(Into::into).and_then(|stages| part.converted(stages, self.target));
        match converted {
            Ok(programs) => {
                self.kept.keep(key, &programs);
                Outcome::Converted
            }
            Err(why) => self.refuse(why),
        }
    }

    /// The same, and says how far the work is.
    fn run(&self, part: PackedPart<'_>, all: usize) -> Outcome {
        const BETWEEN_TWO_LINES: usize = 50;
        const SLOW_SECONDS: f32 = 2.0;
        let begin = Instant::now();
        let outcome = self.convert(part);
        let took = begin.elapsed().as_secs_f32();
        if took > SLOW_SECONDS {
            let kind = match part {
                PackedPart::Alone(_) => "alone",
                PackedPart::Pixel(..) => "pixel",
                PackedPart::Mesh(..) => "mesh",
            };
            println!("a slow part: {took:.1} s, {kind}, done at {:.0} s", self.begin.elapsed().as_secs_f32());
        }
        let done = self.done.fetch_add(1, Ordering::Relaxed) + 1;
        if done.is_multiple_of(BETWEEN_TWO_LINES) || done == all {
            println!("{done} of {all}");
        }
        outcome
    }
}

/// Files of the host's folder that no part of the archive has asked for.
fn files_of_others(folder: &Path, seen: &HashSet<[u8; 32]>) -> std::io::Result<usize> {
    let names: HashSet<String> = seen.iter().map(|key| key.iter().map(|byte| format!("{byte:02x}")).collect()).collect();
    let files = std::fs::read_dir(folder)?.filter_map(Result::ok);
    Ok(files.filter(|file| file.file_name().to_str().is_none_or(|name| !names.contains(name))).count())
}

fn main() -> Result<(), Box<dyn Error>> {
    let asked = Asked::read()?;
    let begin = Instant::now();
    let file = File::open(asked.game.join(ARCHIVE))?;
    let mut bytes = vec![0; file.metadata()?.len() as usize];
    // By its name in the game's folder: the light pack is found by it.
    GameFile::of(file, Path::new(ARCHIVE), asked.light_packs.as_deref())?.read(&mut bytes, 0)?;
    let parts: Vec<_> = shader_database::databases(&bytes)?.iter().flat_map(parts).collect();

    let folder = asked.own.join("programs");
    let work = Work {
        target: Target::of_this_mac().ok_or("there is no converter, or no GPU of Apple's")?,
        kept: KeptParts::open(&folder)?,
        only_count: asked.only_count,
        seen: Mutex::default(),
        done: AtomicUsize::new(0),
        refused: Mutex::default(),
        begin,
    };
    let threads = rayon::ThreadPoolBuilder::new().num_threads(asked.threads).stack_size(STACK_BYTE_COUNT).build()?;
    // One part a piece of work: the heavy parts lie together in the archive, and a longer piece of them is one
    // thread's alone while the others have nothing left (150 of 260 s, 2 Jan 2027).
    let outcomes: Vec<_> = threads.install(|| parts.par_iter().with_max_len(1).map(|part| work.run(*part, parts.len())).collect());

    let count = |wanted| outcomes.iter().filter(|outcome| **outcome == wanted).count();
    let seen = work.seen.into_inner().unwrap_or_else(PoisonError::into_inner);
    println!(
        "{} parts: {} were there, {} converted, {} missing, {} refused; {} files are of other parts; {} s",
        seen.len(),
        count(Outcome::KeptBefore),
        count(Outcome::Converted),
        count(Outcome::Missing),
        count(Outcome::Refused),
        files_of_others(&folder, &seen)?,
        begin.elapsed().as_secs(),
    );
    for (why, count) in work.refused.into_inner().unwrap_or_else(PoisonError::into_inner) {
        println!("{count:6}  {why}");
    }
    // What the translator made by itself and what it left to the converter, with HAYT_AIR_WHY=1.
    hayt_shader::emit::air::dump_why_summary();
    Ok(())
}
