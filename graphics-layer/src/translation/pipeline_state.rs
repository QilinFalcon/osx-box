//! The state the game describes a render pipeline with, as Metal fixes it in a pipeline:
//! blending, the kind of primitive, and where the values of a vertex are read.
//!
//! WRITTEN DOWN, NOT DERIVED: the console's numbers of factors, operations and kinds of
//! primitive are those of its published interface; Metal's are of `Metal/MTLRenderPipeline.h`.
use crate::resources::texture::Format;
use crate::translation::target_formats::pixel_format_of_a_colour_target;
use crate::translation::vertex_formats::vertex_format;
use graphics_layer_metal::pipeline_description::{Blending, MOST_COLOURS, PipelineColour, VertexAttribute};
use graphics_layer_metal::pixel_format::ColourPixelFormat;
use graphics_layer_metal::translated_pipeline::{DescribedBlending, DescribedState, DescribedTarget, VertexElement, VertexInput};

/// The shader converter reads input `n` of a vertex program at this place of the vertex
/// descriptor plus `n`, and the game's vertex buffer slot `s` at this buffer binding plus `s`.
const FIRST_ATTRIBUTE: u64 = 11;
const FIRST_VERTEX_BUFFER_BINDING: u32 = 6;
/// Bindings beyond the last one the vertex stage's argument table has room for.
const MOST_VERTEX_BUFFER_SLOTS: u32 = 16;

/// The console's own kinds of primitive beside those every interface has.
const RECTANGLES: u32 = 19;
const QUADS: u32 = 32;
/// `MTLPrimitiveTopologyClassTriangle`.
const TRIANGLES: u64 = 3;

/// `MTLVertexStepFunction`.
const ONE_VALUE_FOR_ALL: u64 = 0;
const A_VALUE_A_VERTEX: u64 = 1;
const A_VALUE_AN_INSTANCE: u64 = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateNotKnown {
    MoreTargetsThanMetalTakes(usize),
    TargetFormat(u32),
    BlendFactor(u32),
    BlendOperation(u32),
    Topology(u32),
    VertexFormat(u32),
    VertexBufferSlot(u32),
    /// The vertex program reads a value the game's layout does not name.
    NoElementFor(String),
}

/// The colour formats a pass attaches, slot by slot.
pub type AttachedFormats = [Option<ColourPixelFormat>; MOST_COLOURS];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TargetState {
    blending: Option<Blending>,
    write_mask: u64,
}

/// What the pipeline says of its targets, whatever their formats turn out to be.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TargetStates {
    states: [Option<TargetState>; MOST_COLOURS],
    /// The formats the game named.
    pub formats: AttachedFormats,
}

impl TargetStates {
    pub fn of(state: &DescribedState) -> Result<Self, StateNotKnown> {
        if state.targets.len() > MOST_COLOURS {
            return Err(StateNotKnown::MoreTargetsThanMetalTakes(state.targets.len()));
        }
        let mut this = Self {
            states: [None; MOST_COLOURS],
            formats: [None; MOST_COLOURS],
        };
        for (slot, target) in state.targets.iter().enumerate().filter(|(_, target)| target.format != 0) {
            this.states[slot] = Some(target_state(target)?);
            this.formats[slot] = Some(format_of(target.format)?);
        }
        Ok(this)
    }

    /// For a pass with these formats attached: the pass's formats, not the game's, since a
    /// target is written in the format its view has. An attachment the pipeline does not name
    /// is left as it is, and the console blends nothing into a target of whole numbers.
    pub fn drawn_into(&self, attached: &AttachedFormats) -> [Option<PipelineColour>; MOST_COLOURS] {
        std::array::from_fn(|slot| {
            let format = attached[slot]?;
            let state = self.states[slot].unwrap_or(TargetState {
                blending: None,
                write_mask: 0,
            });
            Some(PipelineColour {
                pixel_format: format as u64,
                blending: state.blending.filter(|_| format.can_be_blended()),
                write_mask: state.write_mask,
            })
        })
    }
}

fn format_of(number: u32) -> Result<ColourPixelFormat, StateNotKnown> {
    let not_known = StateNotKnown::TargetFormat(number);
    let format = u8::try_from(number).map_err(|_| not_known.clone())?;
    pixel_format_of_a_colour_target(Format(format)).map_err(|_| not_known)
}

fn target_state(target: &DescribedTarget) -> Result<TargetState, StateNotKnown> {
    let blending = |blending: DescribedBlending| {
        Ok(Blending {
            colour: factors_and_operation(blending.colour)?,
            alpha: factors_and_operation(blending.alpha)?,
        })
    };
    Ok(TargetState {
        blending: target.blending.map(blending).transpose()?,
        write_mask: write_mask(target.write_mask),
    })
}

fn factors_and_operation([source, target, operation]: [u32; 3]) -> Result<[u64; 3], StateNotKnown> {
    Ok([blend_factor(source)?, blend_factor(target)?, blend_operation(operation)?])
}

fn blend_factor(number: u32) -> Result<u64, StateNotKnown> {
    /// Metal's factors by the console's numbers, which start at 1. 12 and 13 name none.
    const FACTORS: [Option<u64>; 21] = [
        Some(0),
        Some(1),
        Some(2),
        Some(3),
        Some(4),
        Some(5),
        Some(8),
        Some(9),
        Some(6),
        Some(7),
        Some(10),
        None,
        None,
        Some(11),
        Some(12),
        Some(15),
        Some(16),
        Some(17),
        Some(18),
        Some(13),
        Some(14),
    ];
    let place = (number as usize).checked_sub(1);
    place
        .and_then(|place| FACTORS.get(place).copied().flatten())
        .ok_or(StateNotKnown::BlendFactor(number))
}

/// Add, subtract, subtract the other way, least, most: in this order on both sides.
fn blend_operation(number: u32) -> Result<u64, StateNotKnown> {
    match number {
        1..=5 => Ok(u64::from(number) - 1),
        _ => Err(StateNotKnown::BlendOperation(number)),
    }
}

/// Red is the lowest of the console's four bits and the highest of Metal's.
fn write_mask(mask: u8) -> u64 {
    u64::from((mask & 0xf).reverse_bits() >> 4)
}

/// `MTLPrimitiveTopologyClass` of a pipeline with a vertex stage. Quads are drawn as triangles.
pub fn topology_class(topology: u32) -> Result<u64, StateNotKnown> {
    match topology {
        0..=3 => Ok(topology.into()),
        RECTANGLES | QUADS => Ok(TRIANGLES),
        _ => Err(StateNotKnown::Topology(topology)),
    }
}

/// Where the values of a vertex are read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct VertexLayout {
    pub attributes: Vec<VertexAttribute>,
    /// For every vertex buffer slot of the game, in slot order: the buffer binding it is read
    /// from, or nothing for one no value is read from.
    pub buffer_bindings: Vec<Option<u32>>,
}

/// One element of the game's layout with its place in a vertex.
struct PlacedElement<'a> {
    element: &'a VertexElement,
    metal_number: u64,
    byte_offset: u32,
}

fn placed(elements: &[VertexElement]) -> Result<Vec<PlacedElement<'_>>, StateNotKnown> {
    let mut ends = [0; MOST_VERTEX_BUFFER_SLOTS as usize];
    let mut placed = Vec::with_capacity(elements.len());
    for element in elements {
        let end = ends
            .get_mut(element.slot as usize)
            .ok_or(StateNotKnown::VertexBufferSlot(element.slot))?;
        let format = vertex_format(element.format).ok_or(StateNotKnown::VertexFormat(element.format))?;
        let byte_offset = element.byte_offset.unwrap_or(*end);
        *end = byte_offset + format.byte_count;
        placed.push(PlacedElement {
            element,
            metal_number: format.metal_number,
            byte_offset,
        });
    }
    Ok(placed)
}

fn bindings_of(slots: impl Iterator<Item = u32>) -> Vec<Option<u32>> {
    let mut bindings = Vec::new();
    for slot in slots {
        let place = slot as usize;
        if bindings.len() <= place {
            bindings.resize(place + 1, None);
        }
        bindings[place] = Some(FIRST_VERTEX_BUFFER_BINDING + slot);
    }
    bindings
}

/// For a vertex stage: only what the program reads of what the game's layout names.
pub fn vertex_layout(elements: &[VertexElement], inputs: &[VertexInput]) -> Result<VertexLayout, StateNotKnown> {
    let placed = placed(elements)?;
    let mut layout = VertexLayout::default();
    let mut slots = Vec::with_capacity(inputs.len());
    for input in inputs {
        let PlacedElement {
            element,
            metal_number,
            byte_offset,
        } = placed
            .iter()
            .find(|placed| placed.element.semantic == input.semantic)
            .ok_or_else(|| StateNotKnown::NoElementFor(input.semantic.clone()))?;
        let (step_function, step_rate) = match element.instances_a_value {
            None => (A_VALUE_A_VERTEX, 1),
            Some(0) => (ONE_VALUE_FOR_ALL, 0),
            Some(instances) => (A_VALUE_AN_INSTANCE, instances.into()),
        };
        layout.attributes.push(VertexAttribute {
            attribute: FIRST_ATTRIBUTE + u64::from(input.index),
            format: *metal_number,
            offset: (*byte_offset).into(),
            buffer_binding: (FIRST_VERTEX_BUFFER_BINDING + element.slot).into(),
            step_function,
            step_rate,
        });
        slots.push(element.slot);
    }
    layout.buffer_bindings = bindings_of(slots.into_iter());
    Ok(layout)
}

/// For stages that fetch their vertices themselves: every slot the game's layout names.
pub fn slots_named(elements: &[VertexElement]) -> Result<Vec<Option<u32>>, StateNotKnown> {
    if let Some(beyond) = elements.iter().find(|element| element.slot >= MOST_VERTEX_BUFFER_SLOTS) {
        return Err(StateNotKnown::VertexBufferSlot(beyond.slot));
    }
    Ok(bindings_of(elements.iter().map(|element| element.slot)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const RGBA8: u32 = 28;
    const RG11B10: u32 = 26;
    const R8_UINT: u32 = 62;
    const SOURCE_ALPHA_OVER: DescribedBlending = DescribedBlending {
        colour: [5, 6, 1],
        alpha: [2, 1, 5],
    };

    fn target(format: u32) -> DescribedTarget {
        DescribedTarget {
            format,
            blending: Some(SOURCE_ALPHA_OVER),
            write_mask: 0b0001,
        }
    }

    fn states(targets: &[DescribedTarget]) -> TargetStates {
        TargetStates::of(&DescribedState {
            targets: targets.to_vec(),
            ..DescribedState::default()
        })
        .unwrap()
    }

    fn attached(formats: &[Option<ColourPixelFormat>]) -> AttachedFormats {
        std::array::from_fn(|slot| formats.get(slot).copied().flatten())
    }

    #[test]
    fn blending_and_write_mask_are_metals() {
        let states = states(&[target(RGBA8)]);
        let colours = states.drawn_into(&states.formats);
        let over = Blending {
            colour: [4, 5, 0],
            alpha: [1, 0, 4],
        };
        let red_alone = 8;
        assert_eq!(
            colours[0],
            Some(PipelineColour {
                pixel_format: ColourPixelFormat::Rgba8Unorm as u64,
                blending: Some(over),
                write_mask: red_alone,
            })
        );
        assert_eq!(colours[1..], [None; 7]);
    }

    #[test]
    fn the_format_is_the_passes_and_a_target_the_pipeline_does_not_name_stays_as_it_is() {
        let states = states(&[target(RGBA8), target(RGBA8)]);
        let colours = states.drawn_into(&attached(&[
            Some(ColourPixelFormat::Rg11B10Float),
            None,
            Some(ColourPixelFormat::Rgba8Unorm),
        ]));
        assert_eq!(colours[0].unwrap().pixel_format, ColourPixelFormat::Rg11B10Float as u64);
        assert_eq!(colours[1], None);
        assert_eq!(colours[2].map(|colour| (colour.blending, colour.write_mask)), Some((None, 0)));
    }

    #[test]
    fn nothing_is_blended_into_whole_numbers() {
        let states = states(&[target(R8_UINT), target(RG11B10)]);
        let blends = states
            .drawn_into(&states.formats)
            .map(|colour| colour.is_some_and(|colour| colour.blending.is_some()));
        assert_eq!(blends[..2], [false, true]);
    }

    #[test]
    fn a_number_nobody_knows_is_refused_with_the_number() {
        assert_eq!(blend_factor(12), Err(StateNotKnown::BlendFactor(12)));
        assert_eq!(blend_factor(0), Err(StateNotKnown::BlendFactor(0)));
        assert_eq!(blend_factor(22), Err(StateNotKnown::BlendFactor(22)));
        assert_eq!(blend_operation(6), Err(StateNotKnown::BlendOperation(6)));
        assert_eq!(topology_class(4), Err(StateNotKnown::Topology(4)));
        assert_eq!(topology_class(RECTANGLES), Ok(TRIANGLES));
    }

    fn element(semantic: &str, format: u32, slot: u32, byte_offset: Option<u32>) -> VertexElement {
        VertexElement {
            semantic: semantic.into(),
            format,
            slot,
            byte_offset,
            instances_a_value: None,
        }
    }

    fn input(semantic: &str, index: u32) -> VertexInput {
        VertexInput {
            semantic: semantic.into(),
            index,
        }
    }

    #[test]
    fn a_vertex_is_read_where_the_games_layout_says_and_only_what_the_program_reads() {
        let elements = [
            element("position0", 6, 0, Some(4)),
            element("normal0", RGBA8, 0, None),
            element("texcoord0", 16, 0, None),
            VertexElement {
                instances_a_value: Some(2),
                ..element("texcoord1", 2, 3, Some(0))
            },
        ];
        let layout = vertex_layout(&elements, &[input("texcoord0", 0), input("texcoord1", 5)]).unwrap();
        let read = |attribute, format, offset, buffer_binding, step_function, step_rate| VertexAttribute {
            attribute,
            format,
            offset,
            buffer_binding,
            step_function,
            step_rate,
        };
        assert_eq!(layout.attributes, [read(11, 29, 20, 6, 1, 1), read(16, 31, 0, 9, 2, 2)]);
        assert_eq!(layout.buffer_bindings, [Some(6), None, None, Some(9)]);
        assert_eq!(slots_named(&elements).unwrap(), [Some(6), None, None, Some(9)]);
    }

    #[test]
    fn a_value_the_layout_does_not_name_is_refused_by_its_name() {
        let refused = vertex_layout(&[element("position0", 6, 0, None)], &[input("color0", 1)]);
        assert_eq!(refused, Err(StateNotKnown::NoElementFor("color0".into())));
        assert_eq!(
            vertex_layout(&[element("position0", 6, 16, None)], &[]),
            Err(StateNotKnown::VertexBufferSlot(16))
        );
    }
}
