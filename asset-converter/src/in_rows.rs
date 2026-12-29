//! The levels of a texture in rows, as Metal copies them: for those Metal cannot read where they
//! lie (`in_tiles`). The console's blocks are undone once and ahead of time. Each level stays inside the bytes its
//! blocks had (`TiledLayout::byte_offset_in_rows`), so the game asks for the same pieces.
//!
//! A pack has a texture by the steps the game brings it in: first the smallest levels of every
//! layer, then the next level of every layer. Of some cubes each step is a whole cube: every level
//! is there again in all later steps, which shows that the layout is theirs. What lies between
//! their levels is what the maker's memory held, no level of the game's, and is not kept.
//!
//! A texture no layout gives back whole is kept as the file has it, and the pack says so of its
//! pieces (`Lies`): the volumes.
use crate::NotMade;
use crate::texture_index::TextureOfAPack;
use graphics_layer::resources::tiled_levels::{NotUntiled, TiledLayout};
use std::ops::Range;

pub struct Part {
    layouts: Vec<TiledLayout>,
    layer_count: u32,
    /// Layer after layer, the smallest levels first.
    pieces: Vec<usize>,
}

/// Each level of each layer: its number, where it begins in the texture in rows, its bytes.
fn levels(layout: &TiledLayout, layer_count: u32) -> impl Iterator<Item = (u32, u32, usize, usize)> + '_ {
    (0..layer_count).flat_map(move |layer| {
        (0..layout.description().level_count).map(move |level| {
            let of = layout.level(level).expect("a level of the layout");
            let begins = u64::from(layer) * layout.byte_count() + layout.byte_offset_in_rows(level).expect("a level of the layout");
            (layer, level, begins as usize, layout.byte_count_in_rows(of) as usize)
        })
    })
}

fn in_rows(layout: &TiledLayout, layer_count: u32, blocks: &[u8]) -> Result<Vec<u8>, NotUntiled> {
    let mut rows = vec![0; blocks.len()];
    for (layer, level, begins, byte_count) in levels(layout, layer_count) {
        layout.untile_level_of_a_layer(level, layer, blocks, &mut rows[begins..begins + byte_count])?;
    }
    Ok(rows)
}

/// `between`: the element everywhere no level lies.
fn in_blocks(layout: &TiledLayout, layer_count: u32, rows: &[u8], between: &[u8]) -> Result<Vec<u8>, NotUntiled> {
    let mut blocks: Vec<u8> = between.iter().copied().cycle().take(rows.len()).collect();
    for (layer, level, begins, byte_count) in levels(layout, layer_count) {
        let layer = layer as usize * layout.byte_count() as usize;
        layout.tile_level(level, &rows[begins..begins + byte_count], &mut blocks[layer..])?;
    }
    Ok(blocks)
}

/// The first element `layout` puts in no level that is not zero.
fn element_between(layout: &TiledLayout, with_zeros: &[u8], blocks: &[u8]) -> Option<Vec<u8>> {
    let byte_count = layout.description().element_byte_count as usize;
    let mut pairs = blocks.chunks_exact(byte_count).zip(with_zeros.chunks_exact(byte_count));
    pairs.find(|(is, made)| is != made).map(|(is, _)| is.to_vec())
}

/// The texture in rows, by the first layout that gives every byte back: a wrong one leaves out
/// texels. Between the levels are zeros, or in some textures one other element over and over,
/// which counts only where no layout does with zeros. Nothing where none gives all back.
pub fn without_loss<'a>(part: &'a Part, blocks: &[u8]) -> Result<Option<(&'a TiledLayout, Vec<u8>)>, NotUntiled> {
    let mut not_with_zeros = Vec::new();
    for layout in &part.layouts {
        let rows = in_rows(layout, part.layer_count, blocks)?;
        let with_zeros = in_blocks(layout, part.layer_count, &rows, &[0])?;
        match element_between(layout, &with_zeros, blocks) {
            None => return Ok(Some((layout, rows))),
            Some(between) => not_with_zeros.push((layout, rows, between)),
        }
    }
    for (layout, rows, between) in not_with_zeros {
        if in_blocks(layout, part.layer_count, &rows, &between)? == blocks {
            return Ok(Some((layout, rows)));
        }
    }
    Ok(None)
}

/// Every step of a texture in rows, if the largest level of each is the second of the next, in
/// every layer.
fn steps_that_repeat(steps: &[Part], blocks: &[Vec<u8>]) -> Result<Option<Vec<Vec<u8>>>, NotUntiled> {
    let mut all: Vec<Vec<u8>> = Vec::new();
    let mut largest_before = None;
    for (step, blocks) in steps.iter().zip(blocks) {
        let Some(layout) = step.layouts.first() else { return Ok(None) };
        let rows = in_rows(layout, step.layer_count, blocks)?;
        let every = |wanted: u32| levels(layout, step.layer_count).filter(move |(_, level, ..)| *level == wanted).flat_map(|(.., begins, byte_count)| rows[begins..begins + byte_count].iter().copied()).collect::<Vec<u8>>();
        if largest_before.replace(every(0)).is_some_and(|before| before != every(1)) {
            return Ok(None);
        }
        all.push(rows);
    }
    Ok(Some(all))
}

/// The parts of a texture that are put into rows each for itself. In the pack the `pieces` of a
/// step lie layer after layer.
pub fn parts(texture: &TextureOfAPack, pieces: Range<usize>, begins: &[u64]) -> Vec<Part> {
    let bytes_of = |pieces: &Range<usize>| begins[pieces.end] - begins[pieces.start];
    let (step_count, layer_count) = (texture.step_count() as usize, texture.layer_count());
    if texture.every_step_is_whole() && pieces.len() == step_count {
        let steps = pieces.enumerate().map(|(step, piece)| Part {
            layouts: texture.at_step(step as u32).layouts(bytes_of(&(piece..piece + 1))),
            layer_count,
            pieces: vec![piece],
        });
        return steps.collect();
    }
    let layouts = texture.layouts(bytes_of(&pieces));
    let layer_after_layer = if pieces.len() == step_count * layer_count as usize {
        (0..layer_count as usize).flat_map(|layer| pieces.clone().skip(layer).step_by(layer_count as usize)).collect()
    } else {
        pieces.collect()
    };
    vec![Part { layouts, layer_count, pieces: layer_after_layer }]
}

/// Each piece of `parts` in rows, from `blocks` by the piece's number. Nothing for a texture no
/// layout gives back whole.
pub fn pieces_in_rows(parts: &[Part], blocks: impl Fn(usize) -> Vec<u8>) -> Result<Option<Vec<(usize, Vec<u8>)>>, NotMade> {
    let of_the_parts: Vec<Vec<u8>> = parts.iter().map(|part| part.pieces.iter().flat_map(|piece| blocks(*piece)).collect()).collect();
    let rows = match parts {
        [part] => without_loss(part, &of_the_parts[0]).map(|found| found.map(|(_, rows)| vec![rows])),
        steps => steps_that_repeat(steps, &of_the_parts),
    };
    let Some(rows) = rows.map_err(|why| format!("{why:?}"))? else { return Ok(None) };
    let rows = rows.concat();
    let mut rest = &rows[..];
    let pieces = parts.iter().flat_map(|part| &part.pieces).map(|piece| {
        let (this, behind) = rest.split_at(blocks(*piece).len());
        rest = behind;
        (*piece, this.to_vec())
    });
    Ok(Some(pieces.collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use graphics_layer::resources::tiled_levels::{TiledDescription, TiledMode};

    fn layout() -> TiledLayout {
        let (mode, texels_along_an_element) = (TiledMode::Blocks4KibStandard, 4);
        TiledLayout::new(TiledDescription { width: 128, height: 128, level_count: 8, element_byte_count: 16, texels_along_an_element, mode }).unwrap()
    }

    /// Two layers in rows, no two elements alike, and in blocks with `between` where no level lies.
    fn in_both(between: &[u8]) -> (Part, Vec<u8>, Vec<u8>) {
        let texture = Part { layouts: vec![layout()], layer_count: 2, pieces: Vec::new() };
        let numbers: Vec<u8> = (1..=2 * layout().byte_count() as u128 / 16).flat_map(|number| (number * 0x1_0001_0001).to_le_bytes()).collect();
        let rows = in_rows(&layout(), 2, &numbers).unwrap();
        let blocks = in_blocks(&layout(), 2, &rows, between).unwrap();
        (texture, rows, blocks)
    }

    #[test]
    fn what_lies_between_the_levels_may_be_one_element_over_and_over_and_no_texels() {
        let mut one = [0; 16];
        one[0] = 1;
        for between in [&[0][..], &one] {
            let (texture, rows, mut blocks) = in_both(between);
            assert!(without_loss(&texture, &blocks).unwrap() == Some((&layout(), rows)));
            // The tail of the first layer: one byte that no level holds and that is not like the rest.
            let place = (0..4096).step_by(16).rfind(|place| blocks[*place..place + 16] == *between.repeat(16 / between.len())).unwrap();
            blocks[place + 5] = 9;
            assert_eq!(without_loss(&texture, &blocks).unwrap(), None);
        }
    }

    #[test]
    fn a_step_lies_layer_after_layer_in_the_pack_and_a_texture_step_after_step() {
        // Three layers in two steps, and a cube in two whole ones.
        let [layers, cube] = [TextureOfAPack::of([255 | 255 << 14, 1 | 98 << 3 | 2 << 10 | 10 << 20], 0, 0), TextureOfAPack::of([63 | 63 << 14, 1 | 98 << 3 | 5 << 10 | 4 << 20 | 10 << 24], 0, 0)];
        let begins: Vec<u64> = (0..=6).map(|piece| piece << 16).collect();
        let pieces_of = |parts: Vec<Part>| parts.into_iter().map(|part| part.pieces).collect::<Vec<_>>();
        let of_the_layers = parts(&layers, 0..6, &begins);
        assert_eq!(of_the_layers[0].layouts[0].byte_count(), 2 << 16);
        assert_eq!(pieces_of(of_the_layers), [[0, 3, 1, 4, 2, 5]]);
        let of_the_cube = parts(&cube, 0..2, &[0, 6 << 12, 18 << 12]);
        assert_eq!(of_the_cube.iter().map(|part| part.layouts[0].description().width).collect::<Vec<_>>(), [32, 64]);
        assert_eq!(pieces_of(of_the_cube), [[0], [1]]);
    }

    #[test]
    fn whole_steps_count_where_each_has_the_one_before_in_it_whatever_lies_between() {
        let of = |width| {
            let (mode, texels_along_an_element) = (TiledMode::Blocks4KibStandard, 4);
            TiledLayout::new(TiledDescription { width, height: width, level_count: width.ilog2() + 1, element_byte_count: 16, texels_along_an_element, mode }).unwrap()
        };
        let part = |width| Part { layouts: vec![of(width)], layer_count: 2, pieces: Vec::new() };
        // The larger step, and the smaller one with its levels from the second on; both between noise.
        let large: Vec<u8> = (0..2 * of(128).byte_count() as u32).map(|place| (place.wrapping_mul(2_654_435_761) >> 11) as u8).collect();
        let mut small = vec![7; 2 * of(64).byte_count() as usize];
        for (layer, level, _, byte_count) in levels(&of(64), 2) {
            let mut rows = vec![0; byte_count];
            of(128).untile_level_of_a_layer(level + 1, layer, &large, &mut rows).unwrap();
            of(64).tile_level(level, &rows, &mut small[layer as usize * of(64).byte_count() as usize..]).unwrap();
        }
        let steps = [part(64), part(128)];
        let rows = steps_that_repeat(&steps, &[small.clone(), large.clone()]).unwrap().unwrap();
        assert!(rows == [in_rows(&of(64), 2, &small).unwrap(), in_rows(&of(128), 2, &large).unwrap()]);
        let of_the_second_layer = of(64).byte_count() as usize + of(64).byte_offset_of(of(64).level(0).unwrap(), 3, 3) as usize;
        small[of_the_second_layer] ^= 1;
        assert_eq!(steps_that_repeat(&steps, &[small, large]).unwrap(), None);
    }
}
