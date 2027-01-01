//! Apple's shader converter, in the host's macOS half: a program of Microsoft's intermediate
//! language becomes a library of Metal's. Each program is converted in a process beside the
//! game's (`native/src/converters.rs`), so several are at once.
use crate::native::enter;
use host_native::conversion::{Answer, Element, Program};
use host_native::{ConvertProgram, ConvertedFor, Entry, TakeAnswer};
use graphics_layer_metal::translated_pipeline::VertexElement;

/// What programs are converted for: another converter or GPU converts them all again.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Target {
    pub converter: u64,
    pub gpu_family: u32,
}

impl Target {
    /// Of this Mac; nothing where there is no converter or no GPU of Apple's.
    pub fn of_this_mac() -> Option<Self> {
        let mut words = ConvertedFor::default();
        // SAFETY: the entry writes its words and nothing else.
        unsafe { enter(Entry::ConvertedFor, &mut words) }.then_some(Self { converter: words.converter, gpu_family: words.gpu_family })
    }

    /// Whether the programs add a sampler's bias themselves: samplers have one of their own
    /// from `MTLGPUFamilyApple10` on, and the converter is told the family.
    pub fn programs_add_the_bias(self) -> bool {
        const APPLE_10: u32 = 1010;
        self.gpu_family < APPLE_10
    }

    /// Whether the GPU has 64-bit atomic operations on textures: from `MTLGPUFamilyApple9` on
    /// (the M3). For an older one the programs do them under locks.
    pub fn has_wide_atomics(self) -> bool {
        const APPLE_9: u32 = 1009;
        self.gpu_family >= APPLE_9
    }
}

/// As what a program is converted (`Program::stage`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(u32)]
pub enum As {
    ItsOwnStage = 0,
    /// A vertex program as an object stage, with the program behind it as its mesh stage.
    ObjectStage = 1,
    MeshStage = 2,
}

#[derive(Clone, Copy, Debug)]
pub struct Asked<'a> {
    /// With its root signature.
    pub container: &'a [u8],
    pub made: As,
    /// The second colour a pixel program writes is the second source of the first one's
    /// blending.
    pub has_a_second_source: bool,
    /// For an object stage, which fetches its vertices itself.
    pub elements: &'a [VertexElement],
}

/// The name of a semantic and the number behind it.
fn semantic_and_index(semantic: &str) -> (&str, u32) {
    let name = semantic.trim_end_matches(|letter: char| letter.is_ascii_digit());
    (name, semantic[name.len()..].parse().unwrap_or(0))
}

/// Waits for one of the converter's processes; up to seconds.
pub fn convert(asked: Asked<'_>, target: Target) -> Answer {
    /// `D3D12_APPEND_ALIGNED_ELEMENT`.
    const BEHIND_THE_ONE_BEFORE: u32 = u32::MAX;
    let elements = asked.elements.iter().map(|element| {
        let (semantic, semantic_index) = semantic_and_index(&element.semantic);
        Element {
            semantic: semantic.into(),
            semantic_index,
            format: element.format,
            slot: element.slot,
            byte_offset: element.byte_offset.unwrap_or(BEHIND_THE_ONE_BEFORE),
            instances_a_value: element.instances_a_value.unwrap_or(0),
            is_of_an_instance: element.instances_a_value.is_some(),
        }
    });
    let program = Program {
        container: asked.container,
        stage: asked.made as u32,
        has_a_second_source: asked.has_a_second_source,
        gpu_family: target.gpu_family,
        elements: elements.collect(),
    };
    let request = postcard::to_stdvec(&program).map_err(|why| why.to_string())?;
    let mut words = ConvertProgram { request: request.as_ptr(), request_byte_count: request.len() as u64, answer: 0, answer_byte_count: 0 };
    // SAFETY: the request stands during the call.
    let went_well = unsafe { enter(Entry::ConvertProgram, &mut words) };
    if words.answer == 0 {
        return Err("the host's macOS half is not there".into());
    }
    let mut answer = vec![0; words.answer_byte_count as usize];
    // SAFETY: the answer just given, and room for it.
    unsafe { enter(Entry::TakeAnswer, &mut TakeAnswer { answer: words.answer, out: answer.as_mut_ptr() }) };
    if went_well {
        postcard::from_bytes(&answer).map_err(|why| why.to_string())?
    } else {
        Err(String::from_utf8_lossy(&answer).into_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_semantic_is_parted_from_its_number() {
        assert_eq!(["position0", "texcoord12", "normal"].map(semantic_and_index), [("position", 0), ("texcoord", 12), ("normal", 0)]);
    }
}
