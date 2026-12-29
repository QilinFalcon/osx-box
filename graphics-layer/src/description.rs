//! The description of sga that discovery looks for: shapes, call edges and where field offsets
//! can be read. It holds hashes and names only: no address, no table position, no offset.
//!
//! It is a text file made by `seams describe` from a build whose addresses are known, and it is
//! the only thing that carries knowledge from that build to another one.

use crate::shape::ShapeHash;
use std::fmt::Write as _;

/// A method of an interface, in the order the interface declares them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MethodDescription {
    pub name: String,
    pub prefix_hash: ShapeHash,
    pub deep_hash: ShapeHash,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InterfaceDescription {
    pub name: String,
    pub methods: Vec<MethodDescription>,
}

/// A function that is called directly and stands in no method table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FunctionDescription {
    pub name: String,
    pub prefix_hash: ShapeHash,
    /// The function alone, without what it calls.
    pub own_hash: ShapeHash,
    pub deep_hash: ShapeHash,
}

/// "The code of `caller` calls or jumps to `callee` directly."
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallEdge {
    pub caller: CodeName,
    pub callee: String,
}

/// A piece of described code: a direct function, or a method of an interface.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CodeName {
    Function(String),
    Method { interface: String, method: String },
}

impl std::fmt::Display for CodeName {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CodeName::Function(name) => write!(formatter, "{name}"),
            CodeName::Method { interface, method } => write!(formatter, "{interface}.{method}"),
        }
    }
}

impl std::str::FromStr for CodeName {
    type Err = std::convert::Infallible;

    fn from_str(text: &str) -> Result<Self, Self::Err> {
        Ok(match text.split_once('.') {
            Some((interface, method)) => CodeName::Method {
                interface: interface.to_string(),
                method: method.to_string(),
            },
            None => CodeName::Function(text.to_string()),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WitnessOperand {
    MemoryDisplacement,
    Immediate,
    /// The data an instruction-relative operand refers to; the value read is its place in the image.
    ReferencedData,
    /// How many times an address counts its index register (`[x + 2*x]` gives three).
    IndexMultiple,
}

impl WitnessOperand {
    fn keyword(self) -> &'static str {
        match self {
            WitnessOperand::MemoryDisplacement => OPERAND_DISPLACEMENT,
            WitnessOperand::Immediate => OPERAND_IMMEDIATE,
            WitnessOperand::ReferencedData => OPERAND_REFERENCED_DATA,
            WitnessOperand::IndexMultiple => OPERAND_INDEX_MULTIPLE,
        }
    }

    fn from_keyword(keyword: &str) -> Option<Self> {
        [Self::MemoryDisplacement, Self::Immediate, Self::ReferencedData, Self::IndexMultiple]
            .into_iter()
            .find(|operand| operand.keyword() == keyword)
    }
}

/// One place in described code where the value of a field can be read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Witness {
    pub code: CodeName,
    pub instruction_index: usize,
    pub operand: WitnessOperand,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldDescription {
    pub name: String,
    pub witnesses: Vec<Witness>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Description {
    pub interfaces: Vec<InterfaceDescription>,
    pub functions: Vec<FunctionDescription>,
    pub call_edges: Vec<CallEdge>,
    pub fields: Vec<FieldDescription>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DescriptionError {
    pub line_number: usize,
    pub problem: &'static str,
}

impl std::fmt::Display for DescriptionError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "description line {}: {}", self.line_number, self.problem)
    }
}

impl std::error::Error for DescriptionError {}

const KEYWORD_INTERFACE: &str = "interface";
const KEYWORD_METHOD: &str = "method";
const KEYWORD_FUNCTION: &str = "function";
const KEYWORD_CALLS: &str = "calls";
const KEYWORD_FIELD: &str = "field";
const OPERAND_DISPLACEMENT: &str = "displacement";
const OPERAND_IMMEDIATE: &str = "immediate";
const OPERAND_REFERENCED_DATA: &str = "data";
const OPERAND_INDEX_MULTIPLE: &str = "multiple";
const COMMENT_MARK: char = '#';

fn parse_hash(word: Option<&str>) -> Result<ShapeHash, &'static str> {
    word.ok_or("a hash is missing")?.parse().map_err(|_| "not a hash")
}

fn parse_witness(code: &str, index: Option<&str>, operand: Option<&str>) -> Result<Witness, &'static str> {
    let instruction_index = index
        .ok_or("an instruction index is missing")?
        .parse()
        .map_err(|_| "not an instruction index")?;
    let operand = operand
        .and_then(WitnessOperand::from_keyword)
        .ok_or("the operand must be displacement, immediate or data")?;
    let Ok(code) = code.parse::<CodeName>();
    Ok(Witness {
        code,
        instruction_index,
        operand,
    })
}

impl Description {
    fn parse_line(&mut self, line: &str) -> Result<(), &'static str> {
        let mut words = line.split_whitespace();
        let Some(keyword) = words.next() else {
            return Ok(());
        };
        let mut name = || words.next().map(str::to_string).ok_or("a name is missing");
        match keyword {
            KEYWORD_INTERFACE => self.interfaces.push(InterfaceDescription {
                name: name()?,
                methods: Vec::new(),
            }),
            KEYWORD_METHOD => {
                let method = MethodDescription {
                    name: name()?,
                    prefix_hash: parse_hash(words.next())?,
                    deep_hash: parse_hash(words.next())?,
                };
                self.interfaces
                    .last_mut()
                    .ok_or("a method before any interface")?
                    .methods
                    .push(method);
            }
            KEYWORD_FUNCTION => {
                let function = FunctionDescription {
                    name: name()?,
                    prefix_hash: parse_hash(words.next())?,
                    own_hash: parse_hash(words.next())?,
                    deep_hash: parse_hash(words.next())?,
                };
                self.functions.push(function);
            }
            KEYWORD_CALLS => {
                let Ok(caller) = name()?.parse::<CodeName>();
                self.call_edges.push(CallEdge { caller, callee: name()? });
            }
            KEYWORD_FIELD => {
                let mut field = FieldDescription {
                    name: name()?,
                    witnesses: Vec::new(),
                };
                while let Some(code) = words.next() {
                    field.witnesses.push(parse_witness(code, words.next(), words.next())?);
                }
                self.fields.push(field);
            }
            _ => return Err("unknown keyword"),
        }
        Ok(())
    }

    pub fn parse(text: &str) -> Result<Self, DescriptionError> {
        let mut description = Description::default();
        for (index, line) in text.lines().enumerate() {
            let content = line.split(COMMENT_MARK).next().unwrap_or_default();
            description.parse_line(content).map_err(|problem| DescriptionError {
                line_number: index + 1,
                problem,
            })?;
        }
        Ok(description)
    }

    pub fn to_text(&self) -> String {
        let mut text = String::new();
        for interface in &self.interfaces {
            let _ = writeln!(text, "{KEYWORD_INTERFACE} {}", interface.name);
            for method in &interface.methods {
                let _ = writeln!(text, "{KEYWORD_METHOD} {} {} {}", method.name, method.prefix_hash, method.deep_hash);
            }
        }
        for function in &self.functions {
            let _ = writeln!(
                text,
                "{KEYWORD_FUNCTION} {} {} {} {}",
                function.name, function.prefix_hash, function.own_hash, function.deep_hash
            );
        }
        for edge in &self.call_edges {
            let _ = writeln!(text, "{KEYWORD_CALLS} {} {}", edge.caller, edge.callee);
        }
        for field in &self.fields {
            let _ = write!(text, "{KEYWORD_FIELD} {}", field.name);
            for witness in &field.witnesses {
                let _ = write!(
                    text,
                    " {} {} {}",
                    witness.code,
                    witness.instruction_index,
                    witness.operand.keyword()
                );
            }
            text.push('\n');
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Description {
        Description {
            interfaces: vec![InterfaceDescription {
                name: "graphics".into(),
                methods: vec![MethodDescription {
                    name: "dispatch".into(),
                    prefix_hash: ShapeHash(7),
                    deep_hash: ShapeHash(0x1234),
                }],
            }],
            functions: vec![FunctionDescription {
                name: "clear".into(),
                prefix_hash: ShapeHash(1),
                own_hash: ShapeHash(2),
                deep_hash: ShapeHash(u64::MAX),
            }],
            call_edges: vec![CallEdge {
                caller: "graphics.dispatch".parse().unwrap(),
                callee: "clear".into(),
            }],
            fields: vec![FieldDescription {
                name: "barrier_block".into(),
                witnesses: vec![
                    Witness {
                        code: CodeName::Function("clear".into()),
                        instruction_index: 3,
                        operand: WitnessOperand::Immediate,
                    },
                    Witness {
                        code: CodeName::Method {
                            interface: "graphics".into(),
                            method: "dispatch".into(),
                        },
                        instruction_index: 0,
                        operand: WitnessOperand::MemoryDisplacement,
                    },
                ],
            }],
        }
    }

    #[test]
    fn text_written_is_read_back_unchanged() {
        let description = sample();
        assert_eq!(Description::parse(&description.to_text()), Ok(description));
    }

    #[test]
    fn comments_and_empty_lines_are_skipped() {
        let text = format!("# made by a tool\n\n{}", sample().to_text());
        assert_eq!(Description::parse(&text), Ok(sample()));
    }

    #[test]
    fn a_bad_line_is_reported_with_its_number() {
        assert_eq!(
            Description::parse("interface graphics\nmethod dispatch 12 nothex"),
            Err(DescriptionError {
                line_number: 2,
                problem: "not a hash"
            })
        );
        assert_eq!(
            Description::parse("method dispatch 12 34"),
            Err(DescriptionError {
                line_number: 1,
                problem: "a method before any interface"
            })
        );
        assert_eq!(
            Description::parse("table x"),
            Err(DescriptionError {
                line_number: 1,
                problem: "unknown keyword"
            })
        );
    }
}
