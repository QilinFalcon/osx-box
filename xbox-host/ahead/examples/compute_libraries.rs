//! compute_libraries <shaders.rpf> <folder of the light packs> <own folder of a run> <out>: writes
//! the kept Metal library of every compute program of the game as `<program>.metallib`, named by
//! the game's program, so that what two translators made of it lies under one name.
#[allow(dead_code)]
#[path = "../src/shader_database.rs"]
mod shader_database;

use host::files::game_file::GameFile;
use host::shader_conversion::converter::Target;
use host::shader_conversion::kept_parts::KeptParts;
use host::shader_conversion::part::Part;
use std::collections::HashSet;
use std::error::Error;
use std::fs::File;
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let places: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let [archive, light_packs, own, out] = places.as_slice() else { return Err("four places are asked for".into()) };
    let file = File::open(archive)?;
    let mut bytes = vec![0; file.metadata()?.len() as usize];
    GameFile::of(file, Path::new("shaders.rpf"), Some(light_packs))?.read(&mut bytes, 0)?;
    let target = Target::of_this_mac().ok_or("no converter, or no GPU of Apple's")?;
    let kept = KeptParts::open(&own.join("programs"))?;
    std::fs::create_dir_all(out)?;
    let (mut seen, mut written) = (HashSet::new(), 0);
    for database in shader_database::databases(&bytes)? {
        for program in &database.compute {
            let Some(container) = program.unpacked() else { continue };
            let part = Part::Alone(container.into());
            if !seen.insert(part.identity()) {
                continue;
            }
            let Some(made) = kept.get(part.key(target)).and_then(|programs| programs.into_iter().next()) else { continue };
            let threads = made.said.threads;
            let name = format!("{}-{}x{}x{}", &part.identity().to_hex()[..16], threads[0], threads[1], threads[2]);
            std::fs::write(out.join(name).with_extension("metallib"), made.program()?.function.library)?;
            written += 1;
        }
    }
    println!("{} compute programs, {written} written", seen.len());
    Ok(())
}
