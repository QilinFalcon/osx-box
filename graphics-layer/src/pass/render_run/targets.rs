//! The targets of a pass for Metal, from the targets a context has bound and what the caller
//! knows of them.
//!
//! A view of the game names a box of parts of a texture (`resources::parts`). A target of a
//! Metal pass is one level of one layer, or, in a layered pass, one level of the first so many
//! layers, the program saying for each primitive which layer it goes to. So:
//! - a view of one layer is that layer, whichever it is;
//! - a view of several layers is a layered pass, and only when it starts at layer zero (Metal
//!   counts the layers of a layered pass from the texture's first) and every other target of
//!   the pass names as many layers. Every draw of such a pass then needs a program that picks
//!   the layer (`draws`);
//! - a view of several levels is no target.
//!
//! A pass with no target bound has an area in their place (`area_without_targets`).
use crate::pass::bound::{BoundTarget, BoundTargets, BoundViewport};
use crate::resources::parts::{NamedParts, PartBlock, named_parts};
use crate::target_textures::{AttachedTexture, NoTextureOfATarget};
use crate::translation::pipeline_state::AttachedFormats;
use crate::translation::viewport_scissor::TargetExtent;
use graphics_layer_metal::pixel_format::TargetPixelFormat;
use graphics_layer_metal::render_pass::{
    AreaWithoutTargets, AtEnd, AtStart, ColourTarget, DepthTarget, MOST_COLOUR_TARGETS, MOST_SIDE_WITHOUT_TARGETS, PassTargets, TexturePart,
};

/// What the caller read of the texture of a target, and what the layer has to attach for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TextureOfATarget {
    /// Of its first level.
    pub extent: TargetExtent,
    pub mip_count: u32,
    pub layer_count: u32,
    /// The layer's texture for it as the target's view sees it, or why there is none: a pass
    /// on a target without one is no pass of ours.
    pub attached: Result<AttachedTexture, NoTextureOfATarget>,
}

/// A colour target's texture and its proven actions (`translation::target_actions`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColourFacts {
    pub texture: TextureOfATarget,
    pub at_start: AtStart<[f64; 4]>,
    pub at_end: AtEnd,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DepthFacts {
    pub texture: TextureOfATarget,
    pub depth_at_start: AtStart<f64>,
    pub depth_at_end: AtEnd,
    /// Nothing for a texture without a stencil plane, and only then.
    pub stencil: Option<(AtStart<u32>, AtEnd)>,
}

/// The targets a pass is asked for: what the context has bound, and beside every target the
/// facts of it.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetsAsked {
    pub bound: BoundTargets,
    /// Slot by slot as `bound.colours`.
    pub colours: Vec<Option<ColourFacts>>,
    pub depth: Option<DepthFacts>,
    /// How many samples a pixel of the targets has, if the caller knows.
    pub sample_count: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TargetSlot {
    Colour(usize),
    Depth,
}

/// Why no pass is begun on the targets asked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetsRefused {
    /// The context has no target bound: such a pass is begun over an area
    /// (`RenderRun::begin_without_targets`).
    NoTarget,
    MoreColoursThanMetalTakes {
        colour_slot_count: usize,
    },
    /// A target without facts or facts without a target.
    FactsDoNotFitTheTargets,
    /// The view names no level and layer the texture has.
    PartsOutsideTheTexture(TargetSlot),
    SeveralLevels(TargetSlot),
    /// Several layers that do not start at the texture's first.
    SeveralLayersNotFromTheFirst(TargetSlot),
    /// Not every target names as many layers as the others.
    LayerCountsDiffer,
    /// A clear value the reader of a list refuses: a colour that is no number, a depth
    /// outside zero to one.
    ClearValue(TargetSlot),
    NoTexture(TargetSlot, NoTextureOfATarget),
    /// A colour slot whose texture is attached in a depth format.
    AColourTargetInADepthFormat(usize),
}

/// The targets of a pass as its list says them, and what the draws of the pass need of them.
#[derive(Clone, Debug, PartialEq)]
pub struct TargetsOfThePass {
    pub for_metal: PassTargets,
    /// The pixels every target has: the smallest extent among them. Of a pass without targets,
    /// its area.
    pub extent: TargetExtent,
    /// Of a pass without targets, and only of one.
    pub area_without_targets: Option<AreaWithoutTargets>,
    /// The formats of the colour targets as they are attached: Metal fixes them in a pipeline,
    /// so every draw of the pass asks for its pipeline with these.
    pub attached_formats: AttachedFormats,
}

/// Why a pass without targets has no area.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoAreaWithoutTargets {
    ViewportNotFinite,
    /// The far corner of the viewport lies at or before the first pixel.
    NoPixel,
    /// A side of more than `MOST_SIDE_WITHOUT_TARGETS` pixels.
    SideBeyondTheMost,
    /// The pipeline of the first draw was made for more than one sample a pixel. Metal then
    /// runs the fragment stage for every sample of a pixel (the GPU case of 24 Dec: 512 runs
    /// for 128 pixels at four samples), so a program that counts would count as many times
    /// over; whether the console does the same is not known.
    SeveralSamples,
}

/// Where a viewport ends, to the right and downwards.
fn far_corner(viewport: BoundViewport) -> [f64; 2] {
    let [left, top, width, height, ..] = viewport.0;
    [f64::from(left) + f64::from(width), f64::from(top) + f64::from(height)]
}

/// The area of a pass without targets. The game says how far such a pass reaches with the
/// viewport of its draws, which starts at the first pixel: the area ends where the viewport of
/// the first draw does. Every pixel has `sample_count` samples, the number the pipeline of that
/// draw was made with (`RenderPipeline::raster_sample_count`).
pub fn area_without_targets(first_viewport: BoundViewport, sample_count: u32) -> Result<AreaWithoutTargets, NoAreaWithoutTargets> {
    if sample_count != 1 {
        return Err(NoAreaWithoutTargets::SeveralSamples);
    }
    let corner = far_corner(first_viewport);
    if corner.iter().any(|edge| !edge.is_finite()) {
        return Err(NoAreaWithoutTargets::ViewportNotFinite);
    }
    let [width, height] = corner.map(f64::ceil);
    if width < 1.0 || height < 1.0 {
        return Err(NoAreaWithoutTargets::NoPixel);
    }
    let most = f64::from(MOST_SIDE_WITHOUT_TARGETS);
    if width > most || height > most {
        return Err(NoAreaWithoutTargets::SideBeyondTheMost);
    }
    Ok(AreaWithoutTargets {
        width: width as u32,
        height: height as u32,
        sample_count,
    })
}

/// Whether `viewport` ends beyond `area`: Metal draws no pixel outside the area, and nothing
/// says the game means none there.
pub fn reaches_beyond(area: AreaWithoutTargets, viewport: BoundViewport) -> bool {
    let [right, bottom] = far_corner(viewport);
    right > f64::from(area.width) || bottom > f64::from(area.height)
}

impl TargetsOfThePass {
    pub fn without_targets(area: AreaWithoutTargets) -> Self {
        Self {
            for_metal: PassTargets {
                colours: Vec::new(),
                depth: None,
                array_length: 0,
            },
            extent: TargetExtent {
                width: area.width,
                height: area.height,
            },
            area_without_targets: Some(area),
            attached_formats: AttachedFormats::default(),
        }
    }
}

/// One level of some layers of a texture.
struct LevelOfLayers {
    mip_level: u32,
    first_layer: u32,
    layer_count: u32,
}

fn level_of_layers(target: &BoundTarget, texture: TextureOfATarget, slot: TargetSlot) -> Result<LevelOfLayers, TargetsRefused> {
    let (first_mip, mip_count, first_layer, layer_count) = match named_parts(target.parts) {
        NamedParts::Everything => (0, texture.mip_count, 0, texture.layer_count),
        NamedParts::Block(PartBlock {
            first_mip,
            mip_count,
            first_layer,
            layer_count,
            ..
        }) => (first_mip, mip_count, first_layer, layer_count),
    };
    let inside =
        |first: u32, count: u32, of_the_texture: u32| count != 0 && first.checked_add(count).is_some_and(|end| end <= of_the_texture);
    if !inside(first_mip, mip_count, texture.mip_count) || !inside(first_layer, layer_count, texture.layer_count) {
        return Err(TargetsRefused::PartsOutsideTheTexture(slot));
    }
    if mip_count != 1 {
        return Err(TargetsRefused::SeveralLevels(slot));
    }
    if layer_count != 1 && first_layer != 0 {
        return Err(TargetsRefused::SeveralLayersNotFromTheFirst(slot));
    }
    Ok(LevelOfLayers {
        mip_level: first_mip,
        first_layer,
        layer_count,
    })
}

/// Collects, target by target, what holds for the pass as a whole.
struct Whole {
    layer_count: Option<u32>,
    extent: Option<TargetExtent>,
}

impl Whole {
    fn part(
        &mut self,
        target: &BoundTarget,
        texture: TextureOfATarget,
        slot: TargetSlot,
    ) -> Result<(TexturePart, TargetPixelFormat), TargetsRefused> {
        let level = level_of_layers(target, texture, slot)?;
        if self.layer_count.is_some_and(|of_the_others| of_the_others != level.layer_count) {
            return Err(TargetsRefused::LayerCountsDiffer);
        }
        self.layer_count = Some(level.layer_count);
        let of_level = texture.extent.of_level(level.mip_level);
        self.extent = Some(match self.extent {
            None => of_level,
            Some(smallest) => TargetExtent {
                width: smallest.width.min(of_level.width),
                height: smallest.height.min(of_level.height),
            },
        });
        let attached = texture.attached.map_err(|why| TargetsRefused::NoTexture(slot, why))?;
        let part = TexturePart {
            texture: attached.handle,
            mip_level: level.mip_level,
            layer: level.first_layer,
        };
        Ok((part, attached.pixel_format))
    }
}

fn colour_clear_is_read(at_start: AtStart<[f64; 4]>) -> bool {
    !matches!(at_start, AtStart::Cleared(colour) if colour.iter().any(|channel| channel.is_nan()))
}

fn depth_clear_is_read(at_start: AtStart<f64>) -> bool {
    !matches!(at_start, AtStart::Cleared(depth) if !(0.0..=1.0).contains(&depth))
}

/// The targets of a pass, or why the pass cannot be one of Metal as it is asked.
pub fn targets_of_the_pass(asked: &TargetsAsked) -> Result<TargetsOfThePass, TargetsRefused> {
    let bound = &asked.bound;
    if bound.colours.len() > MOST_COLOUR_TARGETS {
        return Err(TargetsRefused::MoreColoursThanMetalTakes {
            colour_slot_count: bound.colours.len(),
        });
    }
    let facts_fit = bound.colours.len() == asked.colours.len()
        && bound
            .colours
            .iter()
            .zip(&asked.colours)
            .all(|(target, facts)| target.is_some() == facts.is_some())
        && bound.depth.is_some() == asked.depth.is_some();
    if !facts_fit {
        return Err(TargetsRefused::FactsDoNotFitTheTargets);
    }
    let mut whole = Whole {
        layer_count: None,
        extent: None,
    };
    let mut attached_formats = AttachedFormats::default();
    let mut colours = Vec::with_capacity(bound.colours.len());
    for (index, (target, facts)) in bound.colours.iter().zip(&asked.colours).enumerate() {
        let slot = TargetSlot::Colour(index);
        colours.push(match (target, facts) {
            (Some(target), Some(facts)) => {
                if !colour_clear_is_read(facts.at_start) {
                    return Err(TargetsRefused::ClearValue(slot));
                }
                let (part, pixel_format) = whole.part(target, facts.texture, slot)?;
                let TargetPixelFormat::Colour(pixel_format) = pixel_format else {
                    return Err(TargetsRefused::AColourTargetInADepthFormat(index));
                };
                attached_formats[index] = Some(pixel_format);
                Some(ColourTarget {
                    part,
                    at_start: facts.at_start,
                    at_end: facts.at_end,
                })
            }
            _ => None,
        });
    }
    let depth = match (&bound.depth, &asked.depth) {
        (Some(depth), Some(facts)) => {
            if !depth_clear_is_read(facts.depth_at_start) {
                return Err(TargetsRefused::ClearValue(TargetSlot::Depth));
            }
            Some(DepthTarget {
                part: whole.part(&depth.target, facts.texture, TargetSlot::Depth)?.0,
                depth_at_start: facts.depth_at_start,
                depth_at_end: facts.depth_at_end,
                stencil: facts.stencil,
            })
        }
        _ => None,
    };
    let (Some(layer_count), Some(extent)) = (whole.layer_count, whole.extent) else {
        return Err(TargetsRefused::NoTarget);
    };
    Ok(TargetsOfThePass {
        for_metal: PassTargets {
            colours,
            depth,
            array_length: if layer_count == 1 { 0 } else { layer_count },
        },
        extent,
        area_without_targets: None,
        attached_formats,
    })
}
