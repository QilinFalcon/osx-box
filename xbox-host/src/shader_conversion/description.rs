//! The game's two descriptions of a pipeline, read into the programs they name and the state
//! Metal fixes in a pipeline.
//!
//! The layouts are those of Microsoft's public `d3d12.h`. A stream is a row of parts, each a
//! number that says what it is, and its data aligned as that data asks; the console numbers
//! the two mesh stages one lower than the header (read in the game, which writes one stream of
//! a fixed shape). What the layer sets while it draws (depth, stencil, raster) is passed over.
use graphics_layer_metal::translated_pipeline::{DescribedBlending, DescribedState, DescribedTarget, VertexElement};
use std::ffi::{CStr, c_char};

/// `D3D12_PRIMITIVE_TOPOLOGY_TYPE` has no name for it: three corners given for a rectangle.
pub const RECTANGLES: u32 = 19;

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum NotDescribed {
    #[error("the stream ends inside a part")]
    Cut,
    #[error("a part of kind {0} in the stream")]
    Part(u32),
    #[error("a {0} program")]
    Stage(&'static str),
    #[error("no program for the first stage")]
    NoFirstProgram,
}

/// Memory of the game's: where it starts and how much of what it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Named {
    pub at: u64,
    pub count: u64,
}

impl Named {
    /// Whether the game names anything here.
    fn some(self) -> Option<Self> {
        (self.at != 0 && self.count != 0).then_some(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FirstStage {
    Vertex(Named),
    Mesh(Named),
}

/// A render pipeline as described; the programs and the layout are still the game's memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RenderDescription {
    pub first: FirstStage,
    pub pixel: Option<Named>,
    /// `D3D12_INPUT_ELEMENT_DESC`s.
    pub elements: Option<Named>,
    /// Without the vertex elements.
    pub state: DescribedState,
}

impl RenderDescription {
    /// The second colour of the pixel program is blended into the first target
    /// (`D3D12_BLEND_SRC1_COLOR` and the three behind it).
    pub fn has_a_second_source(&self) -> bool {
        let blending = self.state.targets.first().and_then(|target| target.blending);
        blending.is_some_and(|blending| {
            [blending.colour, blending.alpha]
                .iter()
                .any(|[source, target, _]| [source, target].iter().any(|factor| (16..=19).contains(*factor)))
        })
    }
}

/// Reads numbers one behind the other.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl Reader<'_> {
    fn align(&mut self, alignment: usize) {
        self.at = self.at.next_multiple_of(alignment);
    }

    fn take<const COUNT: usize>(&mut self) -> Result<[u8; COUNT], NotDescribed> {
        let taken = self.bytes.get(self.at..).and_then(|rest| rest.first_chunk()).ok_or(NotDescribed::Cut)?;
        self.at += COUNT;
        Ok(*taken)
    }

    fn number(&mut self) -> Result<u32, NotDescribed> {
        self.take().map(u32::from_le_bytes)
    }

    fn numbers<const COUNT: usize>(&mut self) -> Result<[u32; COUNT], NotDescribed> {
        let mut numbers = [0; COUNT];
        for number in &mut numbers {
            *number = self.number()?;
        }
        Ok(numbers)
    }

    fn pass_over(&mut self, number_count: usize) {
        self.at += number_count * size_of::<u32>();
    }

    fn named_alone(&mut self) -> Result<u64, NotDescribed> {
        self.align(8);
        self.take().map(u64::from_le_bytes)
    }

    /// An address and a count behind it, of which the lower half counts.
    fn named(&mut self) -> Result<Named, NotDescribed> {
        let at = self.named_alone()?;
        Ok(Named { at, count: self.number().and_then(|count| self.number().map(|_| count.into()))? })
    }
}

const MOST_TARGETS: usize = 8;

/// `D3D12_BLEND_DESC`: whether alpha covers samples, and each target as blended.
fn blending(reader: &mut Reader<'_>) -> Result<(bool, [DescribedTarget; MOST_TARGETS]), NotDescribed> {
    let [alpha_covers, each_its_own] = reader.numbers()?;
    let mut targets = [DescribedTarget { format: 0, blending: None, write_mask: 0 }; MOST_TARGETS];
    for target in &mut targets {
        let [blends, _logic, source, into, operation, source_alpha, into_alpha, operation_alpha, _which_logic, write_mask] =
            reader.numbers()?;
        let described = DescribedBlending { colour: [source, into, operation], alpha: [source_alpha, into_alpha, operation_alpha] };
        *target = DescribedTarget { format: 0, blending: (blends != 0).then_some(described), write_mask: write_mask as u8 };
    }
    if each_its_own == 0 {
        targets = [targets[0]; MOST_TARGETS];
    }
    Ok((alpha_covers != 0, targets))
}

/// `D3D12_PIPELINE_STATE_STREAM_DESC`: the bytes it names.
pub fn render(stream: &[u8]) -> Result<RenderDescription, NotDescribed> {
    let mut reader = Reader { bytes: stream, at: 0 };
    let (mut vertex, mut mesh, mut pixel, mut elements) = (None, None, None, None);
    let mut targets = [DescribedTarget { format: 0, blending: None, write_mask: 0xf }; MOST_TARGETS];
    let mut formats = ([0; MOST_TARGETS], 0);
    let mut state = DescribedState { sample_count: 1, ..DescribedState::default() };
    while reader.at < stream.len() {
        match reader.number()? {
            // The root signature.
            0 => _ = reader.named_alone()?,
            1 => vertex = reader.named()?.some(),
            2 => pixel = reader.named()?.some(),
            24 => mesh = reader.named()?.some(),
            other @ (3..=5 | 23) => {
                let name = ["domain", "hull", "geometry"].get(other as usize - 3).unwrap_or(&"amplification");
                if reader.named()?.some().is_some() {
                    return Err(NotDescribed::Stage(name));
                }
            }
            8 => (state.alpha_to_coverage, targets) = blending(&mut reader)?,
            12 => elements = reader.named()?.some(),
            14 => state.topology = reader.number()?,
            15 => formats = (reader.numbers()?, reader.number()? as usize),
            17 => [state.sample_count, _] = reader.numbers()?,
            // The mask of samples, the index that cuts a strip, the depth format, the nodes
            // and the flags; the raster state; the depth state in both forms.
            9 | 13 | 16 | 18 | 20 => reader.pass_over(1),
            10 => reader.pass_over(11),
            11 => reader.pass_over(13),
            21 => reader.pass_over(14),
            other => return Err(NotDescribed::Part(other)),
        }
        reader.align(8);
    }
    for (target, format) in targets.iter_mut().zip(formats.0).take(formats.1) {
        target.format = format;
        state.targets.push(*target);
    }
    let first = mesh.map(FirstStage::Mesh).or(vertex.map(FirstStage::Vertex)).ok_or(NotDescribed::NoFirstProgram)?;
    Ok(RenderDescription { first, pixel, elements, state })
}

/// `D3D12_COMPUTE_PIPELINE_STATE_DESC`: its program. The root signature before it is not read.
pub fn compute(description: &[u8; COMPUTE_BYTE_COUNT]) -> Result<Named, NotDescribed> {
    Reader { bytes: description, at: 8 }.named()?.some().ok_or(NotDescribed::NoFirstProgram)
}

/// As much of it as is read.
pub const COMPUTE_BYTE_COUNT: usize = 24;

/// `D3D12_INPUT_ELEMENT_DESC`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct InputElement {
    semantic: *const c_char,
    semantic_index: u32,
    format: u32,
    slot: u32,
    byte_offset: u32,
    is_of_an_instance: u32,
    instances_a_value: u32,
}

/// # Safety
/// `elements` names `InputElement`s of the game's, each with a name that ends.
pub unsafe fn vertex_elements(elements: Named) -> Vec<VertexElement> {
    const BEHIND_THE_ONE_BEFORE: u32 = u32::MAX;
    // SAFETY: as the caller says.
    let elements = unsafe { std::slice::from_raw_parts(elements.at as *const InputElement, elements.count as usize) };
    let described = |element: &InputElement| {
        // SAFETY: as the caller says.
        let name = unsafe { CStr::from_ptr(element.semantic) }.to_string_lossy().to_ascii_lowercase();
        VertexElement {
            semantic: format!("{name}{}", element.semantic_index),
            format: element.format,
            slot: element.slot,
            byte_offset: (element.byte_offset != BEHIND_THE_ONE_BEFORE).then_some(element.byte_offset),
            instances_a_value: (element.is_of_an_instance != 0).then_some(element.instances_a_value),
        }
    };
    elements.iter().map(described).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The one stream the game writes, 0x2B0 bytes: every part at its place.
    fn stream(numbers: &[(usize, u32)]) -> Vec<u8> {
        const KINDS: [(usize, u32); 15] = [
            (0x00, 0),
            (0x10, 1),
            (0x28, 2),
            (0x40, 3),
            (0x58, 4),
            (0x70, 5),
            (0x88, 8),
            (0x1d8, 9),
            (0x1e0, 10),
            (0x210, 21),
            (0x250, 17),
            (0x260, 12),
            (0x278, 14),
            (0x280, 15),
            (0x2a8, 16),
        ];
        let mut bytes = vec![0; 0x2b0];
        for (at, number) in KINDS.iter().chain(numbers) {
            bytes[*at..at + 4].copy_from_slice(&number.to_le_bytes());
        }
        bytes
    }

    const PROGRAMS: [(usize, u32); 6] = [(0x18, 0x1000), (0x20, 64), (0x30, 0x2000), (0x38, 32), (0x254, 4), (0x27c, 3)];

    #[test]
    fn the_games_stream_is_read_part_by_part() {
        let blending = [(0x94, 1), (0x9c, 5), (0xa0, 17), (0xa4, 1), (0xa8, 2), (0xac, 1), (0xb0, 1), (0xb8, 0xf), (0xe0, 7)];
        let rest = [(0x90, 1), (0x268, 0x3000), (0x270, 2), (0x284, 28), (0x288, 2), (0x2a4, 2)];
        let described = render(&stream(&[&PROGRAMS[..], &blending, &rest].concat())).unwrap();
        assert!(described.has_a_second_source());
        let blended = DescribedBlending { colour: [5, 17, 1], alpha: [2, 1, 1] };
        let expected = RenderDescription {
            first: FirstStage::Vertex(Named { at: 0x1000, count: 64 }),
            pixel: Some(Named { at: 0x2000, count: 32 }),
            elements: Some(Named { at: 0x3000, count: 2 }),
            state: DescribedState {
                targets: vec![
                    DescribedTarget { format: 28, blending: Some(blended), write_mask: 0xf },
                    DescribedTarget { format: 2, blending: None, write_mask: 7 },
                ],
                alpha_to_coverage: false,
                sample_count: 4,
                topology: 3,
                vertex_elements: vec![],
            },
        };
        assert_eq!(described, expected);
    }

    #[test]
    fn what_the_layer_cannot_draw_is_refused_by_name() {
        let with = |numbers: &[(usize, u32)]| render(&stream(&[&PROGRAMS[..], numbers].concat()));
        assert_eq!(with(&[(0x78, 0x9000), (0x80, 8)]), Err(NotDescribed::Stage("geometry")));
        assert_eq!(with(&[(0x58, 23), (0x60, 0x9000), (0x68, 8)]), Err(NotDescribed::Stage("amplification")));
        assert_eq!(with(&[(0x2a8, 99)]), Err(NotDescribed::Part(99)));
        assert_eq!(render(&stream(&[])), Err(NotDescribed::NoFirstProgram));
        assert_eq!(render(&stream(&PROGRAMS)[..0x2a0]), Err(NotDescribed::Cut));
        assert!(matches!(with(&[(0x10, 24)]).unwrap().first, FirstStage::Mesh(_)));
    }

    #[test]
    fn a_vertex_element_has_its_semantic_in_small_letters_with_its_number() {
        let element = InputElement {
            semantic: c"TEXCOORD".as_ptr(),
            semantic_index: 3,
            format: 16,
            slot: 1,
            byte_offset: u32::MAX,
            is_of_an_instance: 1,
            instances_a_value: 2,
        };
        // SAFETY: the element stands here, and its name ends.
        let read = unsafe { vertex_elements(Named { at: (&raw const element) as u64, count: 1 }) };
        let expected = VertexElement { semantic: "texcoord3".into(), format: 16, slot: 1, byte_offset: None, instances_a_value: Some(2) };
        assert_eq!(read, [expected]);
    }
}
