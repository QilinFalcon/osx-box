//! The levels of a texture as Metal keeps them (`graphics_layer::resources::tiles_of_metal`): the
//! memory the game brings them into is then the texture's own, and nobody copies them again.
//!
//! What the game asks memory for and reads it learns from the pack's index, so the index says the
//! new sizes (`converting` writes it). A texture in small blocks grows by steps, each a level
//! more. The index has for it, in its long number:
//!
//! - from bit 21 on, five bits a step: which of `STEP_SIZES` the step has;
//! - its threshold: the steps before it are whole sets, each in fresh memory with all smaller
//!   levels in it again; from it on a step is put behind what is there. In bits 51 and 52, and in
//!   the three lowest of the mode; 0 in the long number where every step is a whole set;
//! - from bit 53 on, the pages its memory has free at the front, so that the first step that is put
//!   behind begins at 64 KiB, which is what the game commits memory in.
//!
//! In Metal's layout several of the smallest levels are one tile. A step that brings only such has
//! no bytes then and must be before the threshold. The game keeps two bits of the threshold in
//! places, so 3 is the highest given.
//!
//! In large blocks (mode 0) the sizes are the console's library's and stay.
use crate::NotMade;
use crate::in_rows::{Part, without_loss};
use crate::texture_index::TextureOfAPack;
use graphics_layer::resources::tiled_levels::{TiledLayout, TiledMode};
use graphics_layer::resources::tiles_of_metal::TilesOfMetal;

const PAGE: u64 = 4 << 10;
const PAGES_OF_A_COMMIT: u64 = 16;
/// In KiB, by the number the index has for one (0x1465352f0 in the image).
const STEP_SIZES: [u64; 29] =
    [0, 4, 8, 12, 16, 20, 24, 28, 32, 44, 48, 64, 96, 128, 192, 256, 512, 1024, 2048, 4096, 88, 72, 320, 384, 576, 768, 1088, 1536, 2112];
const FIRST_BIT_OF_THE_STEPS: u32 = 21;
const BITS_OF_A_STEP: u32 = 5;
const MOST_STEPS: usize = 4;
const FIRST_BIT_OF_THE_THRESHOLD: u32 = 51;
const FIRST_BIT_OF_THE_PAGES_IN_FRONT: u32 = 53;
const HIGHEST_THRESHOLD: usize = 3;
const FIRST_BIT_OF_THE_MODE: u32 = 24;

#[derive(Debug, PartialEq, Eq)]
pub struct InTiles {
    /// As the index has to have it; where it begins is not changed.
    pub texture: TextureOfAPack,
    /// For each piece of before its bytes now, none where it is there no more.
    pub pieces: Vec<Vec<u8>>,
}

/// The texture with other sizes of its steps, in pages. Nothing where the index has no way to
/// say them.
fn with_steps(texture: &TextureOfAPack, page_counts: &[u64]) -> Option<TextureOfAPack> {
    if page_counts.len() > MOST_STEPS || page_counts.first() == Some(&0) {
        return None;
    }
    let mode = texture.bits(1, FIRST_BIT_OF_THE_MODE, 4) as usize;
    let behind_the_last_empty = page_counts.iter().rposition(|count| *count == 0).map_or(0, |step| step + 1);
    let threshold = mode.max(behind_the_last_empty);
    if threshold > HIGHEST_THRESHOLD {
        return None;
    }
    let behind_the_threshold = u64::MAX << (FIRST_BIT_OF_THE_PAGES_IN_FRONT + 4);
    let between = ((1 << FIRST_BIT_OF_THE_THRESHOLD) - 1) & !((1 << (FIRST_BIT_OF_THE_STEPS + BITS_OF_A_STEP * MOST_STEPS as u32)) - 1);
    let mut long = texture.long & (behind_the_threshold | between | ((1 << FIRST_BIT_OF_THE_STEPS) - 1));
    for (step, count) in (0..).zip(page_counts) {
        let number = STEP_SIZES.iter().position(|size| *size == count * PAGE >> 10)? as u64;
        long |= number << (FIRST_BIT_OF_THE_STEPS + BITS_OF_A_STEP * step);
    }
    if page_counts.len() > threshold {
        let whole: u64 = page_counts[..threshold].iter().sum();
        long |= (threshold as u64) << FIRST_BIT_OF_THE_THRESHOLD;
        long |= (whole.next_multiple_of(PAGES_OF_A_COMMIT) - whole) << FIRST_BIT_OF_THE_PAGES_IN_FRONT;
    }
    let second = texture.words[1] & !(0xf << FIRST_BIT_OF_THE_MODE) | (threshold as u32) << FIRST_BIT_OF_THE_MODE;
    Some(TextureOfAPack { words: [texture.words[0], second], long, ..*texture })
}

/// Nothing for a texture that Metal cannot have so, that the index cannot say, or whose blocks no
/// layout gives back whole.
pub fn in_tiles(texture: &TextureOfAPack, part: &Part, pieces: &[Vec<u8>]) -> Result<Option<InTiles>, NotMade> {
    let Some(of) = texture.flat().filter(|_| texture.bits(1, FIRST_BIT_OF_THE_MODE, 4) as usize <= HIGHEST_THRESHOLD) else { return Ok(None) };
    let (Ok(asked), Some(tiles)) = (TiledLayout::new(of), TilesOfMetal::new(of)) else { return Ok(None) };
    let blocks = pieces.concat();
    if asked.byte_count() != blocks.len() as u64 {
        return Ok(None);
    }
    let failed = |why| format!("{why:?}");
    let Some((lossless, rows)) = without_loss(part, &blocks).map_err(failed)? else { return Ok(None) };

    let (byte_counts, texture) = if of.mode == TiledMode::Blocks64KibDisplay {
        (pieces.iter().map(|piece| piece.len() as u64).collect::<Vec<_>>(), *texture)
    } else {
        let step_count = texture.level_steps();
        if step_count as usize != pieces.len() {
            return Ok(None);
        }
        let up_to = |step: u32| tiles.byte_count_from(step_count - 1 - step).expect("no more steps than levels");
        let byte_counts: Vec<_> = (0..step_count).map(|step| up_to(step) - step.checked_sub(1).map_or(0, up_to)).collect();
        let Some(texture) = with_steps(texture, &byte_counts.iter().map(|count| count / PAGE).collect::<Vec<_>>()) else { return Ok(None) };
        (byte_counts, texture)
    };
    let mut memory = vec![0; byte_counts.iter().sum::<u64>() as usize];
    for level in 0..of.level_count {
        let mut asked_for = vec![0; tiles.row_byte_count(level).expect("a level of the texture") as usize];
        asked.untile_level_of_a_layer(level, 0, &blocks, &mut asked_for).map_err(failed)?;
        // The index may name fewer levels than were laid out: the game must find these all the same.
        let Some(begins) = lossless.byte_offset_in_rows(level) else { return Ok(None) };
        if rows[begins as usize..].get(..asked_for.len()) != Some(&asked_for[..]) {
            return Ok(None);
        }
        tiles.put(level, &asked_for, &mut memory).ok_or("a level lies outside the texture")?;
    }
    let mut rest = &memory[..];
    let pieces = byte_counts.iter().map(|count| {
        let (this, behind) = rest.split_at(*count as usize);
        rest = behind;
        this.to_vec()
    });
    Ok(Some(InTiles { texture, pieces: pieces.collect() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::in_rows::parts;
    use graphics_layer::resources::tiled_levels::TiledDescription;

    const BC1: u32 = 71;

    /// A flat BC1 texture whose steps are `page_counts` long.
    fn texture(side: u32, tail: u32, threshold: usize, page_counts: &[u64]) -> TextureOfAPack {
        let second = page_counts.len() as u32 - 1 | BC1 << 3 | 2 << 20 | (threshold as u32) << FIRST_BIT_OF_THE_MODE;
        with_steps(&TextureOfAPack::of([side - 1 | (side - 1) << 14 | tail << 28, second], 77, 0), page_counts).unwrap()
    }

    #[test]
    fn the_index_says_the_steps_as_the_games_own_does() {
        // 1024 x 1024 of BC1, as the game's packs have it 33,102 times.
        let of = texture(1024, 6, 2, &[3, 8, 32, 128]);
        assert_eq!(of.long >> 41, 0b101_1000_0000_0000);
        assert_eq!([21, 26, 31, 36].map(|bit| STEP_SIZES[(of.long >> bit & 31) as usize]), [12, 32, 128, 512]);
        assert_eq!(of.begins, 77 << 12);
        // 256 x 256: every step is a whole set.
        assert_eq!(texture(256, 5, 2, &[3, 8]).long >> 41, 0);
    }

    #[test]
    fn a_step_without_bytes_lies_before_the_threshold() {
        let of = texture(1024, 6, 2, &[3, 8, 32, 128]);
        let raised = with_steps(&of, &[24, 0, 0, 64]).unwrap();
        assert_eq!((raised.bits(1, 24, 4), raised.long >> 51), (3, 3 | 8 << 2));
        assert_eq!(with_steps(&of, &[24, 0, 0, 0]), None);
        assert_eq!(with_steps(&of, &[40, 32]), None, "no number for that size");
    }

    #[test]
    fn every_level_is_found_again_where_metal_looks_for_it() {
        let of = texture(512, 5, 3, &[1, 2, 8, 32]);
        let description = TiledDescription { level_count: 8, ..of.flat().unwrap() };
        let layout = TiledLayout::new(description).unwrap();
        let mut blocks = vec![0; layout.byte_count() as usize];
        let rows = |level: u32| (0..layout.byte_count_in_rows(layout.level(level).unwrap()) as u32).map(|place| (place * 7 + level) as u8).collect::<Vec<_>>();
        (0..8).for_each(|level| layout.tile_level(level, &rows(level), &mut blocks).unwrap());
        let begins = [0, 1, 3, 11, 43].map(|page| page << 12);
        let pieces: Vec<_> = begins.windows(2).map(|ends| blocks[ends[0]..ends[1]].to_vec()).collect();
        let part = parts(&of, 0..4, &begins.map(|place| place as u64)).pop().unwrap();
        let made = in_tiles(&of, &part, &pieces).unwrap().unwrap();
        assert_eq!(made.pieces.iter().map(|piece| piece.len() >> 12).collect::<Vec<_>>(), [4, 0, 8, 32]);
        let (tiles, memory) = (TilesOfMetal::new(description).unwrap(), made.pieces.concat());
        for level in 0..8 {
            let mut back = rows(level);
            back.fill(0);
            tiles.take(level, &memory, &mut back).unwrap();
            assert!(back == rows(level), "level {level}");
        }
    }
}
