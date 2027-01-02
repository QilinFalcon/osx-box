//! `light-packs repack <folder of the light packs> <new folder> [part of a name]`: every light pack made anew
//! in another folder, each piece by the packer that is asked for now (`light_packs::packers`). The game's own
//! files are not needed, and the old folder is only read: whoever is content with the new one swaps the two.
//! What stands in the new folder is not made again, so it may be stopped and started.
use crate::{LEAST_FREE_BYTE_COUNT, NotMade, free_byte_count, packed_and_tried};
use light_packs::{IN_TILES, LightPack, beginning_of};
use rayon::prelude::*;
use std::path::Path;

/// Unpacked bytes that are held at once.
const BYTES_AT_ONCE: u64 = 512 << 20;

/// Bytes of the old pack and of the new.
fn repack(from: &Path, into: &Path, name: &str) -> Result<(u64, u64), NotMade> {
    let source = LightPack::source_of(from, name)?.ok_or("its records do not begin as a light pack's")?;
    let (old, new) = (LightPack::open(from, name, source)?, LightPack::open(into, name, source)?);
    let mut pieces = old.pieces();
    pieces.sort_by_key(|piece| piece.offset);
    let mut rest = &pieces[..];
    while !rest.is_empty() {
        let so_far = rest.iter().scan(0, |bytes, piece| {
            let begins = *bytes;
            *bytes += u64::from(piece.byte_count);
            Some(begins)
        });
        let (these, behind) = rest.split_at(so_far.take_while(|begins| *begins < BYTES_AT_ONCE).count());
        let made = these.par_iter().filter(|piece| new.lies(**piece) != old.lies(**piece)).map_init(Vec::new, |room, piece| {
            let mut bytes = vec![0; piece.byte_count as usize];
            let lies = old.give(*piece, &mut bytes, room).map_err(|why| format!("{piece:?}: {why:?}"))?;
            Ok((*piece, packed_and_tried(&bytes)?, lies))
        });
        for (piece, packed, lies) in made.collect::<Result<Vec<_>, NotMade>>()? {
            new.keep_packed(piece, &packed, lies)?;
        }
        if free_byte_count(into).map_err(|why| why.to_string())? < LEAST_FREE_BYTE_COUNT {
            return Err("the disk is nearly full".into());
        }
        rest = behind;
    }
    new.is_on_the_disk()?;
    // Last, as the converter writes it: a pack with one is whole.
    if beginning_of(from, name).exists() {
        std::fs::copy(beginning_of(from, name), beginning_of(into, name))?;
    }
    Ok((old.byte_count(), new.byte_count()))
}

pub fn repack_all(from: &Path, into: &Path, part: Option<&str>) -> Result<(), NotMade> {
    for folder in ["", IN_TILES] {
        let (from, into) = (from.join(folder), into.join(folder));
        std::fs::create_dir_all(&into)?;
        let mut names: Vec<String> = std::fs::read_dir(&from)?
            .filter_map(|entry| entry.ok()?.file_name().to_str()?.strip_suffix(".records").map(str::to_owned))
            .filter(|name| part.is_none_or(|part| name.contains(part)))
            .collect();
        names.sort();
        for name in names {
            let began = std::time::Instant::now();
            let (was, is) = repack(&from, &into, &name).map_err(|why| format!("{name}: {why}"))?;
            println!("{name}: {:.2} GB to {:.2} GB in {:.1} s", was as f64 / 1e9, is as f64 / 1e9, began.elapsed().as_secs_f64());
        }
    }
    Ok(())
}
