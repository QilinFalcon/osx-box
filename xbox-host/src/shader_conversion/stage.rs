//! One program of the game, translated: the container Apple's converter takes, and where its
//! stage gets each argument from.
//!
//! The converter lays a program's arguments out in the order of the root signature in its
//! container. `parameters_of` says that order once, for the signature and for the layer.
use super::memory_use;
use graphics_layer_metal::arguments::{AddressSource, FixedSampler, LaidOutParameter, LaidOutStage, RayAddress, WordSource};
use graphics_layer_metal::memory_use::MemoryUseOfStages;
use serde::{Deserialize, Serialize};
use std::sync::Arc;
use hayt_shader::emit::root::{Param, ParamKind, RootLayout, RootSampler, Visibility, with_root_signature};
use hayt_shader::emit::{self, HostShader, Options, StaticSampler, queries};
use hayt_shader::{Container, FourCC, RootType, ShaderError, gfx10, native_programs};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum NotTranslated {
    #[error(transparent)]
    Program(#[from] ShaderError),
    #[error("the program has no container a root signature fits in")]
    Container,
    #[error("a word of kind {0:?} the layer has no source for")]
    Word(RootType),
    #[error("a pixel program that reads how an input differs from vertex to vertex")]
    DifferencesBetweenVertices,
    #[error("a ray structure whose view the program does not name")]
    RayStructure,
}

/// A program, before it is converted.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TranslatedStage {
    /// With its root signature.
    pub container: Vec<u8>,
    pub reads: Reads,
}

/// What a translated program reads, by which its arguments are laid out. It is kept with the
/// converted program.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reads {
    words: Vec<Word>,
    word_count: u32,
    /// The console's four words of every fixed sampler, and the filter it has in the program,
    /// which may compare where the words do not say so.
    samplers: Vec<([u32; 4], u32)>,
    constant_buffers: Vec<u8>,
    read_buffers: Vec<u8>,
    written_buffers: Vec<u8>,
    finds_memory: bool,
    marks_written_pages: bool,
    view_addresses: bool,
    marks_views: bool,
    takes_views_by_number: bool,
    traces: bool,
    pub memory_use: memory_use::Kept,
}

/// A word of the block of words a program reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Word {
    place: u32,
    kind: Kind,
    /// Of the root signature of the game.
    parameter: u8,
    word: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
enum Kind {
    Constant,
    Table,
    Descriptor,
    OfTheHost(u32),
}

impl TryFrom<RootType> for Kind {
    type Error = NotTranslated;

    fn try_from(root: RootType) -> Result<Self, NotTranslated> {
        Ok(match root {
            RootType::Constants => Self::Constant,
            RootType::Table => Self::Table,
            RootType::Descriptor => Self::Descriptor,
            RootType::Other(kind) => Self::OfTheHost(kind),
            _ => return Err(NotTranslated::Word(root)),
        })
    }
}

impl Reads {
    fn of(program: &HostShader, memory_use: MemoryUseOfStages) -> Result<Self, NotTranslated> {
        let word =
            |word: &emit::UserData| Ok(Word { place: word.index, kind: word.root.try_into()?, parameter: word.slot, word: word.dword });
        Ok(Self {
            words: program.user_data.iter().map(word).collect::<Result<_, NotTranslated>>()?,
            word_count: program.user_data_dwords(),
            samplers: program.samplers.iter().copied().zip(program.static_samplers.iter().map(|sampler| sampler.filter)).collect(),
            constant_buffers: program.root_cbvs.clone(),
            read_buffers: program.root_srvs.clone(),
            written_buffers: program.root_uavs.clone(),
            finds_memory: program.memory,
            marks_written_pages: program.memory_writes,
            view_addresses: program.view_addresses,
            marks_views: program.view_marks,
            takes_views_by_number: program.heap,
            traces: program.uses_ray_queries(),
            memory_use: memory_use.into(),
        })
    }

    /// Where the layer gets each argument from.
    pub fn layout(&self) -> Result<Arc<LaidOutStage>, NotTranslated> {
        let parameters = parameters_of(self)?.into_iter().map(|parameter| parameter.1).collect();
        let fixed_samplers = samplers_of(self).map(|sampler| sampler.1).collect();
        Ok(Arc::new(LaidOutStage { parameters, fixed_samplers, takes_views_by_number: self.takes_views_by_number, traces: self.traces }))
    }

    fn root_signature(&self, is_compute: bool) -> Result<Vec<u8>, NotTranslated> {
        let params = parameters_of(self)?.into_iter().map(|parameter| parameter.0).collect();
        let samplers = samplers_of(self).map(|sampler| sampler.0).collect();
        Ok(RootLayout { params, samplers, flags: RootLayout::flags_for(is_compute) }.serialize())
    }
}

type Parameter = (Param, LaidOutParameter);

fn source_of(word: &Word) -> Result<WordSource, NotTranslated> {
    let parameter = word.parameter;
    Ok(match (word.kind, word.word) {
        (Kind::Constant, word) => WordSource::Constant { parameter, word },
        (Kind::Table, _) => WordSource::TablePlace { parameter },
        (Kind::Descriptor, 0 | 1) => WordSource::AddressHalf { parameter, high: word.word == 1 },
        (Kind::Descriptor, emit::ROOT_SRV_VIEW) => WordSource::RootViewIndex { parameter, written: false },
        (Kind::Descriptor, emit::ROOT_UAV_VIEW) => WordSource::RootViewIndex { parameter, written: true },
        (Kind::Descriptor, emit::ROOT_VIEW_OFFSET) => WordSource::RootViewOffset { parameter },
        // The layer counts threads in the one direction the game counts them in.
        (Kind::OfTheHost(emit::USER_DISPATCH_THREADS), 0) => WordSource::ThreadCount,
        (Kind::OfTheHost(emit::USER_FRAME_SECONDS), _) => WordSource::FrameSeconds,
        // Names a ray structure for the host; the program does not read the word.
        (Kind::OfTheHost(kind), _) if structure_of(kind).is_some() => WordSource::Zero,
        (Kind::OfTheHost(kind), _) => return Err(NotTranslated::Word(RootType::Other(kind))),
        (Kind::Descriptor, _) => return Err(NotTranslated::Word(RootType::Descriptor)),
    })
}

/// Which ray structure of the program a word of this kind names.
fn structure_of(kind: u32) -> Option<u8> {
    kind.checked_sub(queries::USER_STRUCTURE).filter(|number| *number < u32::from(queries::STRUCTURES)).map(|number| number as u8)
}

fn words_of(reads: &Reads) -> Result<Vec<WordSource>, NotTranslated> {
    let mut words = vec![WordSource::Zero; reads.word_count as usize];
    for word in &reads.words {
        words[word.place as usize] = source_of(word)?;
    }
    Ok(words)
}

/// The view that names ray structure `number`: the parameter of its table, and which view of
/// the table it is.
fn view_of_a_structure(reads: &Reads, number: u8) -> Result<(u8, u32), NotTranslated> {
    const WORDS_OF_A_VIEW: u32 = 8;
    let names_it = |word: &&Word| matches!(word.kind, Kind::OfTheHost(kind) if structure_of(kind) == Some(number));
    let word = reads.words.iter().find(names_it).filter(|word| word.word.is_multiple_of(WORDS_OF_A_VIEW));
    word.map(|word| (word.parameter, word.word / WORDS_OF_A_VIEW)).ok_or(NotTranslated::RayStructure)
}

fn read_buffer(reads: &Reads, register: u8) -> Result<AddressSource, NotTranslated> {
    const STRUCTURES: std::ops::Range<u8> = queries::SLOT_STRUCTURE..queries::SLOT_STRUCTURE + queries::STRUCTURES;
    Ok(match register {
        emit::VIEW_STRIDES => AddressSource::StridesBySlot,
        register if STRUCTURES.contains(&register) => {
            let (parameter, view) = view_of_a_structure(reads, register - queries::SLOT_STRUCTURE)?;
            AddressSource::Rays(RayAddress::HeaderOfTheTopLevel { parameter, view })
        }
        parameter => AddressSource::RootBuffer { parameter, written: false },
    })
}

fn written_buffer(reads: &Reads, register: u8) -> Result<AddressSource, NotTranslated> {
    const INSTANCES: std::ops::Range<u8> = queries::SLOT_INSTANCES..queries::SLOT_INSTANCES + queries::STRUCTURES;
    Ok(match register {
        queries::SLOT_POOL => AddressSource::Rays(RayAddress::PoolOfTriangles),
        register if INSTANCES.contains(&register) => {
            let (parameter, view) = view_of_a_structure(reads, register - queries::SLOT_INSTANCES)?;
            AddressSource::Rays(RayAddress::TrianglesOfTheInstances { parameter, view })
        }
        parameter => AddressSource::RootBuffer { parameter, written: true },
    })
}

/// The parameters of the program in the order of its root signature, each with its source.
fn parameters_of(reads: &Reads) -> Result<Vec<Parameter>, NotTranslated> {
    let parameter = |kind, register: u32, space, laid_out| (Param { kind, register, space, visibility: Visibility::All }, laid_out);
    let buffer = |kind, register: u8, source| parameter(kind, register.into(), emit::ROOT_CBV_SPACE, LaidOutParameter::Address(source));
    let table = |kind, register, source| parameter(kind, register, emit::MEMORY_SPACE, LaidOutParameter::Address(source));

    let mut parameters = Vec::new();
    let words = words_of(reads)?;
    if !words.is_empty() {
        let kind = ParamKind::Constants { dwords: words.len() as u32 };
        parameters.push(parameter(kind, 0, emit::USER_DATA_SPACE, LaidOutParameter::Words(words)));
    }
    for register in &reads.constant_buffers {
        parameters.push(buffer(ParamKind::Cbv, *register, AddressSource::RootBuffer { parameter: *register, written: false }));
    }
    for register in &reads.read_buffers {
        parameters.push(buffer(ParamKind::Srv, *register, read_buffer(reads, *register)?));
    }
    for register in &reads.written_buffers {
        parameters.push(buffer(ParamKind::Uav, *register, written_buffer(reads, *register)?));
    }
    let tables = [
        (reads.finds_memory, ParamKind::Srv, 0, AddressSource::PageTable),
        (reads.marks_written_pages, ParamKind::Uav, 0, AddressSource::WrittenPages),
        (reads.view_addresses, ParamKind::Srv, 1, AddressSource::ViewAddressesBySlot),
        (reads.marks_views, ParamKind::Srv, emit::VIEW_MARKS, AddressSource::MarksBySlot),
        (reads.marks_views, ParamKind::Uav, emit::VIEW_WRITES, AddressSource::Writes),
    ];
    parameters.extend(tables.into_iter().filter(|table| table.0).map(|(_, kind, register, source)| table(kind, register, source)));
    Ok(parameters)
}

fn samplers_of(reads: &Reads) -> impl Iterator<Item = (RootSampler, FixedSampler)> {
    const COMPARES: u32 = 0x80;
    reads.samplers.iter().enumerate().map(|(register, (words, filter))| {
        let sampler = StaticSampler { filter: *filter, ..StaticSampler::from_words(*words) };
        let of_the_signature =
            RootSampler { sampler, filter: *filter, register: register as u32, space: emit::SAMPLER_SPACE, visibility: Visibility::All };
        (of_the_signature, FixedSampler { words: *words, compares: filter & COMPARES != 0 })
    })
}

fn memory_use_of(container: &[u8]) -> Result<MemoryUseOfStages, ShaderError> {
    let container = Container::parse(container)?;
    let part = container.part(FourCC::DXIL).or(container.part(FourCC::ACCC));
    let Some(program) = part.map(|part| native_programs(part.data)).transpose()?.and_then(|programs| programs.into_iter().next()) else {
        return Ok(MemoryUseOfStages::NOT_KNOWN);
    };
    let instructions = gfx10::decode(&program.patched_code())?;
    Ok(memory_use::of_instructions(instructions.iter().filter_map(|instruction| instruction.name())))
}

/// `container` is the program as the game hands it over.
pub fn translated(container: &[u8], options: Options) -> Result<TranslatedStage, NotTranslated> {
    with_its_root_signature(&emit::translate_with(container, options)?, memory_use_of(container)?)
}

/// A mesh program with the pixel program behind it: what the pixel program does not read is
/// left out of the vertices, which have little room on Metal.
pub fn translated_together(mesh: &[u8], pixel: Option<&[u8]>, options: Options) -> Result<Vec<TranslatedStage>, NotTranslated> {
    /// The rows of the outputs in the order that takes the least room, without the distances
    /// that never clip: of the exact ways the one that makes the smallest vertices.
    const SMALLEST_EXACT_ROWS: u8 = 8;
    let (mesh_program, pixel_program) = emit::translate_linked(mesh, pixel, options, SMALLEST_EXACT_ROWS)?;
    let mut stages = vec![with_its_root_signature(&mesh_program, memory_use_of(mesh)?)?];
    if let (Some(program), Some(container)) = (pixel_program, pixel) {
        stages.push(with_its_root_signature(&program, memory_use_of(container)?)?);
    }
    Ok(stages)
}

/// The program that adds the fourth corner to the rectangles of a translated vertex program:
/// a container for the converter.
pub fn fourth_corner_behind(vertex: &TranslatedStage) -> Result<Vec<u8>, NotTranslated> {
    Ok(emit::rectangle_gs(&vertex.container)?)
}

fn with_its_root_signature(program: &HostShader, memory_use: MemoryUseOfStages) -> Result<TranslatedStage, NotTranslated> {
    if program.stage == hayt_shader::HwStage::Ps && emit::needs_vertex_deltas(&program.dxil) {
        return Err(NotTranslated::DifferencesBetweenVertices);
    }
    let reads = Reads::of(program, memory_use)?;
    // The layer's side of it is told first: a word nobody has is no program.
    let signature = reads.root_signature(program.stage == hayt_shader::HwStage::Cs)?;
    let container = with_root_signature(&program.dxil, &signature).map_err(|_| NotTranslated::Container)?;
    Ok(TranslatedStage { container, reads })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hayt_shader::HwStage;
    use hayt_shader::emit::UserData;

    fn container_of_one_part() -> Vec<u8> {
        let part = [36u32, u32::from_le_bytes(*b"DXIL"), 8, 0, 0];
        let header = [u32::from_le_bytes(*b"DXBC"), 0, 0, 0, 0, 1, 52, 1];
        header.into_iter().chain(part).flat_map(u32::to_le_bytes).collect()
    }

    fn program(user_data: Vec<UserData>) -> HostShader {
        HostShader {
            stage: HwStage::Cs,
            dxil: container_of_one_part(),
            user_data,
            samplers: vec![],
            static_samplers: vec![],
            root_cbvs: vec![],
            root_srvs: vec![],
            root_uavs: vec![],
            root_srv_bytes: vec![],
            memory: false,
            memory_writes: false,
            view_addresses: false,
            heap: false,
            heap_writes: false,
            view_marks: false,
            host_reads: Arc::default(),
        }
    }

    fn word(index: u32, root: RootType, slot: u8, dword: u32) -> UserData {
        UserData { index, slot, root, dword }
    }

    #[test]
    fn the_layer_and_the_root_signature_have_the_same_parameters_in_the_same_order() {
        let mut given = program(vec![word(1, RootType::Constants, 2, 5), word(4, RootType::Table, 3, 0)]);
        given.root_cbvs = vec![6];
        given.root_srvs = vec![emit::VIEW_STRIDES];
        (given.memory, given.memory_writes, given.heap) = (true, true, true);
        let words = [0x2000_0000, 0, 0, 0];
        given.samplers = vec![words];
        given.static_samplers = vec![StaticSampler { filter: 0x95, ..StaticSampler::from_words(words) }];

        let stage = with_its_root_signature(&given, MemoryUseOfStages::default()).unwrap();
        let zero = WordSource::Zero;
        let block = vec![
            zero,
            WordSource::Constant { parameter: 2, word: 5 },
            zero,
            zero,
            WordSource::TablePlace { parameter: 3 },
            zero,
            zero,
            zero,
        ];
        let expected = LaidOutStage {
            parameters: vec![
                LaidOutParameter::Words(block),
                LaidOutParameter::Address(AddressSource::RootBuffer { parameter: 6, written: false }),
                LaidOutParameter::Address(AddressSource::StridesBySlot),
                LaidOutParameter::Address(AddressSource::PageTable),
                LaidOutParameter::Address(AddressSource::WrittenPages),
            ],
            fixed_samplers: vec![FixedSampler { words, compares: true }],
            takes_views_by_number: true,
            traces: false,
        };
        assert_eq!(*stage.reads.layout().unwrap(), expected);

        let container = Container::parse(&stage.container).unwrap();
        let signature = container.part(FourCC(*b"RTS0")).unwrap().data;
        let word_at = |index: usize| u32::from_le_bytes(signature[index * 4..][..4].try_into().unwrap());
        let kind_register_space = |index: usize| {
            let payload = word_at(6 + 3 * index + 2) as usize / 4;
            [word_at(6 + 3 * index), word_at(payload), word_at(payload + 1)]
        };
        assert_eq!((word_at(1), word_at(3)), (5, 1), "parameters and samplers");
        assert_eq!([0, 1, 2, 3, 4].map(kind_register_space), [[1, 0, 0], [2, 6, 1], [3, 255, 1], [3, 0, 2], [4, 0, 2]]);
    }

    #[test]
    fn a_ray_structure_is_found_by_the_view_the_program_names() {
        let names_the_second = word(0, RootType::Other(queries::USER_STRUCTURE + 1), 4, 24);
        let mut given = program(vec![names_the_second]);
        given.root_srvs = vec![queries::SLOT_STRUCTURE + 1];
        given.root_uavs = vec![queries::SLOT_INSTANCES + 1, queries::SLOT_POOL];
        let stage = with_its_root_signature(&given, MemoryUseOfStages::default()).unwrap();
        let rays = |address| LaidOutParameter::Address(AddressSource::Rays(address));
        let expected = [
            rays(RayAddress::HeaderOfTheTopLevel { parameter: 4, view: 3 }),
            rays(RayAddress::TrianglesOfTheInstances { parameter: 4, view: 3 }),
            rays(RayAddress::PoolOfTriangles),
        ];
        assert_eq!(stage.reads.layout().unwrap().parameters[1..], expected);
        given.root_srvs = vec![queries::SLOT_STRUCTURE];
        assert_eq!(with_its_root_signature(&given, MemoryUseOfStages::default()), Err(NotTranslated::RayStructure));
    }

    #[test]
    fn a_word_nobody_can_fill_is_refused_by_its_kind() {
        let given = program(vec![word(0, RootType::Other(emit::USER_DISPATCH_THREADS), 0, 1)]);
        let why = NotTranslated::Word(RootType::Other(emit::USER_DISPATCH_THREADS));
        assert_eq!(with_its_root_signature(&given, MemoryUseOfStages::default()), Err(why));
    }
}
