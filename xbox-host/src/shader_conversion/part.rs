//! The programs of a pipeline that are translated and converted as one: a program alone, a
//! mesh program with the pixel program that reads it, or a vertex program with what adds the
//! fourth corner to its rectangles.
//!
//! A part is what is kept on the disk: many pipelines share one, and a pixel program is asked
//! for with many vertex programs.
use super::converter::{self, Asked, Target};
use super::made_directly;
use super::stage::{self, NotTranslated, Reads, TranslatedStage};
use super::toolchain_optimizer;
use super::{profile, profile::Translation};
use host_native::conversion::Converted;
use graphics_layer_metal::list::Size;
use graphics_layer_metal::translated_pipeline::{TranslatedFunction, TranslatedProgram, TranslatedRectangles, VertexElement, VertexInput};
use serde::{Deserialize, Serialize};
use std::ffi::CString;
use std::sync::Arc;

/// A program as the game hands it over.
pub type Container = Arc<[u8]>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// A compute or a vertex program.
    Alone(Container),
    Pixel {
        program: Container,
        has_a_second_source: bool,
    },
    Mesh {
        mesh: Container,
        pixel: Option<Container>,
        has_a_second_source: bool,
    },
    Rectangles {
        vertex: Container,
        elements: Vec<VertexElement>,
    },
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum NotConverted {
    #[error(transparent)]
    NotTranslated(#[from] NotTranslated),
    #[error("Apple's converter: {0}")]
    ByTheConverter(String),
    #[error("what the converter says of it is not understood: {0}")]
    WhatIsSaid(String),
}

/// A converted program as it is kept.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConvertedProgram {
    pub reads: Reads,
    pub said: Said,
    name: String,
    fetch: Vec<u8>,
    library: Vec<u8>,
}

/// What the converter says of a program, as far as a pipeline needs it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Said {
    #[serde(alias = "tg_size", alias = "num_threads")]
    pub threads: Size,
    vertex_inputs: Vec<Input>,
    vertex_output_size_in_bytes: u32,
    max_payload_size_in_bytes: u32,
    max_input_primitives_per_mesh_threadgroup: u32,
    instance_count: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Input {
    name: String,
    index: u32,
}

impl Said {
    fn read(reflection: &str) -> Result<Self, NotConverted> {
        #[derive(Deserialize)]
        struct Reflection {
            state: Said,
        }
        serde_json::from_str(reflection).map(|read: Reflection| read.state).map_err(|why| NotConverted::WhatIsSaid(why.to_string()))
    }

    pub fn inputs(&self) -> Vec<VertexInput> {
        self.vertex_inputs.iter().map(|input| VertexInput { semantic: input.name.to_ascii_lowercase(), index: input.index }).collect()
    }
}

impl ConvertedProgram {
    fn of(reads: Reads, converted: Converted) -> Result<Self, NotConverted> {
        let said = Said::read(&converted.reflection)?;
        Ok(Self { reads, said, name: converted.name, fetch: converted.fetch, library: converted.library })
    }

    pub fn library_byte_count(&self) -> usize {
        self.library.len()
    }

    fn function(library: Vec<u8>, name: String) -> TranslatedFunction {
        TranslatedFunction { library, name: CString::new(name).unwrap_or_default() }
    }

    pub fn program(self) -> Result<TranslatedProgram, NotTranslated> {
        let layout = Some(self.reads.layout()?);
        // The converter names every program alike: what it made tells them apart, in every run.
        let name = blake3::hash(&self.library).to_hex()[..16].into();
        Ok(TranslatedProgram { name, layout, memory_use: self.reads.memory_use.into(), function: Self::function(self.library, self.name) })
    }

    /// The vertex program as an object stage, with `corner` as the mesh stage behind it. The
    /// converter names the functions so (versions 4.0.3 and 4.4.0).
    pub fn rectangles(mut self, corner: Self) -> Result<TranslatedRectangles, NotTranslated> {
        self.name.push_str(".dxil_irconverter_object_shader");
        let fetch = std::mem::take(&mut self.fetch);
        let reads_vertices = !self.said.vertex_inputs.is_empty();
        Ok(TranslatedRectangles {
            vertex_output_byte_count: self.said.vertex_output_size_in_bytes,
            payload_byte_count: corner.said.max_payload_size_in_bytes,
            triangles_per_mesh_threadgroup: corner.said.max_input_primitives_per_mesh_threadgroup,
            runs_of_the_mesh_stage: corner.said.instance_count,
            fetch_of_a_vertex: reads_vertices.then(|| Self::function(fetch, "irconverter_stage_in_shader".into())),
            mesh: Self::function(corner.library, corner.name),
            program: self.program()?,
        })
    }
}

/// Rises when what is kept has another form or is made another way here.
const FORM: u32 = 2;

impl Part {
    fn containers(&self) -> [Option<&Container>; 2] {
        match self {
            Self::Alone(program) | Self::Pixel { program, .. } => [Some(program), None],
            Self::Mesh { mesh, pixel, .. } => [Some(mesh), pixel.as_ref()],
            Self::Rectangles { vertex, .. } => [Some(vertex), None],
        }
    }

    fn has_a_second_source(&self) -> bool {
        matches!(self, Self::Pixel { has_a_second_source: true, .. } | Self::Mesh { has_a_second_source: true, .. })
    }

    fn elements(&self) -> &[VertexElement] {
        if let Self::Rectangles { elements, .. } = self { elements } else { &[] }
    }

    fn translation(&self, target: Target) -> Translation {
        profile::translation_of(self.containers()[0].map_or(&[], |container| container), target)
    }

    /// Our own program in place of the translation's, where one is written and asked for
    /// (`GRAPHICS_LAYER_OWN_PROGRAMS`): for a compute program.
    fn own_program(&self) -> Option<&'static own_shaders::OwnProgram> {
        let Self::Alone(program) = self else { return None };
        own_shaders::in_place_of(&blake3::hash(program).to_hex()[..16], own_shaders::Stage::Compute)
    }

    /// The way through Apple's toolchain of a compute program on the list of those it makes faster, where the trial is on.
    fn way_through_the_toolchain(&self) -> Option<toolchain_optimizer::Way> {
        let Self::Alone(program) = self else { return None };
        toolchain_optimizer::way_asked_for(&blake3::hash(program).to_hex()[..16])
    }

    /// The same for the same programs, in every run and whatever they are converted for.
    pub fn identity(&self) -> blake3::Hash {
        let mut hash = blake3::Hasher::new();
        for container in self.containers() {
            let container = container.map_or(&[][..], |container| container);
            hash.update(&container.len().to_le_bytes()).update(container);
        }
        let kind = std::mem::discriminant(self);
        hash.update(format!("{kind:?} {} {:?}", self.has_a_second_source(), self.elements()).as_bytes());
        hash.finalize()
    }

    /// What it is kept by: another translator, option, converter or GPU makes it anew.
    pub fn key(&self, target: Target) -> blake3::Hash {
        let optimizer = self.way_through_the_toolchain().map_or(String::new(), |way| format!(" toolchain {way:?}"));
        let made_by = format!("{FORM} {} {target:?} {:?}{optimizer}", hayt_shader::SOURCE_HASH, self.translation(target));
        let own = self.own_program().map_or(&[][..], |own| own.library);
        blake3::Hasher::new().update(self.identity().as_bytes()).update(made_by.as_bytes()).update(own).finalize()
    }

    /// The first step: for any thread.
    pub fn translated(&self, target: Target) -> Result<Vec<TranslatedStage>, NotTranslated> {
        let has_a_second_source = self.has_a_second_source();
        self.translation(target).with_its_fixes(|options| match (self, hayt_shader::emit::Options { dual_source: has_a_second_source, ..options }) {
            (Self::Alone(program) | Self::Pixel { program, .. } | Self::Rectangles { vertex: program, .. }, options) => {
                Ok(vec![stage::translated(program, options)?])
            }
            (Self::Mesh { mesh, pixel, .. }, options) => stage::translated_together(mesh, pixel.as_deref(), options),
        })
    }

    /// The second step, one part at a time.
    pub fn converted(&self, stages: Vec<TranslatedStage>, target: Target) -> Result<Vec<ConvertedProgram>, NotConverted> {
        let is_for_rectangles = matches!(self, Self::Rectangles { .. });
        let corner = if is_for_rectangles { stages.first().map(stage::fourth_corner_behind).transpose()? } else { None };
        let as_its_stage = if is_for_rectangles { converter::As::ObjectStage } else { converter::As::ItsOwnStage };
        let is_pixel = |place: usize| place == 1 || matches!(self, Self::Pixel { .. });
        let mut programs = Vec::with_capacity(2);
        for (place, stage) in stages.into_iter().enumerate() {
            let has_a_second_source = self.has_a_second_source() && is_pixel(place);
            // A rectangle's vertex program runs as an object stage, which the converter alone makes.
            if let Some(mut made) = made_directly::library_in(&stage.container).filter(|_| !is_for_rectangles) {
                // What the translation reads stays: our program takes the same arguments.
                if let Some(own) = self.own_program() {
                    (made.library, made.name) = (own.library.to_vec(), own_shaders::ENTRY.into());
                }
                if let Some(way) = self.way_through_the_toolchain()
                    && let Some(better) = toolchain_optimizer::through(way, &made.library)
                {
                    made.library = better;
                }
                programs.push(ConvertedProgram::of(stage.reads, made)?);
                continue;
            }
            let asked = Asked { container: &stage.container, made: as_its_stage, has_a_second_source, elements: self.elements() };
            let converted = converter::convert(asked, target).map_err(NotConverted::ByTheConverter)?;
            programs.push(ConvertedProgram::of(stage.reads, converted)?);
        }
        if let Some(container) = corner {
            let asked = Asked { container: &container, made: converter::As::MeshStage, has_a_second_source: false, elements: &[] };
            let converted = converter::convert(asked, target).map_err(NotConverted::ByTheConverter)?;
            programs.push(ConvertedProgram::of(Reads::default(), converted)?);
        }
        Ok(programs)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_a_part_is_made_with_is_in_its_key() {
        let target = Target { converter: 1, gpu_family: 1009 };
        let [one, other]: [Container; 2] = [[1, 2].into(), [3].into()];
        let mesh = |pixel, has_a_second_source| Part::Mesh { mesh: one.clone(), pixel, has_a_second_source };
        let element = VertexElement { semantic: "position0".into(), format: 2, slot: 0, byte_offset: None, instances_a_value: None };
        let parts = [
            Part::Alone(one.clone()),
            Part::Alone(other.clone()),
            Part::Pixel { program: one.clone(), has_a_second_source: false },
            Part::Pixel { program: one.clone(), has_a_second_source: true },
            mesh(None, false),
            mesh(Some(other.clone()), false),
            mesh(Some(other), true),
            Part::Rectangles { vertex: one.clone(), elements: vec![] },
            Part::Rectangles { vertex: one, elements: vec![element] },
        ];
        let mut keys: Vec<_> = parts.iter().map(|part| *part.key(target).as_bytes()).collect();
        keys.push(*parts[0].key(Target { converter: 2, ..target }).as_bytes());
        keys.push(*parts[0].key(Target { gpu_family: 1010, ..target }).as_bytes());
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), count);
    }

    #[test]
    fn what_the_converter_says_is_read_for_every_stage() {
        let mesh =
            r#"{"EntryPoint":"main","state":{"max_payload_size_in_bytes":16256,"num_threads":[128,1,1],"primitive_topology":"Triangle"}}"#;
        let vertex = r#"{"state":{"vertex_inputs":[{"columnCount":2,"index":3,"name":"POSITION0"}],"vertex_output_size_in_bytes":32}}"#;
        assert_eq!(Said::read(mesh).unwrap().threads, [128, 1, 1]);
        assert_eq!(Said::read(vertex).unwrap().inputs(), [VertexInput { semantic: "position0".into(), index: 3 }]);
        assert_eq!(Said::read(r#"{"state":{"tg_size":[8,4,2]}}"#).unwrap().threads, [8, 4, 2]);
        assert!(Said::read("{}").is_err());
    }
}
