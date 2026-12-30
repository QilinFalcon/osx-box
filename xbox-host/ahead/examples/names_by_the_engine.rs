//! names_by_the_engine <shaders.rpf> <folder of the light packs> <folder of the kept programs>: each
//! program as our logs name it, and the name the engine's own compiler left in its container.
#[allow(dead_code)]
#[path = "../src/packed_parts.rs"]
mod packed_parts;
#[allow(dead_code)]
#[path = "../src/shader_database.rs"]
mod shader_database;

use host::files::game_file::GameFile;
use host::shader_conversion::converter::Target;
use host::shader_conversion::kept_parts::KeptParts;
use host::shader_conversion::part::Part;
use rayon::prelude::*;
use std::collections::BTreeMap;
use std::error::Error;
use std::fs::File;
use std::path::Path;

/// The longest word in the container that reads like the name of a program.
fn name_in(container: &[u8]) -> Option<&str> {
    let is_of_a_name = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b'_';
    let words = container.split(|byte| !is_of_a_name(byte)).filter(|word| word.len() > 6);
    let named = words.filter(|word| word.windows(3).any(|three| matches!(three, b"CS_" | b"PS_" | b"VS_" | b"MS_")));
    named.max_by_key(|word| word.len()).and_then(|word| std::str::from_utf8(word).ok())
}

fn main() -> Result<(), Box<dyn Error>> {
    let [archive, light_packs, kept] = [1, 2, 3].map(|place| std::env::args_os().nth(place).unwrap_or_default());
    let file = File::open(archive)?;
    let mut bytes = vec![0; file.metadata()?.len() as usize];
    GameFile::of(file, Path::new("shaders.rpf"), Some(Path::new(&light_packs)))?.read(&mut bytes, 0)?;
    let target = Target::of_this_mac().ok_or("no converter, or no GPU of Apple's")?;
    let kept = KeptParts::open(Path::new(&kept))?;
    let databases = shader_database::databases(&bytes)?;
    let parts: Vec<_> = databases.iter().flat_map(packed_parts::parts).collect();
    let named: BTreeMap<String, (&str, String)> = parts
        .par_iter()
        .filter_map(|part| part.unpacked())
        .flat_map_iter(|part| {
            let containers = match &part {
                Part::Alone(program) | Part::Pixel { program, .. } | Part::Rectangles { vertex: program, .. } => vec![program.clone()],
                Part::Mesh { mesh, pixel, .. } => [Some(mesh), pixel.as_ref()].into_iter().flatten().cloned().collect(),
            };
            let kind = match &part {
                Part::Alone(_) => "alone",
                Part::Pixel { .. } => "pixel",
                Part::Mesh { .. } => "mesh",
                Part::Rectangles { .. } => "rectangles",
            };
            let programs = kept.get(part.key(target)).unwrap_or_default();
            let names: Vec<String> = containers.iter().map(|container| name_in(container).unwrap_or("-").to_string()).collect();
            programs
                .into_iter()
                .filter_map(|program| program.program().ok())
                .zip(names)
                .map(move |(program, name)| (program.name.to_string(), (kind, name)))
                .collect::<Vec<_>>()
        })
        .collect();
    eprintln!("{} parts, {} programs of ours", parts.len(), named.len());
    for (ours, (kind, name)) in named {
        println!("{ours}\t{kind}\t{name}");
    }
    Ok(())
}
