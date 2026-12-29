//! light-packs make|free|restore <game's folder> <folder of the light packs> <file of BCPack's tables> [part of a name]
//!
//! Makes the light pack of every texture pack and archive of the game, or of those with that part
//! in their names. `make` only reads the game's files. What stands already is not made again, so it
//! may be stopped and started at any time; but not while the game runs, which adds to the same files.
//!
//! `free` then gives back the disk under every packed piece of the game's files whose light form
//! gives the same bytes, and leaves all others (`freeing`).
//! The textures of a texture pack are kept as Metal has them (`converting`), in `<folder>/in-tiles`.
//! They are made from the light pack of the same name in `<folder>` where there is one, which holds
//! them as the file did.
//! `restore` writes them into an archive again (`restoring`).
mod archive;
mod converting;
mod freeing;
mod in_rows;
mod in_tiles;
mod restoring;
mod texture_index;
mod texture_pack;
mod unpacking;

use archive::{for_each_stretch, not_read_as_they_lie};
use freeing::Freeing;
use light_packs::{IN_TILES, Lies, LightPack, SourceFile, beginning_of, name_for, packed};
use std::error::Error;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, PoisonError};
use std::time::Instant;
use unpacking::Unpacker;

/// Left free on the disk, whatever else.
const FREE_BYTE_COUNT: u64 = 30_000_000_000;
const TEXTURE_PACK: &str = "ttpf";
const ARCHIVE: &str = "rpf";

fn packed_files_in(folder: &Path, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let path = entry?.path();
        if path.is_dir() {
            packed_files_in(&path, found)?;
        } else if [TEXTURE_PACK, ARCHIVE].map(OsStr::new).map(Some).contains(&path.extension()) {
            found.push(path);
        }
    }
    Ok(())
}

/// More than any file of the game took so far: LZ4 made at most 1.39 bytes of one.
fn still_needed(path: &Path, into: &Path, name: &str) -> std::io::Result<u64> {
    let stands = std::fs::metadata(into.join(format!("{name}.pieces"))).map_or(0, |file| file.len());
    Ok((std::fs::metadata(path)?.len() * 14 / 10).saturating_sub(stands))
}

fn free_byte_count(folder: &Path) -> Result<u64, Box<dyn Error>> {
    let said = Command::new("df").arg("-k").arg(folder).output()?.stdout;
    let said = String::from_utf8(said)?;
    let kilobytes = said.lines().nth(1).and_then(|line| line.split_whitespace().nth(3)).ok_or("df says nothing")?;
    Ok(kilobytes.parse::<u64>()? * 1024)
}

pub(crate) type NotMade = Box<dyn Error + Send + Sync>;

/// `bytes` as they are kept, made sure of.
fn packed_and_tried(bytes: &[u8]) -> Result<Vec<u8>, NotMade> {
    let light = packed(bytes);
    let is_same = light.len() == bytes.len() || lz4_flex::block::decompress(&light, bytes.len())? == bytes;
    if is_same { Ok(light) } else { Err("LZ4 did not give the bytes back".into()) }
}

/// How many pieces were made.
fn convert_archive(path: &Path, light: &LightPack) -> Result<usize, NotMade> {
    let written = Mutex::new(0);
    for_each_stretch(path, |found| {
        let made: Vec<_> = found
            .iter()
            .filter(|(piece, _)| !light.holds(*piece))
            .map(|(piece, bytes)| Ok((*piece, packed_and_tried(bytes)?)))
            .collect::<Result<_, NotMade>>()?;
        // A stretch at a time: what lies together in the archive is read together.
        let mut written = written.lock().unwrap_or_else(PoisonError::into_inner);
        for (piece, packed) in &made {
            light.keep_packed(*piece, packed, Lies::AsInTheFile)?;
        }
        *written += made.len();
        Ok::<_, NotMade>(())
    })?;
    Ok(written.into_inner().unwrap_or_else(PoisonError::into_inner))
}

fn is_texture_pack(path: &Path) -> bool {
    path.extension() == Some(OsStr::new(TEXTURE_PACK))
}

/// Says what was made.
fn convert_texture_pack(path: &Path, name: &str, into: &Path, light: &LightPack, unpacker: &Unpacker) -> Result<String, NotMade> {
    let beginning = beginning_of(into, name);
    if beginning.exists() {
        return Ok("made before".to_string());
    }
    let as_in_the_file = into.parent().filter(|folder| folder.join(format!("{name}.records")).exists());
    let before = as_in_the_file.map(|folder| LightPack::open(folder, name, SourceFile::of(&std::fs::metadata(path)?)?)).transpose()?;
    let (bytes, counts) = converting::convert(path, before.as_ref(), light, unpacker)?;
    light.is_on_the_disk()?;
    let unfinished = beginning.with_extension("unfinished");
    std::fs::write(&unfinished, bytes)?;
    std::fs::rename(&unfinished, &beginning)?;
    Ok(format!("pieces in tiles {}, in rows {}, as in the file {}", counts.in_tiles, counts.in_rows, counts.as_in_the_file))
}

fn convert(path: &Path, name: &str, into: &Path, unpacker: &Unpacker) -> Result<(), NotMade> {
    let started = Instant::now();
    let light = LightPack::open(into, name, SourceFile::of(&std::fs::metadata(path)?)?)?;
    let made = if is_texture_pack(path) { convert_texture_pack(path, name, into, &light, unpacker)? } else { format!("{} pieces", convert_archive(path, &light)?) };
    let gigabytes = |byte_count: u64| byte_count as f64 / 1e9;
    let (was, is, seconds) = (std::fs::metadata(path)?.len(), light.byte_count(), started.elapsed().as_secs_f64());
    println!("{name}: {made}, {:.2} GB to {:.2} GB in {seconds:.1} s", gigabytes(was), gigabytes(is));
    Ok(())
}

fn free_archive(path: &Path, freeing: &Freeing) -> Result<(), NotMade> {
    for_each_stretch(path, |found| {
        let held: Vec<_> = not_read_as_they_lie(&found).filter(|(piece, bytes)| freeing.is_held(*piece, bytes, Lies::AsInTheFile)).map(|(piece, _)| *piece).collect();
        freeing.free(&held)
    })
}

fn free(path: &Path, name: &str, into: &Path, unpacker: &Unpacker) -> Result<(), NotMade> {
    let started = Instant::now();
    let light = LightPack::open(into, name, SourceFile::of(&std::fs::metadata(path)?)?)?;
    light.is_on_the_disk()?;
    let freeing = Freeing::of(path, &light)?;
    if path.extension() == Some(OsStr::new(ARCHIVE)) {
        free_archive(path, &freeing)?;
    } else {
        converting::free(path, &freeing, unpacker)?;
    }
    let (freed, left) = freeing.byte_counts();
    println!("{name}: {:.2} GB given back, {left} pieces not held in {:.1} s", freed as f64 / 1e9, started.elapsed().as_secs_f64());
    Ok(())
}

fn restore(path: &Path, name: &str, into: &Path) -> Result<(), NotMade> {
    if path.extension() != Some(OsStr::new(ARCHIVE)) {
        return Err("only archives can be restored".into());
    }
    let started = Instant::now();
    let source = SourceFile::of(&std::fs::metadata(path)?)?;
    let pieces: Vec<_> = LightPack::pieces_of(into, name, source)?.into_iter().collect();
    let restored = restoring::restore(path, &LightPack::open(into, name, source)?, &pieces)?;
    println!("{name}: {restored} of {} pieces restored in {:.1} s", pieces.len(), started.elapsed().as_secs_f64());
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let [what, game, into, tables, part @ ..] = &arguments[..] else {
        return Err("usage: light-packs make|free|restore <game's folder> <folder of the light packs> <BCPack's tables> [part of a name]".into());
    };
    if !["make", "free", "restore"].contains(&what.as_str()) {
        return Err("first say make, free or restore".into());
    }
    let (game, into) = (Path::new(game), Path::new(into));
    let unpacker = Unpacker::new(&std::fs::read(tables)?)?;
    let mut paths = Vec::new();
    packed_files_in(game, &mut paths)?;
    paths.sort();
    std::fs::create_dir_all(into.join(IN_TILES))?;
    for path in &paths {
        let name = name_for(path.strip_prefix(game)?.to_str().ok_or("a name that is no text")?);
        if part.first().is_some_and(|part| !name.contains(part.as_str())) {
            continue;
        }
        let into = if is_texture_pack(path) { &into.join(IN_TILES) } else { into };
        if what == "free" {
            free(path, &name, into, &unpacker).map_err(|why| format!("{name}: {why}"))?;
            continue;
        }
        if what == "restore" {
            restore(path, &name, into).map_err(|why| format!("{name}: {why}"))?;
            continue;
        }
        if free_byte_count(into)? < FREE_BYTE_COUNT + still_needed(path, into, &name)? {
            return Err(format!("stopped before {name}: the disk would get too full").into());
        }
        convert(path, &name, into, &unpacker).map_err(|why| format!("{name}: {why}"))?;
    }
    Ok(())
}
