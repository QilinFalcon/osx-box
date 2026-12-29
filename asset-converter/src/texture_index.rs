//! The index of the textures in a texture pack of the game: behind the words of the pieces, at
//! the next 256 bytes. A header of 16 bytes (`ETPF`, a version, the count of textures), then 16
//! bytes a texture, then their names. Every texture begins with a piece of the pack.
use graphics_layer::resources::tiled_levels::{TiledDescription, TiledLayout, TiledMode};
use std::fs::File;
use std::io;
use std::os::unix::fs::FileExt;

pub const HEADER_BYTE_COUNT: usize = 16;
pub const TEXTURE_BYTE_COUNT: usize = 16;
const FLAT: u32 = 2;
const FLAT_IN_LAYERS: u32 = 10;
const CUBE: u32 = 4;
/// Of the index's number for how a texture lies: every step of its streaming is a whole texture
/// of its own, from the smallest levels up to those of the step.
const EVERY_STEP_IS_WHOLE: u32 = 8;
const LARGE_BLOCK: u64 = 64 << 10;
/// In pages of 4 KiB.
pub const PAGE_IT_BEGINS_AT: u64 = 0x1f_ffff;

/// A texture as the index says it, two words and a long one, the last with where it begins.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureOfAPack {
    pub words: [u32; 2],
    pub long: u64,
    /// Its place in the index, which is not in the order of the pack.
    pub number: usize,
    /// In the pack unpacked.
    pub begins: u64,
}

/// The bytes of an element and the texels along one, for the DXGI numbers the packs use.
fn element_of(format: u32) -> Option<(u32, u32)> {
    Some(match format {
        70..=72 | 79..=81 => (8, 4),
        73..=78 | 82..=84 | 94..=99 => (16, 4),
        1..=4 => (16, 1),
        9..=22 => (8, 1),
        23..=47 | 67 | 87..=93 => (4, 1),
        48..=59 | 85 | 86 | 115 => (2, 1),
        60..=65 => (1, 1),
        _ => return None,
    })
}

impl TextureOfAPack {
    pub fn of(words: [u32; 2], long: u64, number: usize) -> Self {
        Self { words, long, number, begins: (long & PAGE_IT_BEGINS_AT) * 4096 }
    }

    /// A flat texture as the game asks for it, with the levels it has there. Nothing for any other.
    pub fn flat(&self) -> Option<TiledDescription> {
        let is_flat = self.bits(1, 20, 4) == FLAT && self.layer_count() == 1;
        let (element_byte_count, texels_along_an_element) = element_of(self.bits(1, 3, 7)).filter(|_| is_flat)?;
        let (width, height) = (self.bits(0, 0, 14) + 1, self.bits(0, 14, 14) + 1);
        let level_count = self.bits(0, 28, 4) + self.bits(1, 0, 3);
        Some(TiledDescription { width, height, level_count, element_byte_count, texels_along_an_element, mode: self.mode() })
    }

    fn mode(&self) -> TiledMode {
        if self.bits(1, 24, 4) == 0 { TiledMode::Blocks64KibDisplay } else { TiledMode::Blocks4KibStandard }
    }

    pub fn bits(&self, word: usize, first: u32, count: u32) -> u32 {
        self.words[word] >> first & ((1 << count) - 1)
    }

    pub fn layer_count(&self) -> u32 {
        self.bits(1, 10, 10) + 1
    }

    /// The game brings the smallest levels first, then one more level at each step.
    pub fn step_count(&self) -> u32 {
        self.bits(1, 0, 3) + 1
    }

    /// The same of a flat texture with a level a step: it has no step for small levels it does not
    /// name.
    pub fn level_steps(&self) -> u32 {
        self.bits(1, 0, 3) + u32::from(self.bits(0, 28, 4) != 0)
    }

    pub fn every_step_is_whole(&self) -> bool {
        self.bits(1, 24, 4) & EVERY_STEP_IS_WHOLE != 0
    }

    /// The texture its levels up to `step` are.
    pub fn at_step(&self, step: u32) -> Self {
        let smaller = self.step_count() - 1 - step;
        let side = |first| ((self.bits(0, first, 14) + 1) >> smaller).max(1) - 1;
        let first_word = side(0) | side(14) << 14 | self.words[0] & 0xf << 28;
        Self { words: [first_word, self.words[1]], ..*self }
    }

    /// The ways its levels can lie that leave less than a large block of `byte_count` over, the
    /// one with the most levels first: whole steps are filled up to one. The index's count of
    /// levels is no help: it is too low for many textures and too high for some. None for volumes.
    pub fn layouts(&self, byte_count: u64) -> Vec<TiledLayout> {
        let mode = self.mode();
        let most_left_over = if self.every_step_is_whole() { LARGE_BLOCK - 1 } else { 0 };
        let element = element_of(self.bits(1, 3, 7)).filter(|_| [FLAT, FLAT_IN_LAYERS, CUBE].contains(&self.bits(1, 20, 4)));
        let Some((element_byte_count, texels_along_an_element)) = element else { return Vec::new() };
        let (width, height) = (self.bits(0, 0, 14) + 1, self.bits(0, 14, 14) + 1);
        let most = u32::BITS - width.max(height).leading_zeros();
        let of = |level_count| TiledDescription { width, height, level_count, element_byte_count, texels_along_an_element, mode };
        let layouts = (1..=most).rev().filter_map(|level_count| TiledLayout::new(of(level_count)).ok());
        let left_over = |layout: &TiledLayout| byte_count.checked_sub(layout.byte_count() * u64::from(self.layer_count()));
        layouts.filter(|layout| left_over(layout).is_some_and(|bytes| bytes <= most_left_over)).collect()
    }
}

pub fn read(file: &File, at: u64) -> io::Result<Vec<TextureOfAPack>> {
    let mut header = [0; HEADER_BYTE_COUNT];
    file.read_exact_at(&mut header, at)?;
    if !header.starts_with(b"ETPF") {
        return Err(io::Error::new(io::ErrorKind::InvalidData, "the texture pack has no index of its textures"));
    }
    let count = u32::from_le_bytes(header[8..12].try_into().expect("four bytes"));
    let mut bytes = vec![0; count as usize * TEXTURE_BYTE_COUNT];
    file.read_exact_at(&mut bytes, at + HEADER_BYTE_COUNT as u64)?;
    let textures = bytes.chunks_exact(TEXTURE_BYTE_COUNT).enumerate().map(|(number, bytes)| {
        let word = |at: usize| u32::from_le_bytes(bytes[at..at + 4].try_into().expect("four bytes"));
        TextureOfAPack::of([word(0), word(4)], u64::from(word(12)) << 32 | u64::from(word(8)), number)
    });
    let mut textures: Vec<_> = textures.collect();
    textures.sort_by_key(|texture| texture.begins);
    Ok(textures)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texture(width: u32, height: u32, level_count: u32, format: u32, layer_count: u32, mode: u32) -> TextureOfAPack {
        let first = (width - 1) | (height - 1) << 14 | (level_count - 1) << 28;
        TextureOfAPack::of([first, format << 3 | (layer_count - 1) << 10 | FLAT << 20 | mode << 24], 0, 0)
    }

    #[test]
    fn the_layouts_are_those_that_fill_the_bytes() {
        let counts = |texture: TextureOfAPack, byte_count| {
            texture.layouts(byte_count).iter().map(|layout| layout.description().level_count).collect::<Vec<_>>()
        };
        // 1024 x 1024 of BC7 in large blocks: 16 blocks, 4, 1 and the tail.
        assert_eq!(counts(texture(1024, 1024, 7, 98, 1, 0), 22 << 16), (4..=11).rev().collect::<Vec<_>>());
        // Small blocks: with one level 256 of them, with two also 64.
        let of = texture(1024, 1024, 1, 98, 1, 1);
        assert_eq!([256, 256 + 64, 255].map(|blocks| counts(of, blocks << 12)), [vec![1], vec![2], vec![]]);
        assert_eq!(counts(texture(1024, 1024, 1, 98, 3, 1), 3 * 256 << 12), [1]);
        // One block, whether it is a tail or one level alone, which lie apart in it.
        assert_eq!(counts(texture(16, 16, 2, 28, 1, 1), 1 << 12), [5, 4, 3, 2, 1]);
    }

    #[test]
    fn a_step_of_a_cube_is_a_cube_of_its_own_filled_up_to_a_large_block() {
        // 512 x 512 of BC1 in four steps: 6, 18, 66 and 258 small blocks, the last two filled up.
        let mut cube = texture(512, 512, 8, 72, 6, 12);
        cube.words[1] |= 3;
        assert!(cube.every_step_is_whole() && cube.step_count() == 4);
        let sizes = [6, 18, 80, 272].into_iter().enumerate().map(|(step, blocks)| {
            let layouts = cube.at_step(step as u32).layouts(blocks << 12);
            let whole = layouts.first().unwrap();
            (whole.description().width, whole.byte_count() * 6 >> 12)
        });
        assert_eq!(sizes.collect::<Vec<_>>(), [(64, 6), (128, 18), (256, 66), (512, 258)]);
    }
}
