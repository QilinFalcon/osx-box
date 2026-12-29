//! Writes a description from an image whose addresses are known. This is the only place where
//! known addresses are used, and they do not enter the description: only shapes, call edges and
//! witness positions do.

pub mod answer_key;
pub mod structure;

use crate::description::{
    CallEdge, CodeName, Description, FieldDescription, FunctionDescription, InterfaceDescription, MethodDescription, Witness,
    WitnessOperand,
};
use crate::image::{Image, Rva};
use crate::shape::{FunctionShape, ShapeHash, ShapeReader};
use structure::{ReachedFunction, Structure, WitnessedField};

/// A field offset below this also occurs by chance in code that has nothing to do with the
/// field, so no witness is picked for it automatically.
const LEAST_SELF_EVIDENT_FIELD_VALUE: i64 = 0x1000;
/// How many pieces of code are named as witnesses of one field.
const WITNESS_COUNT_PER_FIELD: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownMethod {
    pub name: String,
    pub code: Rva,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownInterface {
    pub name: String,
    /// In the order of the table.
    pub methods: Vec<KnownMethod>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct KnownBuild {
    pub interfaces: Vec<KnownInterface>,
    pub functions: Vec<(String, Rva)>,
    pub fields: Vec<(String, i64)>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum AuthoringError {
    /// No code could be read at a known address.
    NoCodeAt { name: String, code: Rva },
    /// A function said to be reached from other code: that code is not known, or has too few outside targets.
    NotReached { name: String },
}

impl std::fmt::Display for AuthoringError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            AuthoringError::NoCodeAt { name, code } => write!(formatter, "no code for {name} at {code:#x}"),
            AuthoringError::NotReached { name } => write!(formatter, "{name} is not reached the way the structure says"),
        }
    }
}

impl std::error::Error for AuthoringError {}

struct KnownCode {
    name: CodeName,
    code: Rva,
}

fn all_known_code(known: &KnownBuild) -> Vec<KnownCode> {
    let functions = known.functions.iter().map(|(name, code)| KnownCode {
        name: CodeName::Function(name.clone()),
        code: *code,
    });
    let methods = known.interfaces.iter().flat_map(|interface| {
        let method_name = |method: &KnownMethod| CodeName::Method {
            interface: interface.name.clone(),
            method: method.name.clone(),
        };
        interface.methods.iter().map(move |method| KnownCode {
            name: method_name(method),
            code: method.code,
        })
    });
    functions.chain(methods).collect()
}

fn witness_in(shape: &FunctionShape, code: &CodeName, value: i64) -> Option<Witness> {
    shape.instructions.iter().enumerate().find_map(|(instruction_index, instruction)| {
        let operand = if instruction.memory_displacement == Some(value) {
            WitnessOperand::MemoryDisplacement
        } else if instruction.immediate == Some(value) {
            WitnessOperand::Immediate
        } else {
            return None;
        };
        Some(Witness {
            code: code.clone(),
            instruction_index,
            operand,
        })
    })
}

fn describe_field(shapes: &mut ShapeReader<'_, '_>, known_code: &[KnownCode], name: &str, value: i64) -> FieldDescription {
    let mut witnesses = Vec::new();
    let mut witness_code: Vec<Rva> = Vec::new();
    if value >= LEAST_SELF_EVIDENT_FIELD_VALUE {
        for known in known_code {
            if witnesses.len() == WITNESS_COUNT_PER_FIELD {
                break;
            }
            if witness_code.contains(&known.code) {
                continue;
            }
            if let Some(witness) = shapes.shape(known.code).and_then(|shape| witness_in(&shape, &known.name, value)) {
                witnesses.push(witness);
                witness_code.push(known.code);
            }
        }
    }
    FieldDescription {
        name: name.to_string(),
        witnesses,
    }
}

struct Hashes {
    prefix: ShapeHash,
    own: ShapeHash,
    deep: ShapeHash,
}

fn hashes_of(shapes: &mut ShapeReader<'_, '_>, name: &str, code: Rva) -> Result<Hashes, AuthoringError> {
    let no_code = || AuthoringError::NoCodeAt {
        name: name.to_string(),
        code,
    };
    let shape = shapes.shape(code).ok_or_else(no_code)?;
    let deep = shapes.deep_hash(code).ok_or_else(no_code)?;
    Ok(Hashes {
        prefix: shape.prefix_hash(),
        own: shape.own_hash(),
        deep,
    })
}

impl KnownBuild {
    pub fn code_of(&self, name: &CodeName) -> Option<Rva> {
        match name {
            CodeName::Function(function) => self
                .functions
                .iter()
                .find(|(known_name, _)| known_name == function)
                .map(|(_, code)| *code),
            CodeName::Method { interface, method } => self
                .interfaces
                .iter()
                .find(|known_interface| &known_interface.name == interface)?
                .methods
                .iter()
                .find(|known_method| &known_method.name == method)
                .map(|known_method| known_method.code),
        }
    }
}

fn reached_code(shapes: &mut ShapeReader<'_, '_>, known: &KnownBuild, reached: &ReachedFunction) -> Option<Rva> {
    let shape = shapes.shape(known.code_of(&reached.from)?)?;
    shape.outside_targets().nth(reached.outside_target_index)
}

/// The known build with the functions added that the structure reaches from known code.
pub fn with_reached_functions(image: &Image<'_>, known: &KnownBuild, structure: &Structure) -> Result<KnownBuild, AuthoringError> {
    let mut shapes = ShapeReader::new(image);
    let mut known = known.clone();
    for reached in structure.reached_functions() {
        let code = reached_code(&mut shapes, &known, &reached).ok_or_else(|| AuthoringError::NotReached {
            name: reached.name.clone(),
        })?;
        known.functions.push((reached.name, code));
    }
    Ok(known)
}

/// One field per name, with all its witnesses.
fn witnessed_fields(witnessed: Vec<WitnessedField>) -> Vec<FieldDescription> {
    let mut fields: Vec<FieldDescription> = Vec::new();
    for entry in witnessed {
        let witness = Witness {
            code: entry.code,
            instruction_index: entry.instruction_index,
            operand: entry.operand,
        };
        match fields.iter_mut().find(|field| field.name == entry.name) {
            Some(field) => field.witnesses.push(witness),
            None => fields.push(FieldDescription {
                name: entry.name,
                witnesses: vec![witness],
            }),
        }
    }
    fields
}

/// Describes the known build together with what the structure adds to it.
pub fn describe(image: &Image<'_>, known: &KnownBuild, structure: &Structure) -> Result<Description, AuthoringError> {
    let known = &with_reached_functions(image, known, structure)?;
    let mut shapes = ShapeReader::new(image);
    let mut description = Description::default();
    for interface in &known.interfaces {
        let mut methods = Vec::new();
        for method in &interface.methods {
            let hashes = hashes_of(&mut shapes, &method.name, method.code)?;
            methods.push(MethodDescription {
                name: method.name.clone(),
                prefix_hash: hashes.prefix,
                deep_hash: hashes.deep,
            });
        }
        description.interfaces.push(InterfaceDescription {
            name: interface.name.clone(),
            methods,
        });
    }
    for (name, code) in &known.functions {
        let hashes = hashes_of(&mut shapes, name, *code)?;
        description.functions.push(FunctionDescription {
            name: name.clone(),
            prefix_hash: hashes.prefix,
            own_hash: hashes.own,
            deep_hash: hashes.deep,
        });
    }
    let known_code = all_known_code(known);
    for caller in &known_code {
        let targets: Vec<Rva> = shapes
            .shape(caller.code)
            .map(|shape| shape.outside_targets().collect())
            .unwrap_or_default();
        for (callee, callee_code) in &known.functions {
            let edge = CallEdge {
                caller: caller.name.clone(),
                callee: callee.clone(),
            };
            if targets.contains(callee_code) && !description.call_edges.contains(&edge) {
                description.call_edges.push(edge);
            }
        }
    }
    let witnesses_any_field = |code: &KnownCode| match &code.name {
        CodeName::Function(name) => !structure.witnesses_of_their_own_fields_only.contains(&name.as_str()),
        CodeName::Method { .. } => true,
    };
    let witnessing_code: Vec<KnownCode> = known_code.into_iter().filter(witnesses_any_field).collect();
    for (name, value) in &known.fields {
        description.fields.push(describe_field(&mut shapes, &witnessing_code, name, *value));
    }
    description.fields.extend(witnessed_fields(structure.witnessed_fields()));
    Ok(description)
}
