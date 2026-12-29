//! corners_directly <shaders.rpf> <folder of the light packs> <mesh|vertex> <every> <out>: translates
//! every so manieth mesh program (with the pixel program it is drawn with) or vertex program as the
//! host does (`<out>/checked`) and by Apple's converter from the same translation
//! (`<out>/converted`). Only the program that makes the corners is written, a mesh program with its
//! threads in the name; how its arguments lie is beside it.
//!
//! In place of `every`, a file of a frame book: the programs drawn with in that frame, which the
//! book names by their finished code; or a list of the names this program gives its files.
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
use std::collections::{BTreeMap, HashSet};
use std::error::Error;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn threads_of(reflection: &str) -> Option<String> {
    let (_, behind) = reflection.split_once("\"num_threads\"")?;
    let numbers = behind.split_once('[')?.1.split_once(']')?.0;
    Some(numbers.split(',').map(str::trim).collect::<Vec<_>>().join("x"))
}

fn main() -> Result<(), Box<dyn Error>> {
    let places: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let [archive, light_packs, kind, every, out] = places.as_slice() else { return Err("five things are asked for".into()) };
    let of_meshes = kind.as_os_str() == "mesh";
    let file = File::open(archive)?;
    let mut bytes = vec![0; file.metadata()?.len() as usize];
    GameFile::of(file, Path::new("shaders.rpf"), Some(light_packs))?.read(&mut bytes, 0)?;
    let mut pairs = BTreeMap::new();
    for database in shader_database::databases(&bytes)? {
        for pass in database.passes.iter().filter(|pass| pass.first.is_a_mesh_program == of_meshes) {
            let Some(first) = pass.first.unpacked() else { continue };
            let pixel = pass.pixel.and_then(|pixel| pixel.unpacked()).map(Arc::from);
            let part = if of_meshes {
                Part::Mesh { mesh: first.into(), pixel, has_a_second_source: pass.has_a_second_source }
            } else {
                Part::Alone(first.into())
            };
            pairs.insert(part.identity().to_hex()[..16].to_string(), part);
        }
    }
    let threads = rayon::ThreadPoolBuilder::new().stack_size(16 << 20).build()?;
    let all_of = |part: &Part, air_direct| {
        let (Part::Mesh { mesh: first, .. } | Part::Alone(first)) = part else { return None };
        let translate = |options| {
            let options = Options { air_direct, ..options };
            match part {
                Part::Mesh { mesh, pixel, .. } => stage::translated_together(mesh, pixel.as_deref(), options),
                _ => stage::translated(first, options).map(|program| vec![program]),
            }
        };
        profile::translation_of(first).with_its_fixes(translate).ok()
    };
    let first_of = |part: &Part, air_direct| all_of(part, air_direct)?.into_iter().next();
    let chosen: Vec<_> = if let Some(every) = every.to_str().and_then(|every| every.parse().ok()) {
        pairs.iter().step_by(every).collect()
    } else {
        let book = std::fs::read_to_string(every)?;
        let drawn: HashSet<&str> = book.split(|letter: char| !letter.is_ascii_hexdigit()).filter(|word| word.len() == 16).collect();
        let is_drawn = |(name, part): &(&String, &Part)| {
            if drawn.contains(name.as_str()) {
                return true;
            }
            let library = first_of(part, true).and_then(|made| made_directly::library_in(&made.container));
            library.is_some_and(|made| drawn.contains(&blake3::hash(&made.library).to_hex()[..16]))
        };
        threads.install(|| pairs.par_iter().filter(is_drawn).collect())
    };
    let target = Target::of_this_mac().ok_or("no converter, or no GPU of Apple's")?;
    for (folder, air_direct) in [("checked", true), ("converted", false)] {
        let folder = out.join(folder);
        std::fs::create_dir_all(&folder)?;
        let write = |(name, part): &(&String, &Part)| {
            let mut stages = all_of(part, air_direct)?.into_iter();
            let made = stages.next()?;
            let library_of = |made: &stage::TranslatedStage| {
                if air_direct {
                    return made_directly::library_in(&made.container);
                }
                let asked = Asked { container: &made.container, made: converter::As::ItsOwnStage, has_a_second_source: false, elements: &[] };
                converter::convert(asked, target).ok()
            };
            let converted = library_of(&made)?;
            let file = folder.join(format!("{name}-{}", threads_of(&converted.reflection).unwrap_or_else(|| "64x1x1".into())));
            std::fs::write(file.with_extension("arguments"), format!("{:?}", made.reads.layout())).ok()?;
            std::fs::write(file.with_extension("metallib"), converted.library).ok()?;
            if let Some(pixel) = stages.next() {
                std::fs::write(file.with_extension("pixel.arguments"), format!("{:?}", pixel.reads.layout())).ok()?;
                std::fs::write(file.with_extension("pixel.metallib"), library_of(&pixel)?.library).ok()?;
            }
            Some(())
        };
        let made = threads.install(|| chosen.par_iter().filter_map(write).count());
        println!("{}: {made} of {} of {}", folder.display(), chosen.len(), pairs.len());
    }
    Ok(())
}
