//! A clear of the game as passes of the layer's own, without a draw: for every target the
//! clear reaches one pass that clears it when it starts, stores it when it ends, and attaches
//! nothing else. One pass a target, so that no target's pass depends on what the others are
//! (their extents, their sample counts).
//!
//! This is the clear that runs alone, where the game ran it
//! (`crate::translation::target_actions::clear_alone`); a clear that may be the start of the
//! pass after it needs no list of its own (`clear_at_start` there).
//!
//! In: the targets the clear reaches (`crate::resources::clear::cleared_targets`) and what
//! the caller read of each: its texture, whether the texture has a stencil plane, and the
//! value the resource was made with (`crate::resources::tracking::clear_value`). Out: the
//! targets to ask a pass for, and from them the finished pass (`RenderRun`).
//!
//! A plane of the depth target the clear does not reach is kept. A view of several layers is
//! refused: the game clears every layer of it, and that the start of a layered Metal pass
//! clears every layer is not shown here.
use super::bound::{BoundDepthTarget, BoundTarget, BoundTargets, ReadOnlyPlanes};
use super::render_run::{ColourFacts, DepthFacts, FinishedPass, RenderRun, TargetsAsked, TargetsRefused, TextureOfATarget};
use crate::resources::clear::ClearedTargets;
use crate::resources::parts::{NamedParts, named_parts};
use crate::resources::tracking::ClearValue;
use graphics_layer_metal::render_pass::{AtEnd, AtStart, PassTargets};

/// The planes of a target a clear reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClearedPlanes {
    Colour,
    /// At least one of the two.
    Depth {
        depth: bool,
        stencil: bool,
    },
}

/// One target a clear reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ClearOfATarget {
    pub target: BoundTarget,
    pub planes: ClearedPlanes,
}

/// The clears of single targets a clear of the game is, in the game's order: the colour
/// targets by slot, then the depth target.
pub fn clears_of_single_targets(cleared: &ClearedTargets) -> Vec<ClearOfATarget> {
    let colours = cleared.colours.iter().map(|colour| ClearOfATarget {
        target: colour.target,
        planes: ClearedPlanes::Colour,
    });
    let depth = cleared.depth.iter().map(|depth| ClearOfATarget {
        target: depth.target,
        planes: ClearedPlanes::Depth {
            depth: depth.depth,
            stencil: depth.stencil,
        },
    });
    colours.chain(depth).collect()
}

/// What the caller read of a target a clear reaches.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClearedTexture {
    pub texture: TextureOfATarget,
    pub has_stencil_plane: bool,
    pub sample_count: u32,
    /// Nothing for a resource that was not made as a target.
    pub value: Option<ClearValue>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearNotMade {
    NoClearValue,
    ViewOfSeveralLayers,
    Targets(TargetsRefused),
}

impl ClearNotMade {
    pub const COUNT_NAMES: [&'static str; 3] = [
        "no pass: no clear value read for the resource",
        "no pass: the view names several layers",
        "no pass: the targets are refused",
    ];

    pub fn count_index(self) -> usize {
        match self {
            ClearNotMade::NoClearValue => 0,
            ClearNotMade::ViewOfSeveralLayers => 1,
            ClearNotMade::Targets(_) => 2,
        }
    }
}

fn names_several_layers(target: &BoundTarget, texture: TextureOfATarget) -> bool {
    match named_parts(target.parts) {
        NamedParts::Everything => texture.layer_count > 1,
        NamedParts::Block(block) => block.layer_count > 1,
    }
}

const STORED: AtEnd = AtEnd::Stored;

fn cleared_if<Value>(reached: bool, value: Value) -> AtStart<Value> {
    match reached {
        true => AtStart::Cleared(value),
        false => AtStart::Kept,
    }
}

/// The targets of the pass that is `clear`: its one target, in the first colour slot or as
/// the depth target.
pub fn targets_of_a_clear(clear: &ClearOfATarget, read: ClearedTexture) -> Result<TargetsAsked, ClearNotMade> {
    if names_several_layers(&clear.target, read.texture) {
        return Err(ClearNotMade::ViewOfSeveralLayers);
    }
    let value = read.value.ok_or(ClearNotMade::NoClearValue)?;
    let (colours, bound_colours, depth, bound_depth) = match clear.planes {
        ClearedPlanes::Colour => {
            let facts = ColourFacts {
                texture: read.texture,
                at_start: AtStart::Cleared(value.colour().map(f64::from)),
                at_end: STORED,
            };
            (vec![Some(facts)], vec![Some(clear.target)], None, None)
        }
        ClearedPlanes::Depth { depth, stencil } => {
            let facts = DepthFacts {
                texture: read.texture,
                depth_at_start: cleared_if(depth, f64::from(value.depth())),
                depth_at_end: STORED,
                stencil: read
                    .has_stencil_plane
                    .then_some((cleared_if(stencil, u32::from(value.stencil())), STORED)),
            };
            let bound = BoundDepthTarget {
                target: clear.target,
                read_only: ReadOnlyPlanes {
                    depth: false,
                    stencil: false,
                },
                read_by_shaders: false,
            };
            (Vec::new(), Vec::new(), Some(facts), Some(bound))
        }
    };
    Ok(TargetsAsked {
        bound: BoundTargets {
            colours: bound_colours,
            depth: bound_depth,
        },
        colours,
        depth,
        sample_count: Some(read.sample_count),
    })
}

/// The clear as a finished pass without a draw, and the targets its list says.
pub fn pass_of_a_clear(targets: &TargetsAsked) -> Result<(PassTargets, FinishedPass), ClearNotMade> {
    // A pass without a draw sets no depth-stencil state.
    RenderRun::begin(targets)
        .map(|run| (run.targets().clone(), run.finish()))
        .map_err(ClearNotMade::Targets)
}

/// The targets of `pass` with the clear of `clear` as their start, where the pass may take the
/// clear over: `clear` are the targets of a pass that only clears and stores, `pass` those of
/// the pass that stands next in the same list, with nothing between the two.
///
/// It may when every plane the clear clears is a plane the pass attaches, of the same level
/// and layer of the same texture, and keeps at its start: then the pass after the clear reads
/// exactly what the clear wrote, over the whole target, which is what a cleared start gives
/// it. A plane the pass starts undefined or cleared, a plane it does not attach, and a pass
/// whose shader picks the layer are refused: nothing at all is taken over then.
pub fn started_by_the_clear(pass: &PassTargets, clear: &PassTargets) -> Option<PassTargets> {
    if pass.array_length != 0 || clear.array_length != 0 {
        return None;
    }
    let mut started = pass.clone();
    let mut taken = false;
    for cleared in clear.colours.iter().flatten() {
        let AtStart::Cleared(value) = cleared.at_start else {
            return None;
        };
        let slot = started
            .colours
            .iter_mut()
            .flatten()
            .find(|colour| colour.part == cleared.part && colour.at_start == AtStart::Kept)?;
        slot.at_start = AtStart::Cleared(value);
        taken = true;
    }
    if let Some(cleared) = clear.depth {
        let depth = started.depth.as_mut().filter(|depth| depth.part == cleared.part)?;
        match cleared.depth_at_start {
            AtStart::Cleared(value) if depth.depth_at_start == AtStart::Kept => {
                depth.depth_at_start = AtStart::Cleared(value);
                taken = true;
            }
            AtStart::Kept => {}
            _ => return None,
        }
        match (cleared.stencil, depth.stencil.as_mut()) {
            (Some((AtStart::Cleared(value), _)), Some((at_start, _))) if *at_start == AtStart::Kept => {
                *at_start = AtStart::Cleared(value);
                taken = true;
            }
            (Some((AtStart::Kept, _)), _) | (None, _) => {}
            _ => return None,
        }
    }
    taken.then_some(started)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pass::bound::{PartRange, ResourceObject, ViewObject, ViewOfTheHost};
    use crate::resources::clear::{ClearedColour, ClearedDepth};
    use crate::translation::viewport_scissor::TargetExtent;

    /// One mip of one layer, of a texture of one mip and `layer_count` layers.
    fn one_part(layer_count: u16) -> PartRange {
        PartRange([0, 1 << 5 | 1, 1 << 12 | layer_count])
    }

    fn target(number: usize, parts: PartRange) -> BoundTarget {
        BoundTarget {
            view: ViewObject(0x100 * number),
            of_the_host: ViewOfTheHost(0x100 * number as u64 + 0x20),
            resource: ResourceObject(0x1000 * number),
            parts,
        }
    }

    const DEPTH_AND_STENCIL: ClearValue = ClearValue::from_words([0, 0x7f, 0, 0]);

    fn read(layer_count: u32, has_stencil_plane: bool, value: Option<ClearValue>) -> ClearedTexture {
        ClearedTexture {
            texture: TextureOfATarget {
                extent: TargetExtent { width: 64, height: 32 },
                mip_count: 1,
                layer_count,
                attached: Ok(crate::target_textures::AttachedTexture {
                    handle: graphics_layer_metal::render_pass::TextureHandle(0x1000),
                    pixel_format: graphics_layer_metal::pixel_format::TargetPixelFormat::Colour(
                        graphics_layer_metal::pixel_format::ColourPixelFormat::Rgba8Unorm,
                    ),
                }),
            },
            has_stencil_plane,
            sample_count: 1,
            value,
        }
    }

    fn depth_clear(parts: PartRange, depth: bool, stencil: bool) -> ClearOfATarget {
        ClearOfATarget {
            target: target(9, parts),
            planes: ClearedPlanes::Depth { depth, stencil },
        }
    }

    #[test]
    fn a_clear_of_the_game_is_one_clear_for_every_target_it_reaches() {
        let cleared = ClearedTargets {
            colours: [0, 2]
                .map(|slot| ClearedColour {
                    slot,
                    target: target(slot + 1, one_part(1)),
                })
                .to_vec(),
            depth: Some(ClearedDepth {
                target: target(9, one_part(1)),
                depth: true,
                stencil: false,
            }),
        };
        let clears = clears_of_single_targets(&cleared);
        assert_eq!(
            clears.iter().map(|clear| clear.target.resource.0).collect::<Vec<_>>(),
            [0x1000, 0x3000, 0x9000]
        );
        assert_eq!(clears[1].planes, ClearedPlanes::Colour);
        assert_eq!(
            clears[2].planes,
            ClearedPlanes::Depth {
                depth: true,
                stencil: false
            }
        );
        assert!(clears_of_single_targets(&ClearedTargets::default()).is_empty());
    }

    #[test]
    fn a_colour_target_stands_alone_in_the_first_slot_with_the_value_of_its_resource() {
        let clear = ClearOfATarget {
            target: target(3, one_part(1)),
            planes: ClearedPlanes::Colour,
        };
        let value = ClearValue::from_words([0.25f32, 0.5, 0.75, 1.0].map(f32::to_bits));
        let asked = targets_of_a_clear(&clear, read(1, false, Some(value))).unwrap();
        assert_eq!(asked.bound.colours, [Some(clear.target)]);
        assert!(asked.depth.is_none() && asked.bound.depth.is_none());
        let colour = asked.colours[0].unwrap();
        assert_eq!(colour.at_start, AtStart::Cleared([0.25, 0.5, 0.75, 1.0]));
        assert_eq!(colour.at_end, AtEnd::Stored);
        assert_eq!(asked.sample_count, Some(1));
    }

    #[test]
    fn a_plane_of_the_depth_target_the_clear_does_not_reach_is_kept() {
        let facts = |depth, stencil, has_stencil_plane| {
            let asked = targets_of_a_clear(
                &depth_clear(one_part(1), depth, stencil),
                read(1, has_stencil_plane, Some(DEPTH_AND_STENCIL)),
            )
            .unwrap();
            assert!(asked.colours.is_empty() && asked.bound.colours.is_empty());
            asked.depth.unwrap()
        };
        let both = facts(true, true, true);
        assert_eq!(both.depth_at_start, AtStart::Cleared(0.0));
        assert_eq!(both.stencil, Some((AtStart::Cleared(0x7f), AtEnd::Stored)));
        let depth_alone = facts(true, false, true);
        assert_eq!(depth_alone.stencil, Some((AtStart::Kept, AtEnd::Stored)));
        let stencil_alone = facts(false, true, true);
        assert_eq!(stencil_alone.depth_at_start, AtStart::Kept);
        assert_eq!(stencil_alone.stencil, Some((AtStart::Cleared(0x7f), AtEnd::Stored)));
        // A texture without a stencil plane has no stencil in the pass.
        assert_eq!(facts(true, false, false).stencil, None);
    }

    #[test]
    fn what_is_no_pass_of_one_part_is_refused_by_name() {
        assert_eq!(
            targets_of_a_clear(&depth_clear(one_part(1), true, false), read(1, false, None)),
            Err(ClearNotMade::NoClearValue)
        );
        // Two layers named by the view; and a whole texture of two layers.
        let two_layers_named = PartRange([0, 2 << 5 | 1, 1 << 12 | 2]);
        let whole = PartRange([0, 0, 0xffff]);
        for parts in [two_layers_named, whole] {
            assert_eq!(
                targets_of_a_clear(&depth_clear(parts, true, false), read(2, false, Some(DEPTH_AND_STENCIL))),
                Err(ClearNotMade::ViewOfSeveralLayers)
            );
        }
        // One layer of two is a pass.
        assert!(targets_of_a_clear(&depth_clear(one_part(2), true, false), read(2, false, Some(DEPTH_AND_STENCIL))).is_ok());
    }

    use graphics_layer_metal::render_pass::{ColourTarget, DepthTarget, TextureHandle, TexturePart};

    fn part(texture: u64) -> TexturePart {
        TexturePart {
            texture: TextureHandle(texture),
            mip_level: 0,
            layer: 0,
        }
    }

    fn colour(texture: u64, at_start: AtStart<[f64; 4]>) -> Option<ColourTarget> {
        Some(ColourTarget {
            part: part(texture),
            at_start,
            at_end: AtEnd::Stored,
        })
    }

    fn depth(texture: u64, depth_at_start: AtStart<f64>, stencil: Option<AtStart<u32>>) -> Option<DepthTarget> {
        Some(DepthTarget {
            part: part(texture),
            depth_at_start,
            depth_at_end: AtEnd::Stored,
            stencil: stencil.map(|at_start| (at_start, AtEnd::Stored)),
        })
    }

    fn targets(colours: Vec<Option<ColourTarget>>, depth: Option<DepthTarget>) -> PassTargets {
        PassTargets {
            colours,
            depth,
            array_length: 0,
        }
    }

    const VALUE: [f64; 4] = [0.25, 0.5, 0.75, 1.0];

    #[test]
    fn a_pass_that_keeps_the_cleared_target_starts_with_the_clear() {
        let pass = targets(vec![colour(1, AtStart::Kept), None, colour(2, AtStart::Kept)], depth(9, AtStart::Kept, Some(AtStart::Kept)));
        let started = started_by_the_clear(&pass, &targets(vec![colour(2, AtStart::Cleared(VALUE))], None)).unwrap();
        assert_eq!(started.colours, vec![colour(1, AtStart::Kept), None, colour(2, AtStart::Cleared(VALUE))]);
        assert_eq!(started.depth, pass.depth);

        // Depth alone: the stencil plane the clear did not reach stays kept.
        let depth_alone = targets(Vec::new(), depth(9, AtStart::Cleared(1.0), Some(AtStart::Kept)));
        let started = started_by_the_clear(&pass, &depth_alone).unwrap();
        assert_eq!(started.depth, depth(9, AtStart::Cleared(1.0), Some(AtStart::Kept)));
        assert_eq!(started.colours, pass.colours);

        let both = targets(Vec::new(), depth(9, AtStart::Cleared(0.0), Some(AtStart::Cleared(7))));
        assert_eq!(started_by_the_clear(&pass, &both).unwrap().depth, depth(9, AtStart::Cleared(0.0), Some(AtStart::Cleared(7))));
    }

    #[test]
    fn each_thing_that_differs_keeps_the_clear_a_pass_alone() {
        let cleared = targets(vec![colour(2, AtStart::Cleared(VALUE))], None);
        let keeps = |texture: u64| targets(vec![colour(texture, AtStart::Kept)], None);
        assert!(started_by_the_clear(&keeps(2), &cleared).is_some());
        // Another texture, another level, another layer.
        assert_eq!(started_by_the_clear(&keeps(3), &cleared), None);
        for other_part in [TexturePart { mip_level: 1, ..part(2) }, TexturePart { layer: 1, ..part(2) }] {
            let mut pass = keeps(2);
            pass.colours[0].as_mut().unwrap().part = other_part;
            assert_eq!(started_by_the_clear(&pass, &cleared), None);
        }
        // A start that is not "kept": the pass says the contents are lost, or clears itself.
        for at_start in [AtStart::Undefined, AtStart::Cleared([0.0; 4])] {
            assert_eq!(started_by_the_clear(&targets(vec![colour(2, at_start)], None), &cleared), None);
        }
        // A pass whose shader picks the layer.
        let layered = PassTargets { array_length: 6, ..keeps(2) };
        assert_eq!(started_by_the_clear(&layered, &cleared), None);
        // The target is the depth target of the pass, not a colour target, and the other way round.
        assert_eq!(started_by_the_clear(&targets(Vec::new(), depth(2, AtStart::Kept, None)), &cleared), None);
        let depth_cleared = targets(Vec::new(), depth(2, AtStart::Cleared(1.0), None));
        assert_eq!(started_by_the_clear(&keeps(2), &depth_cleared), None);

        // Depth and stencil cleared, and the pass keeps only one of them or has no stencil: nothing
        // at all is taken over.
        let both = targets(Vec::new(), depth(9, AtStart::Cleared(1.0), Some(AtStart::Cleared(0))));
        for of_the_pass in [
            depth(9, AtStart::Kept, Some(AtStart::Undefined)),
            depth(9, AtStart::Undefined, Some(AtStart::Kept)),
            depth(9, AtStart::Kept, None),
            depth(8, AtStart::Kept, Some(AtStart::Kept)),
        ] {
            assert_eq!(started_by_the_clear(&targets(Vec::new(), of_the_pass), &both), None);
        }
        // A pass that only keeps (a clear that reaches no plane) takes nothing over.
        let nothing = targets(Vec::new(), depth(9, AtStart::Kept, Some(AtStart::Kept)));
        assert_eq!(started_by_the_clear(&targets(Vec::new(), depth(9, AtStart::Kept, Some(AtStart::Kept))), &nothing), None);
    }
}
