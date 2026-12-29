//! compute_directly <shaders.rpf> <folder of the light packs> <names> <out> [folder...]: translates the compute
//! programs named in the file `names`, one a line, as the host does (`<out>/checked`), without the check
//! that a program stays in its buffers (`<out>/unchecked`) and with the console's own multiplication
//! where the host takes a faster one (`<out>/strict`), and by Apple's converter from the same
//! translation (`<out>/converted`). How the arguments of a program lie is beside it.
//! Only the folders named, or all of them.
//!
//! With `named` as the one folder it only says which program of the names (all, for an empty
//! file) has which finished code: a frame book names a program by that.
//!
//! With the feature `hayt-shader/diagnostics`, `HAYT_SHADER_LOOP_LIMIT` keeps every loop short, so
//! that programs can be run with made-up numbers.
#[allow(dead_code)]
#[path = "../src/shader_database.rs"]
mod shader_database;

use hayt_shader::emit::Options;
use host::files::game_file::GameFile;
use host::shader_conversion::converter::{self, Asked, Target};
use host::shader_conversion::{made_directly, part::Part, profile, stage};
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::File;
use std::path::{Path, PathBuf};

fn threads_of(reflection: &str) -> Option<String> {
    let (_, behind) = reflection.split_once("\"tg_size\"")?;
    let numbers = behind.split_once('[')?.1.split_once(']')?.0;
    Some(numbers.split(',').map(str::trim).collect::<Vec<_>>().join("x"))
}

fn main() -> Result<(), Box<dyn Error>> {
    let places: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let [archive, light_packs, names, out, folders @ ..] = places.as_slice() else { return Err("four places are asked for".into()) };
    let names = std::fs::read_to_string(names)?;
    let file = File::open(archive)?;
    let mut bytes = vec![0; file.metadata()?.len() as usize];
    GameFile::of(file, Path::new("shaders.rpf"), Some(light_packs))?.read(&mut bytes, 0)?;
    let mut wanted = BTreeMap::new();
    for database in shader_database::databases(&bytes)? {
        for container in database.compute.iter().filter_map(|program| program.unpacked()) {
            let name = Part::Alone(container.clone().into()).identity().to_hex()[..16].to_string();
            if names.is_empty() {
                wanted.insert(name, container);
            } else if let Some(line) = names.lines().find(|line| line.starts_with(&name)) {
                wanted.insert(line.to_string(), container);
            }
        }
    }
    let threads = rayon::ThreadPoolBuilder::new().stack_size(16 << 20).build()?;
    let target = Target::of_this_mac().ok_or("no converter, or no GPU of Apple's")?;
    if folders.iter().any(|named| named.as_os_str() == "named") {
        let say = |(name, container): (&String, &Vec<u8>)| {
            let made = profile::translation_of(container).with_its_fixes(|options| stage::translated(container, options)).ok()?;
            let made = made_directly::library_in(&made.container)?;
            Some(format!("{name}-{} {}\n", threads_of(&made.reflection)?, &blake3::hash(&made.library).to_hex()[..16]))
        };
        let lines: Vec<_> = threads.install(|| wanted.par_iter().filter_map(say).collect());
        std::fs::write(out, lines.concat())?;
        return Ok(());
    }
    for (folder, air_direct, air_bounds_check, fast_legacy_mul) in
        [("checked", true, true, true), ("unchecked", true, false, true), ("strict", true, true, false), ("converted", false, true, true)]
    {
        if !folders.is_empty() && !folders.iter().any(|named| named.as_os_str() == folder) {
            continue;
        }
        let folder = out.join(folder);
        std::fs::create_dir_all(&folder)?;
        let made = threads.install(|| {
            let write = |(name, container): (&String, &Vec<u8>)| {
                let translate = |options| stage::translated(container, Options { air_direct, air_bounds_check, fast_legacy_mul, ..options });
                let made = profile::translation_of(container).with_its_fixes(translate).ok()?;
                std::fs::write(folder.join(name).with_extension("arguments"), format!("{:?}", made.reads.layout())).ok()?;
                let library = if air_direct {
                    made_directly::library_in(&made.container)?.library
                } else {
                    let asked = Asked { container: &made.container, made: converter::As::ItsOwnStage, has_a_second_source: false, elements: &[] };
                    converter::convert(asked, target).ok()?.library
                };
                std::fs::write(folder.join(name).with_extension("metallib"), library).ok()
            };
            wanted.par_iter().filter_map(write).count()
        });
        println!("{}: {made} of {}", folder.display(), wanted.len());
    }
    Ok(())
}
