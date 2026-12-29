//! The words of the targets of a render pass (`crate::render_pass::PassTargets`), the first
//! command of a pass list, written and read back. `native/metal4_pass_encoder.h` holds the same
//! numbers for the native side; a test compares the two files.
//!
//! Reading checks what can be known without the host. Whether a texture exists and can be the
//! target the list makes of it, the native side checks.
use crate::render_pass::{
    AreaWithoutTargets, AtEnd, AtStart, ColourTarget, DepthTarget, MOST_COLOUR_TARGETS, MOST_SIDE_WITHOUT_TARGETS, PassTargets,
    TextureHandle, TexturePart,
};
use crate::words::{ListError, ListWriter, RawCommand};

pub(crate) const KIND_BEGIN_PASS: u64 = 10;
/// In place of the targets, for a pass that has none: width, height, samples.
pub(crate) const KIND_BEGIN_PASS_WITHOUT_TARGETS: u64 = 37;

/// Before the colour slots: the array length and the count of colour slots.
const TARGETS_LEADING_WORD_COUNT: usize = 2;
/// Whether the slot holds a target, texture, mip level, layer, at start, at end, four clear values.
const COLOUR_SLOT_WORD_COUNT: usize = 10;
/// Whether there is a depth target, texture, mip level, layer, depth at start, depth at end,
/// clear depth, whether it has stencil, stencil at start, stencil at end, clear stencil.
const DEPTH_WORD_COUNT: usize = 11;

const AT_START_UNDEFINED: u64 = 0;
const AT_START_KEPT: u64 = 1;
const AT_START_CLEARED: u64 = 2;
const AT_END_DISCARDED: u64 = 0;
const AT_END_STORED: u64 = 1;

fn at_end_word(at_end: AtEnd) -> u64 {
    match at_end {
        AtEnd::Discarded => AT_END_DISCARDED,
        AtEnd::Stored => AT_END_STORED,
    }
}

fn part_words(part: TexturePart) -> [u64; 3] {
    [part.texture.0, u64::from(part.mip_level), u64::from(part.layer)]
}

fn colour_slot_words(slot: Option<ColourTarget>) -> [u64; COLOUR_SLOT_WORD_COUNT] {
    let Some(target) = slot else {
        return [0; COLOUR_SLOT_WORD_COUNT];
    };
    let [texture, mip_level, layer] = part_words(target.part);
    let (at_start, clear) = match target.at_start {
        AtStart::Undefined => (AT_START_UNDEFINED, [0; 4]),
        AtStart::Kept => (AT_START_KEPT, [0; 4]),
        AtStart::Cleared(colour) => (AT_START_CLEARED, colour.map(f64::to_bits)),
    };
    let [red, green, blue, alpha] = clear;
    [
        1,
        texture,
        mip_level,
        layer,
        at_start,
        at_end_word(target.at_end),
        red,
        green,
        blue,
        alpha,
    ]
}

fn depth_words(depth: Option<DepthTarget>) -> [u64; DEPTH_WORD_COUNT] {
    let Some(target) = depth else {
        return [0; DEPTH_WORD_COUNT];
    };
    let [texture, mip_level, layer] = part_words(target.part);
    let (depth_at_start, clear_depth) = match target.depth_at_start {
        AtStart::Undefined => (AT_START_UNDEFINED, 0),
        AtStart::Kept => (AT_START_KEPT, 0),
        AtStart::Cleared(depth) => (AT_START_CLEARED, depth.to_bits()),
    };
    let stencil_words = match target.stencil {
        None => [0; 4],
        Some((AtStart::Undefined, at_end)) => [1, AT_START_UNDEFINED, at_end_word(at_end), 0],
        Some((AtStart::Kept, at_end)) => [1, AT_START_KEPT, at_end_word(at_end), 0],
        Some((AtStart::Cleared(stencil), at_end)) => [1, AT_START_CLEARED, at_end_word(at_end), u64::from(stencil)],
    };
    let [has_stencil, stencil_at_start, stencil_at_end, clear_stencil] = stencil_words;
    let depth_at_end = at_end_word(target.depth_at_end);
    [
        1,
        texture,
        mip_level,
        layer,
        depth_at_start,
        depth_at_end,
        clear_depth,
        has_stencil,
        stencil_at_start,
        stencil_at_end,
        clear_stencil,
    ]
}

fn operands_of(targets: &PassTargets) -> Vec<u64> {
    let mut operands = vec![u64::from(targets.array_length), targets.colours.len() as u64];
    for slot in &targets.colours {
        operands.extend(colour_slot_words(*slot));
    }
    operands.extend(depth_words(targets.depth));
    operands
}

/// Appends the targets of a pass, the first command of a pass list.
pub(crate) fn write_targets(writer: &mut ListWriter, targets: &PassTargets) {
    writer.push_command(KIND_BEGIN_PASS, &operands_of(targets));
}

/// Writes `targets` over the targets a pass list began with. Whether it was done: only over
/// targets of as many colour slots.
pub(crate) fn write_targets_again(writer: &mut ListWriter, targets: &PassTargets) -> bool {
    writer.write_over_the_first_command(KIND_BEGIN_PASS, &operands_of(targets))
}

/// Appends the area of a pass without targets, the first command of its list.
pub(crate) fn write_area_without_targets(writer: &mut ListWriter, area: AreaWithoutTargets) {
    let operands = [area.width, area.height, area.sample_count].map(u64::from);
    writer.push_command(KIND_BEGIN_PASS_WITHOUT_TARGETS, &operands);
}

/// Refuses an area without a pixel or beyond what a pass may have, and a count of samples
/// that is none of Metal's (whether the device has it, the native side asks).
pub(crate) fn read_area_without_targets(raw: &RawCommand) -> Result<AreaWithoutTargets, ListError> {
    let [width, height, sample_count] = raw.operands else {
        return Err(raw.wrong_operand_count());
    };
    let side = |word: &u64| match raw.count(*word)? {
        side if (1..=MOST_SIDE_WITHOUT_TARGETS).contains(&side) => Ok(side),
        _ => raw.refuse(),
    };
    let sample_count = match raw.count(*sample_count)? {
        count @ (1 | 2 | 4 | 8) => count,
        _ => return raw.refuse(),
    };
    Ok(AreaWithoutTargets {
        width: side(width)?,
        height: side(height)?,
        sample_count,
    })
}

fn read_at_end(raw: &RawCommand, word: u64) -> Result<AtEnd, ListError> {
    match word {
        AT_END_DISCARDED => Ok(AtEnd::Discarded),
        AT_END_STORED => Ok(AtEnd::Stored),
        _ => raw.refuse(),
    }
}

/// What a target holds at the start; `cleared` reads the clear words, which are zero
/// unless the target is cleared.
fn read_at_start<Cleared>(
    raw: &RawCommand,
    word: u64,
    clear_words: &[u64],
    cleared: impl FnOnce() -> Result<Cleared, ListError>,
) -> Result<AtStart<Cleared>, ListError> {
    match word {
        AT_START_UNDEFINED => raw.unused(clear_words).map(|()| AtStart::Undefined),
        AT_START_KEPT => raw.unused(clear_words).map(|()| AtStart::Kept),
        AT_START_CLEARED => cleared().map(AtStart::Cleared),
        _ => raw.refuse(),
    }
}

fn read_part(raw: &RawCommand, texture: u64, mip_level: u64, layer: u64) -> Result<TexturePart, ListError> {
    Ok(TexturePart {
        texture: TextureHandle(texture),
        mip_level: raw.count(mip_level)?,
        layer: raw.count(layer)?,
    })
}

fn read_colour_slot(raw: &RawCommand, words: &[u64; COLOUR_SLOT_WORD_COUNT]) -> Result<Option<ColourTarget>, ListError> {
    let [present, texture, mip_level, layer, at_start, at_end, clear @ ..] = words;
    if !raw.flag(*present)? {
        return raw.unused(&words[1..]).map(|()| None);
    }
    let clear_colour = || {
        let colour = clear.map(f64::from_bits);
        if colour.iter().any(|channel| channel.is_nan()) {
            return raw.refuse();
        }
        Ok(colour)
    };
    Ok(Some(ColourTarget {
        part: read_part(raw, *texture, *mip_level, *layer)?,
        at_start: read_at_start(raw, *at_start, clear, clear_colour)?,
        at_end: read_at_end(raw, *at_end)?,
    }))
}

fn read_depth(raw: &RawCommand, words: &[u64]) -> Result<Option<DepthTarget>, ListError> {
    let [
        present,
        texture,
        mip_level,
        layer,
        depth_at_start,
        depth_at_end,
        clear_depth,
        stencil_words @ ..,
    ] = words
    else {
        return raw.refuse();
    };
    if !raw.flag(*present)? {
        return raw.unused(&words[1..]).map(|()| None);
    }
    let [has_stencil, stencil_at_start, stencil_at_end, clear_stencil] = stencil_words else {
        return raw.refuse();
    };
    let cleared_depth = || {
        let depth = f64::from_bits(*clear_depth);
        if (0.0..=1.0).contains(&depth) { Ok(depth) } else { raw.refuse() }
    };
    let stencil = if raw.flag(*has_stencil)? {
        let cleared_stencil = || raw.count(*clear_stencil);
        let at_start = read_at_start(raw, *stencil_at_start, std::slice::from_ref(clear_stencil), cleared_stencil)?;
        Some((at_start, read_at_end(raw, *stencil_at_end)?))
    } else {
        raw.unused(&stencil_words[1..])?;
        None
    };
    Ok(Some(DepthTarget {
        part: read_part(raw, *texture, *mip_level, *layer)?,
        depth_at_start: read_at_start(raw, *depth_at_start, std::slice::from_ref(clear_depth), cleared_depth)?,
        depth_at_end: read_at_end(raw, *depth_at_end)?,
        stencil,
    }))
}

/// The targets of a pass from the words of the command that begins it.
pub(crate) fn read_targets(raw: &RawCommand) -> Result<PassTargets, ListError> {
    let [array_length, colour_slot_count, slots_and_depth @ ..] = raw.operands else {
        return Err(raw.wrong_operand_count());
    };
    let colour_slot_count = usize::try_from(*colour_slot_count)
        .ok()
        .filter(|count| *count <= MOST_COLOUR_TARGETS)
        .ok_or(raw.bad_operand())?;
    let colour_word_count = colour_slot_count * COLOUR_SLOT_WORD_COUNT;
    if raw.operands.len() != TARGETS_LEADING_WORD_COUNT + colour_word_count + DEPTH_WORD_COUNT {
        return Err(raw.wrong_operand_count());
    }
    let (colour_words, depth_words) = slots_and_depth.split_at(colour_word_count);
    let colours = colour_words
        .as_chunks::<COLOUR_SLOT_WORD_COUNT>()
        .0
        .iter()
        .map(|slot| read_colour_slot(raw, slot))
        .collect::<Result<Vec<_>, _>>()?;
    let targets = PassTargets {
        colours,
        depth: read_depth(raw, depth_words)?,
        array_length: raw.count(*array_length)?,
    };
    let parts = targets
        .colours
        .iter()
        .flatten()
        .map(|colour| colour.part)
        .chain(targets.depth.map(|depth| depth.part));
    let part_count = parts.clone().count();
    let layered_with_a_named_layer = targets.array_length != 0 && parts.clone().any(|part| part.layer != 0);
    if part_count == 0 || layered_with_a_named_layer {
        return raw.refuse();
    }
    Ok(targets)
}
