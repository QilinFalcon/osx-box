//! The targets a context has bound, with the facts of their textures that a pass rests on
//! (extent, levels, layers, samples, stencil), read from the game's textures.
use super::answering::LocatedGame;
use super::target_textures_of_the_layer::{texture_of_a_colour_target, texture_of_a_depth_target};
use crate::pass::bound::{BoundTarget, BoundTargets};
use crate::pass::render_run::{ColourFacts, DepthFacts, TargetsAsked, TextureOfATarget};
use crate::resources::places::PlacesError;
use crate::resources::texture::{SampleCountPlaces, TextureKind, TexturePlaces, read_texture, sample_count};
use crate::target_textures::{AttachedTexture, NoTextureOfATarget};
use crate::translation::viewport_scissor::TargetExtent;
use graphics_layer_metal::render_pass::{AtEnd, AtStart};

/// What the layer reads of the texture behind a target.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FactsOfATarget {
    pub width: u32,
    pub height: u32,
    pub mip_count: u32,
    /// The slices of a volume count as layers: a target view names them so.
    pub layer_count: u32,
    pub sample_count: u32,
    pub has_stencil: bool,
}

pub struct TargetFactsReader {
    textures: TexturePlaces,
    samples: SampleCountPlaces,
    image_base: usize,
}

impl TargetFactsReader {
    pub fn new(game: &LocatedGame<'_>) -> Result<Self, PlacesError> {
        let field = |name: &'static str| game.field(name);
        Ok(Self {
            textures: TexturePlaces::from_fields(field)?,
            samples: SampleCountPlaces::from_fields(field)?,
            image_base: game.base,
        })
    }

    /// # Safety
    /// `target` must be bound by a live context, so its resource is a live texture of the game.
    pub unsafe fn facts_of(&self, target: &BoundTarget) -> FactsOfATarget {
        // SAFETY: passed on from the caller; the table of sample counts is in the mapped image.
        let (facts, sample_count) = unsafe {
            let facts = read_texture(&self.textures, target.resource);
            (facts, sample_count(&self.samples, self.image_base, facts.sample_mode))
        };
        FactsOfATarget {
            width: facts.width,
            height: facts.height,
            mip_count: facts.mip_count,
            layer_count: match facts.kind {
                TextureKind::Volume => facts.depth,
                TextureKind::SingleRow | TextureKind::Flat => facts.layer_count,
            },
            sample_count,
            has_stencil: facts.has_stencil_plane,
        }
    }

    /// The targets of a pass on `bound`, each kept at the start and stored at the end: a clear
    /// of the game is work of its own before the pass, and what a target is used for afterwards
    /// is not looked at. `seen` is given every target with its facts.
    ///
    /// # Safety
    /// `bound` must be what a live context has bound now.
    pub unsafe fn targets_asked(&self, bound: &BoundTargets, mut seen: impl FnMut(&BoundTarget, &FactsOfATarget)) -> TargetsAsked {
        let mut sample_count_of_the_pass = None;
        let mut texture_of = |target: &BoundTarget, attached: Result<AttachedTexture, NoTextureOfATarget>| {
            // SAFETY: passed on from the caller.
            let facts = unsafe { self.facts_of(target) };
            seen(target, &facts);
            sample_count_of_the_pass = Some(facts.sample_count);
            let texture = TextureOfATarget {
                extent: TargetExtent {
                    width: facts.width,
                    height: facts.height,
                },
                mip_count: facts.mip_count,
                layer_count: facts.layer_count,
                attached,
            };
            (texture, facts.has_stencil)
        };
        let colours = bound
            .colours
            .iter()
            .map(|target| {
                target.as_ref().map(|target| ColourFacts {
                    // SAFETY: the caller's: the target is bound by a live context.
                    texture: texture_of(target, unsafe { texture_of_a_colour_target(target) }).0,
                    at_start: AtStart::Kept,
                    at_end: AtEnd::Stored,
                })
            })
            .collect();
        let depth = bound.depth.as_ref().map(|depth| {
            let (texture, has_stencil) = texture_of(&depth.target, texture_of_a_depth_target(&depth.target));
            DepthFacts {
                texture,
                depth_at_start: AtStart::Kept,
                depth_at_end: AtEnd::Stored,
                stencil: has_stencil.then_some((AtStart::Kept, AtEnd::Stored)),
            }
        });
        TargetsAsked {
            bound: bound.clone(),
            colours,
            depth,
            sample_count: sample_count_of_the_pass,
        }
    }
}
