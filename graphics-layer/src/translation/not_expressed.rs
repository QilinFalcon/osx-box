//! State of a draw that the values of a Metal pass have no place for yet, and the depth
//! bounds, which Metal tests on GPUs that have the test and has no place for on the others.
//!
//! Each is checked against the value that changes nothing. A draw with any other value is not
//! drawn as the game means it, and says so with a value the recorder can count; nothing is
//! dropped in silence.
//!
//! Read in the game's flush of a draw: the depth bounds sent are zero to one unless the depth
//! state of the draw tests them (the reader gives none then); the shading rate sent is a base
//! rate in the low byte and two combiners in the sixteen bits above it; the mask is 64 bits,
//! all set when nothing is left out.
//!
//! **The mask is over a quad of two by two pixels, sixteen bits a pixel**, and not a mask of
//! the samples of one pixel, as this file took it to be until 24 Dec 2026. The game fades one
//! level of detail out and the next in with it, in patterns of one, two or three pixels of
//! the four. Metal has no such state: at one sample a pixel only the fragment program can
//! drop a pixel, so expressing it is shader work (docs/todo.md, Shaders). Until then a draw under
//! a mask that leaves a pixel out is drawn whole and counted here; the host draws it whole
//! too, so the comparison of passes does not see it.
use crate::pass::bound::BoundDrawState;
use graphics_layer_metal::render_pass::DepthBounds;

// WRITTEN DOWN, NOT DERIVED. The meaning of sga's shading rate word, not a place in the
// image: the lead's reading (SGA-LAYER-SPEC 46) and every rate seen in the running game is a
// base rate of zero, one shaded pixel for each pixel, with both combiners zero.
const SHADING_RATE_BITS: u32 = 0x00ff_ffff;
const BASE_RATE_BITS: u32 = 0x0000_00ff;
const EVERY_PIXEL_SHADED: u32 = 0;

// WRITTEN DOWN, NOT DERIVED. The meaning of the mask's bits, not a place in the image: read
// in the host's notes on the game's list function for it (a fact, no code taken), not yet
// witnessed in the game's own code by discovery.
const PIXELS_OF_A_QUAD: u32 = 4;
const MASK_BITS_A_PIXEL: u32 = 16;
const WIDEST_DEPTH_BOUNDS: [f32; 2] = [0.0, 1.0];

/// State of a draw that is not told to Metal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NotExpressed {
    /// Pixels where the depth stored lies outside these are not drawn, and the list does not
    /// test it.
    DepthBounds([f32; 2]),
    /// Fewer shaded pixels than pixels, or a rate from the primitive or from an image.
    ShadingRate { base: u8, combiners: u16 },
    /// Some pixels of a quad of two by two, or some of their samples, are not written.
    QuadMask(u64),
}

/// The kinds of [`NotExpressed`], to count by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum NotExpressedKind {
    DepthBounds,
    ShadingRate,
    QuadMask,
}

impl NotExpressed {
    pub fn kind(&self) -> NotExpressedKind {
        match self {
            NotExpressed::DepthBounds(_) => NotExpressedKind::DepthBounds,
            NotExpressed::ShadingRate { .. } => NotExpressedKind::ShadingRate,
            NotExpressed::QuadMask(_) => NotExpressedKind::QuadMask,
        }
    }
}

/// The bounds Metal tests for the game's: none tested is the test off, and so are bounds no
/// depth of a target lies outside of (every one lies from zero to one). Nothing for bounds
/// that are no number or whose least lies above their most.
pub fn depth_bounds_tested(bounds: Option<[f32; 2]>) -> Option<DepthBounds> {
    let Some([least, most]) = bounds else {
        return Some(DepthBounds::OFF);
    };
    let numbers = !least.is_nan() && !most.is_nan();
    numbers.then(|| DepthBounds::new(least.max(0.0), most.min(1.0))).flatten()
}

/// Depth bounds that cut nothing: every depth of a target lies from zero to one.
fn depth_bounds_not_expressed(bounds: Option<[f32; 2]>) -> Option<NotExpressed> {
    let bounds = bounds?;
    let [least, most] = bounds;
    // Written so that a bound that is no number counts as one that cuts.
    let cuts_nothing = least <= WIDEST_DEPTH_BOUNDS[0] && most >= WIDEST_DEPTH_BOUNDS[1];
    (!cuts_nothing).then_some(NotExpressed::DepthBounds(bounds))
}

fn shading_rate_not_expressed(shading_rate: u32) -> Option<NotExpressed> {
    let sent = shading_rate & SHADING_RATE_BITS;
    (sent != EVERY_PIXEL_SHADED).then_some(NotExpressed::ShadingRate {
        base: (sent & BASE_RATE_BITS) as u8,
        combiners: (sent >> BASE_RATE_BITS.count_ones()) as u16,
    })
}

/// `sample_count` is that of the targets of the pass, if the recorder knows it: of the bits of
/// each pixel only those of samples that exist count. Without it every bit has to be set.
fn quad_mask_not_expressed(quad_mask: u64, sample_count: Option<u32>) -> Option<NotExpressed> {
    let samples = sample_count.map_or(MASK_BITS_A_PIXEL, |count| count.min(MASK_BITS_A_PIXEL));
    let of_one_pixel = (1u64 << samples) - 1;
    let that_exist = (0..PIXELS_OF_A_QUAD).fold(0, |bits, pixel| bits | of_one_pixel << (pixel * MASK_BITS_A_PIXEL));
    (quad_mask & that_exist != that_exist).then_some(NotExpressed::QuadMask(quad_mask))
}

/// Everything of a draw's state that Metal is not told and that would change what is drawn.
pub fn not_expressed(state: &BoundDrawState, sample_count: Option<u32>) -> Vec<NotExpressed> {
    [
        depth_bounds_not_expressed(state.depth_bounds),
        shading_rate_not_expressed(state.shading_rate),
        quad_mask_not_expressed(state.quad_mask, sample_count),
    ]
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_depth_bounds_and_the_widest_ones_cut_nothing() {
        assert_eq!(depth_bounds_not_expressed(None), None);
        assert_eq!(depth_bounds_not_expressed(Some([0.0, 1.0])), None);
        assert_eq!(depth_bounds_not_expressed(Some([-1.0, 2.0])), None);
        assert_eq!(depth_bounds_not_expressed(Some([-0.0, f32::INFINITY])), None);
    }

    #[test]
    fn depth_bounds_that_cut_are_named_with_their_values() {
        for bounds in [[0.25, 1.0], [0.0, 0.5], [1.0, 0.0], [0.5, 0.5]] {
            assert_eq!(depth_bounds_not_expressed(Some(bounds)), Some(NotExpressed::DepthBounds(bounds)));
        }
    }

    #[test]
    fn depth_bounds_that_are_no_number_count_as_cutting() {
        for bounds in [[f32::NAN, 1.0], [0.0, f32::NAN]] {
            assert!(matches!(
                depth_bounds_not_expressed(Some(bounds)),
                Some(NotExpressed::DepthBounds(_))
            ));
        }
    }

    #[test]
    fn a_rate_of_every_pixel_is_expressed_whatever_the_bits_above_the_rate() {
        assert_eq!(shading_rate_not_expressed(0), None);
        assert_eq!(shading_rate_not_expressed(0xff00_0000), None);
    }

    #[test]
    fn another_rate_or_a_combiner_is_named() {
        assert_eq!(
            shading_rate_not_expressed(0x05),
            Some(NotExpressed::ShadingRate { base: 5, combiners: 0 })
        );
        assert_eq!(
            shading_rate_not_expressed(0xab00_0100),
            Some(NotExpressed::ShadingRate { base: 0, combiners: 1 })
        );
        assert_eq!(
            shading_rate_not_expressed(u32::MAX),
            Some(NotExpressed::ShadingRate {
                base: 0xff,
                combiners: 0xffff
            })
        );
    }

    #[test]
    fn a_mask_that_leaves_nothing_out_is_expressed() {
        assert_eq!(quad_mask_not_expressed(u64::MAX, None), None);
        assert_eq!(quad_mask_not_expressed(u64::MAX, Some(4)), None);
    }

    #[test]
    fn a_mask_that_leaves_a_pixel_of_the_quad_out_is_not_expressed() {
        // One sample a pixel: the first bit of each of the four pixels counts.
        const EVERY_PIXEL: u64 = 0x0001_0001_0001_0001;
        assert_eq!(quad_mask_not_expressed(EVERY_PIXEL, Some(1)), None);
        for pixels_left in [0x0001u64, 0x0001_0001, 0x0001_0001_0001, 0x0001_0000_0000_0000] {
            assert_eq!(
                quad_mask_not_expressed(pixels_left, Some(1)),
                Some(NotExpressed::QuadMask(pixels_left))
            );
        }
        // The first pixel whole and the others not is what a mask of samples would look like.
        assert_eq!(quad_mask_not_expressed(0xffff, Some(1)), Some(NotExpressed::QuadMask(0xffff)));
        assert_eq!(quad_mask_not_expressed(0, Some(1)), Some(NotExpressed::QuadMask(0)));
    }

    #[test]
    fn only_samples_that_exist_count_when_their_number_is_known() {
        const FOUR_SAMPLES_OF_EVERY_PIXEL: u64 = 0x000f_000f_000f_000f;
        assert_eq!(quad_mask_not_expressed(FOUR_SAMPLES_OF_EVERY_PIXEL, Some(4)), None);
        let one_sample_missing = FOUR_SAMPLES_OF_EVERY_PIXEL & !0b1000;
        assert_eq!(
            quad_mask_not_expressed(one_sample_missing, Some(4)),
            Some(NotExpressed::QuadMask(one_sample_missing))
        );
        // Targets without samples have nothing a mask could leave out.
        assert_eq!(quad_mask_not_expressed(0, Some(0)), None);
        // A pixel has sixteen bits, whatever number of samples is told.
        assert_eq!(quad_mask_not_expressed(u64::MAX, Some(u32::MAX)), None);
        assert_eq!(
            quad_mask_not_expressed(u64::MAX >> 1, Some(64)),
            Some(NotExpressed::QuadMask(u64::MAX >> 1))
        );
    }

    #[test]
    fn without_the_number_of_samples_every_bit_has_to_be_set() {
        assert_eq!(
            quad_mask_not_expressed(0xffff_ffff, None),
            Some(NotExpressed::QuadMask(0xffff_ffff))
        );
        assert_eq!(quad_mask_not_expressed(0, None), Some(NotExpressed::QuadMask(0)));
    }

    #[test]
    fn each_kind_can_be_counted() {
        let all = [
            NotExpressed::DepthBounds([0.1, 0.9]),
            NotExpressed::ShadingRate { base: 5, combiners: 0 },
            NotExpressed::QuadMask(1),
        ];
        assert_eq!(
            all.map(|one| one.kind()),
            [
                NotExpressedKind::DepthBounds,
                NotExpressedKind::ShadingRate,
                NotExpressedKind::QuadMask
            ]
        );
    }
}
