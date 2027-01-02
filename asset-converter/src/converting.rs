//! The light pack of a texture pack: each texture as Metal keeps it (`in_tiles`), or in rows
//! (`in_rows`), or as the file has it, and beside it the pack's beginning as the game then
//! has to read it (`light_packs::beginning_of`): the words of the pieces and the index of the textures.
//!
//! A texture in tiles has other sizes, so all behind it begin elsewhere in the pack unpacked. On
//! the disk each piece keeps the place it had, by which the light pack knows it. A piece that is
//! gone counts there to the one before it.
use crate::freeing::Freeing;
use crate::in_rows::{Part, parts, pieces_in_rows};
use crate::in_tiles::in_tiles;
use crate::progress::Said;
use crate::texture_index::{PAGE_IT_BEGINS_AT, TextureOfAPack};
use crate::texture_pack::{PieceWord, TexturePack, pieces_of};
use crate::unpacking::Unpacker;
use crate::{NotMade, packed_and_tried};
use light_packs::{Lies, LightPack, Piece};
use rayon::prelude::*;
use std::ops::Range;
use std::path::Path;

/// Bytes unpacked in memory at a time.
const BYTES_AT_ONCE: u64 = 1 << 30;

/// A texture and its pieces in the pack, or the pieces before the first of all.
struct Texture {
    of: Option<TextureOfAPack>,
    pieces: Range<usize>,
}

struct Converted {
    of: Option<TextureOfAPack>,
    pieces: Vec<ConvertedPiece>,
}

struct ConvertedPiece {
    /// In the pack of the game.
    number: usize,
    page_count: u64,
    /// Nothing for a piece that stays unpacked in the game's file, where the game reads it.
    kept: Option<(Vec<u8>, Lies)>,
}

fn textures(source: &TexturePack) -> Result<Vec<Texture>, NotMade> {
    let index = source.index()?;
    let end = *source.begins.last().ok_or("a pack without pieces")?;
    let piece_at = |place: u64| source.begins.binary_search(&place).map_err(|_| "a texture does not begin with a piece");
    let first = index.first().map_or(Ok(source.pieces.len()), |first| piece_at(first.begins))?;
    let ends = index.iter().skip(1).map(|next| next.begins).chain([end]);
    let textures = index.iter().zip(ends).map(|(texture, ends)| Ok(Texture { of: Some(*texture), pieces: piece_at(texture.begins)?..piece_at(ends)? }));
    [Ok(Texture { of: None, pieces: 0..first })].into_iter().chain(textures).collect()
}

/// The bytes of a piece as the game's file has them: from the light pack of before where that holds
/// them so, since their disk may have been given back.
fn unpacked(piece: &Piece, source: &TexturePack, before: Option<&LightPack>, unpacker: &Unpacker) -> Result<Vec<u8>, NotMade> {
    let mut bytes = vec![0; piece.byte_count as usize];
    if before.is_some_and(|light| light.give(*piece, &mut bytes, &mut Vec::new()) == Ok(Lies::AsInTheFile)) {
        return Ok(bytes);
    }
    if piece.packing == 0 {
        return Ok(source.read(&Piece { packed_byte_count: piece.byte_count, ..*piece })?);
    }
    unpacker.unpacked(piece, &source.read(piece)?)
}

fn converted(texture: &Texture, source: &TexturePack, before: Option<&LightPack>, unpacker: &Unpacker) -> Result<Converted, NotMade> {
    let first = texture.pieces.start;
    let is_unpacked = |number: usize| source.pieces[number].packing == 0;
    let blocks = source.pieces[texture.pieces.clone()].iter().map(|piece| unpacked(piece, source, before, unpacker)).collect::<Result<Vec<_>, _>>()?;
    let parts: Vec<Part> = texture.of.map_or(Vec::new(), |of| parts(&of, texture.pieces.clone(), &source.begins));
    if let (Some(of), [part]) = (&texture.of, &parts[..]) {
        if let Some(made) = in_tiles(of, part, &blocks)? {
            let pieces = texture.pieces.clone().zip(made.pieces).filter(|(_, bytes)| !bytes.is_empty());
            let pieces = pieces.map(|(number, bytes)| ConvertedPiece { number, page_count: bytes.len() as u64 >> 12, kept: Some((bytes, Lies::InTiles)) });
            return Ok(Converted { of: Some(made.texture), pieces: pieces.collect() });
        }
    }
    let in_rows = match parts.is_empty() || texture.pieces.clone().any(is_unpacked) {
        true => None,
        false => pieces_in_rows(&parts, |number| blocks[number - first].clone())?,
    };
    let kept: Vec<(usize, Vec<u8>, Lies)> = match in_rows {
        Some(mut pieces) => {
            pieces.sort_by_key(|(number, _)| *number);
            pieces.into_iter().map(|(number, bytes)| (number, bytes, Lies::InRows)).collect()
        }
        None => texture.pieces.clone().zip(blocks).map(|(number, bytes)| (number, bytes, Lies::AsInTheFile)).collect(),
    };
    let pieces = kept.into_iter().map(|(number, bytes, lies)| ConvertedPiece {
        number,
        page_count: bytes.len() as u64 >> 12,
        kept: (!is_unpacked(number)).then_some((bytes, lies)),
    });
    Ok(Converted { of: texture.of, pieces: pieces.collect() })
}

/// The pack's words, piece after piece, as they are put together.
struct Words<'a> {
    source: &'a TexturePack,
    words: Vec<PieceWord>,
    textures: Vec<TextureOfAPack>,
    page: u64,
}

impl Words<'_> {
    /// `behind`: the number of the first piece of the next texture, or of the word that ends all.
    /// The pieces as the game will ask for them, with their bytes.
    fn add(&mut self, converted: Converted, behind: usize) -> Result<Vec<(Piece, Vec<u8>, Lies)>, NotMade> {
        if let Some(of) = converted.of {
            if self.page > PAGE_IT_BEGINS_AT {
                return Err("the pack has more pages than its index can say".into());
            }
            self.textures.push(TextureOfAPack { long: of.long & !PAGE_IT_BEGINS_AT | self.page, ..of });
        }
        let numbers: Vec<usize> = converted.pieces.iter().map(|piece| piece.number).chain([behind]).collect();
        let mut kept = Vec::new();
        for (piece, next) in converted.pieces.into_iter().zip(&numbers[1..]) {
            let word = self.source.words[piece.number];
            let word = if piece.kept.is_some() { word.asked_for() } else { word }.beginning_at(self.page);
            self.page += piece.page_count;
            self.words.push(word);
            let asked = pieces_of(&[word, self.source.words[*next].beginning_at(self.page)])?;
            kept.extend(piece.kept.map(|(bytes, lies)| (asked[0], bytes, lies)));
        }
        Ok(kept)
    }
}

#[derive(Default)]
pub struct Counts {
    pub in_tiles: usize,
    pub in_rows: usize,
    pub as_in_the_file: usize,
}

/// Puts every texture of the pack into `light`, and gives what the pack begins with from now on.
pub fn convert(path: &Path, before: Option<&LightPack>, light: &LightPack, unpacker: &Unpacker, said: &Said) -> Result<(Vec<u8>, Counts), NotMade> {
    let source = TexturePack::open(path)?;
    let textures = textures(&source)?;
    let unpacked = |textures: &[Texture]| textures.iter().map(|texture| source.begins[texture.pieces.end] - source.begins[texture.pieces.start]).sum();
    let whole: u64 = unpacked(&textures);
    let mut words = Words { source: &source, words: Vec::new(), textures: Vec::new(), page: source.begins[0] >> 12 };
    let mut counts = Counts::default();
    let mut rest = &textures[..];
    while !rest.is_empty() {
        let so_far = rest.iter().scan(0, |bytes, texture| {
            let begins = *bytes;
            *bytes += source.begins[texture.pieces.end] - source.begins[texture.pieces.start];
            Some(begins)
        });
        let (these, behind) = rest.split_at(so_far.take_while(|begins| *begins < BYTES_AT_ONCE).count());
        let made = these.par_iter().map(|texture| converted(texture, &source, before, unpacker)).collect::<Result<Vec<_>, _>>()?;
        let mut to_keep = Vec::new();
        for (texture, made) in these.iter().zip(made) {
            to_keep.extend(words.add(made, texture.pieces.end)?);
        }
        let packed = to_keep.par_iter().map(|(_, bytes, _)| packed_and_tried(bytes)).collect::<Result<Vec<_>, _>>()?;
        for ((piece, _, lies), packed) in to_keep.iter().zip(packed) {
            light.keep_packed(*piece, &packed, *lies)?;
            match lies {
                Lies::InTiles => counts.in_tiles += 1,
                Lies::InRows => counts.in_rows += 1,
                Lies::AsInTheFile => counts.as_in_the_file += 1,
            }
        }
        said.add_share(unpacked(these), whole);
        rest = behind;
    }
    let end = source.words.last().ok_or("a pack without pieces")?.beginning_at(words.page);
    words.words.push(end);
    Ok((source.beginning_with(&words.words, &words.textures)?, counts))
}

/// Gives back the disk under the pieces of every texture the light pack has whole.
pub fn free(path: &Path, freeing: &Freeing, unpacker: &Unpacker) -> Result<(), NotMade> {
    let source = TexturePack::open(path)?;
    textures(&source)?.par_chunks(64).try_for_each(|textures| {
        let mut to_free = Vec::new();
        for texture in textures {
            // Some of it was given back before: what is left does not unpack.
            let Ok(made) = converted(texture, &source, None, unpacker) else { continue };
            let mut words = Words { source: &source, words: Vec::new(), textures: Vec::new(), page: 0 };
            if words.add(made, texture.pieces.end)?.iter().all(|(piece, bytes, lies)| freeing.is_held(*piece, bytes, *lies)) {
                to_free.extend(source.pieces[texture.pieces.clone()].iter().filter(|piece| piece.packing != 0));
            }
        }
        freeing.free(&to_free)
    })
}
