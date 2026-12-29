//! instructions <shaders.rpf> [<folder of the light packs>]: which instructions of the console's GPU
//! the game's programs use, and which of their forms. A line for each: what it is, its kind and name,
//! then for pixel, vertex, mesh and compute programs how many use it, and how often it stands in all.
//! Programs of the same code count once. Nothing is translated.
#[allow(dead_code)]
#[path = "../src/shader_database.rs"]
mod shader_database;

use host::files::game_file::GameFile;
use rayon::prelude::*;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::error::Error;
use std::fs::File;
use std::path::Path;
use hayt_shader::gfx10::{self, Cache, Dpp, Encoding, Fields, Instruction};
use hayt_shader::{Container, FourCC, HwStage, NativeProgram, native_programs};

const STAGES: [&str; 4] = ["pixel", "vertex", "mesh", "compute"];

/// What is counted: the sort of thing, its kind, its name.
type Thing = (&'static str, String, String);

#[derive(Default)]
struct Count {
    programs: [usize; STAGES.len()],
    places: usize,
}

fn native(container: &[u8]) -> Result<NativeProgram, String> {
    let container = Container::parse(container).map_err(|why| why.to_string())?;
    let part = container.part(FourCC::DXIL).or_else(|| container.part(FourCC::ACCC)).ok_or("no code")?;
    let programs = native_programs(part.data).map_err(|why| why.to_string())?;
    programs.into_iter().next().ok_or_else(|| "no code of the console".into())
}

fn stage(program: &NativeProgram) -> usize {
    match program.stage {
        HwStage::Ps => 0,
        HwStage::Ms => 2,
        HwStage::Cs => 3,
        _ => 1,
    }
}

fn caches(cache: Cache) -> impl Iterator<Item = String> {
    [(cache.glc, "glc"), (cache.slc, "slc"), (cache.dlc, "dlc")].into_iter().filter(|(is_set, _)| *is_set).map(|(_, name)| name.into())
}

/// The forms of an instruction that ask for more than its name says.
fn forms(instruction: &Instruction, wave64: bool) -> Vec<String> {
    let named = |forms: &[(bool, &str)]| forms.iter().filter(|(is_set, _)| *is_set).map(|(_, name)| name.to_string()).collect::<Vec<_>>();
    match instruction.fields(wave64) {
        Fields::Valu(valu) => {
            let mut found = named(&[
                (valu.clamp, "clamp"),
                (valu.omod != 0, "output times 2, 4 or a half"),
                (valu.neg | valu.neg_hi != 0, "negated source"),
                (valu.abs != 0, "absolute source"),
                (valu.sdwa.is_some(), "part of a register (SDWA)"),
            ]);
            found.extend(valu.dpp.map(|dpp| match dpp {
                Dpp::Lanes { .. } => "from other lanes: any of eight (DPP8)".into(),
                Dpp::Row { ctrl: 0..=0xff, .. } => "from other lanes: in a quad (DPP)".into(),
                Dpp::Row { ctrl, .. } => format!("from other lanes: DPP {:#x}", ctrl & 0x1f0),
            }));
            found
        }
        Fields::Image { dim, unorm, r128, a16, d16, tfe, lwe, cache, addr, .. } => {
            const SHAPES: [&str; 8] = ["1D", "2D", "3D", "cube", "1D array", "2D array", "2D multisampled", "2D array multisampled"];
            let mut found = vec![format!("shape {}", SHAPES[usize::from(dim & 7)])];
            found.extend(named(&[
                (unorm, "coordinates in pixels"),
                (r128, "r128"),
                (a16, "16-bit coordinates"),
                (d16, "16-bit data"),
                (tfe, "says whether a page is there (tfe)"),
                (lwe, "lwe"),
                (addr.len() > 1, "coordinates in scattered registers"),
            ]));
            found.extend(caches(cache));
            found
        }
        Fields::Buffer { offen, idxen, format, lds, tfe, cache, .. } => {
            let mut found = named(&[(offen, "offset in a register"), (idxen, "index in a register"), (lds, "lds"), (tfe, "tfe")]);
            found.extend(format.map(|format| format!("format {format}")));
            found.extend(caches(cache));
            found
        }
        Fields::Smem { cache, .. } => caches(cache).collect(),
        Fields::Flat { lds, cache, .. } => named(&[(lds, "lds")]).into_iter().chain(caches(cache)).collect(),
        Fields::Ds { gds, .. } => vec![if gds { "memory of the whole GPU (GDS)".into() } else { "memory of the group".into() }],
        Fields::Exp { target, compr, .. } => {
            let to = match target {
                0..=7 => "a colour",
                8 => "depth",
                9 => "nothing",
                12..=16 => "a position",
                20 => "a primitive",
                21 | 22 => "a second colour",
                32.. => "a parameter",
                _ => "unknown",
            };
            [to.to_string()].into_iter().chain(named(&[(compr, "compressed")])).collect()
        }
        Fields::Sopp { imm } => match instruction.name() {
            Some("s_sendmsg" | "s_sendmsghalt" | "s_inst_prefetch" | "s_denorm_mode" | "s_round_mode") => {
                vec![format!("{} {imm:#x}", instruction.name().unwrap_or_default())]
            }
            _ => vec![],
        },
        Fields::Sop { imm: Some(imm), .. } if instruction.name().is_some_and(|name| name.contains("reg")) => {
            vec![format!("{} {imm:#x}", instruction.name().unwrap_or_default())]
        }
        _ => vec![],
    }
}

fn things(program: &NativeProgram) -> Result<BTreeMap<Thing, usize>, String> {
    let mut found = BTreeMap::<Thing, usize>::new();
    for instruction in gfx10::decode(&program.code).map_err(|why| why.to_string())? {
        let kind = match instruction.encoding {
            // One and the same operation in a longer form.
            Encoding::Vop1 | Encoding::Vop2 | Encoding::Vop3 | Encoding::Vopc => "Vop".into(),
            other => format!("{other:?}"),
        };
        let name = instruction.name().map_or_else(|| format!("unknown {:#x}", instruction.opcode), Into::into);
        *found.entry(("instruction", kind.clone(), name)).or_default() += 1;
        for form in forms(&instruction, program.wave64).into_iter().collect::<BTreeSet<_>>() {
            *found.entry(("form", kind.clone(), form)).or_default() += 1;
        }
    }
    found.insert(("program", "lanes".into(), if program.wave64 { "64" } else { "32" }.into()), 1);
    Ok(found)
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut words = std::env::args_os().skip(1);
    let archive = words.next().ok_or("which archive?")?;
    let archive = Path::new(&archive);
    let file = File::open(archive)?;
    let mut bytes = vec![0; file.metadata()?.len() as usize];
    let name = archive.file_name().ok_or("a file, not a folder")?;
    GameFile::of(file, Path::new(name), words.next().as_deref().map(Path::new))?.read(&mut bytes, 0)?;

    let databases = shader_database::databases(&bytes)?;
    let packed: Vec<_> = databases.iter().flat_map(|all| all.first_stages.iter().chain(&all.pixel).chain(&all.compute)).collect();
    let read = |program: &&shader_database::Program<'_>| native(&program.unpacked().ok_or("damaged")?);
    let (mut seen, mut programs, mut refused) = (HashSet::new(), Vec::new(), BTreeMap::<String, usize>::new());
    for program in packed.par_iter().map(read).collect::<Vec<_>>() {
        match program {
            Ok(program) if seen.insert((stage(&program), program.code.clone())) => programs.push(program),
            Ok(_) => {}
            Err(why) => *refused.entry(why).or_default() += 1,
        }
    }

    let (mut counts, mut of_the_stages) = (BTreeMap::<Thing, Count>::new(), [0; STAGES.len()]);
    for (stage, found) in programs.par_iter().map(|program| (stage(program), things(program))).collect::<Vec<_>>() {
        match found {
            Ok(found) => {
                of_the_stages[stage] += 1;
                for (thing, places) in found {
                    let count = counts.entry(thing).or_default();
                    count.programs[stage] += 1;
                    count.places += places;
                }
            }
            Err(why) => *refused.entry(why).or_default() += 1,
        }
    }
    eprintln!("{} programs in the archive; of different code: {STAGES:?} {of_the_stages:?}", packed.len());
    refused.iter().for_each(|(why, count)| eprintln!("{count:6}  not read: {why}"));
    println!("what\tkind\tname\t{}\tplaces", STAGES.join("\t"));
    for ((what, kind, name), count) in counts {
        println!("{what}\t{kind}\t{name}\t{}\t{}", count.programs.map(|count| count.to_string()).join("\t"), count.places);
    }
    Ok(())
}
