//! alone_directly <shaders.rpf> <folder of the light packs> <names> <out>: translates the pixel and compute
//! programs named in the file `names` (the first 16 digits of a container's BLAKE3, one a line) as the host
//! does, each alone, a pixel program with one colour source. The library is written, and beside it how its
//! arguments lie. What an own program (`own-shaders`) is written against and held against.
#[allow(dead_code)]
#[path = "../src/packed_parts.rs"]
mod packed_parts;
#[allow(dead_code)]
#[path = "../src/shader_database.rs"]
mod shader_database;

use host::files::game_file::GameFile;
use host::shader_conversion::{made_directly, part::Part};
use std::error::Error;
use std::fs::File;
use std::path::{Path, PathBuf};

fn main() -> Result<(), Box<dyn Error>> {
    let places: Vec<PathBuf> = std::env::args_os().skip(1).map(Into::into).collect();
    let [archive, light_packs, names, out] = places.as_slice() else { return Err("four places are asked for".into()) };
    let names = std::fs::read_to_string(names)?;
    let file = File::open(archive)?;
    let mut bytes = vec![0; file.metadata()?.len() as usize];
    GameFile::of(file, Path::new("shaders.rpf"), Some(light_packs))?.read(&mut bytes, 0)?;
    std::fs::create_dir_all(out)?;
    let databases = shader_database::databases(&bytes)?;
    let pixel = databases.iter().flat_map(packed_parts::parts).filter_map(|part| part.unpacked()).filter_map(|part| match part {
        Part::Pixel { program, .. } | Part::Mesh { pixel: Some(program), .. } => Some(Part::Pixel { program, has_a_second_source: false }),
        _ => None,
    });
    let compute = databases.iter().flat_map(|database| &database.compute).filter_map(|program| program.unpacked()).map(|program| Part::Alone(program.into()));
    for part in pixel.chain(compute) {
        let (Part::Pixel { program, .. } | Part::Alone(program)) = &part else { continue };
        let name = blake3::hash(program).to_hex()[..16].to_string();
        if !names.lines().any(|line| line.trim() == name) || out.join(&name).with_extension("metallib").exists() {
            continue;
        }
        let stages = part.translated()?;
        if let Some(halves) = hayt_shader::emit::last_halves_report() {
            eprintln!("{name} {halves}");
        }
        let stage = stages.first().ok_or("no stage")?;
        let made = made_directly::library_in(&stage.container).ok_or("not made directly")?;
        std::fs::write(out.join(&name).with_extension("metallib"), &made.library)?;
        std::fs::write(out.join(&name).with_extension("arguments"), format!("{}\n{:#?}\n{}", made.name, stage.reads.layout(), made.reflection))?;
        println!("{name}");
    }
    Ok(())
}
