//! Text reports of what discovery found, alone or against the known addresses.
use graphics_layer::authoring::KnownBuild;
use graphics_layer::discovery::{Discovery, Located};
use graphics_layer::image::Rva;
use graphics_layer::shape::FunctionShape;
use std::fmt::Write as _;

pub struct Comparison {
    pub text: String,
    pub wrong_count: usize,
}

#[derive(Default)]
struct Tally {
    right: usize,
    wrong: usize,
    not_located: usize,
}

impl Tally {
    /// Counts one answer and returns a line for it unless it is right.
    fn count<Value: PartialEq + std::fmt::LowerHex>(&mut self, name: &str, found: Option<&Located<Value>>, known: Value) -> Option<String> {
        match found {
            Some(Ok(value)) if *value == known => {
                self.right += 1;
                None
            }
            Some(Ok(value)) => {
                self.wrong += 1;
                Some(format!("  WRONG {name}: found {value:#x}, known {known:#x}\n"))
            }
            Some(Err(reason)) => {
                self.not_located += 1;
                Some(format!("  not located {name}: {reason:?}\n"))
            }
            None => {
                self.not_located += 1;
                Some(format!("  not located {name}: not in the description\n"))
            }
        }
    }

    fn summary(&self, what: &str) -> String {
        format!(
            "{what}: {} right, {} wrong, {} not located\n",
            self.right, self.wrong, self.not_located
        )
    }
}

pub fn discovery_text(discovery: &Discovery) -> String {
    let mut text = String::new();
    for interface in &discovery.interfaces {
        for method in &interface.methods {
            let _ = match &method.location {
                Ok(location) => writeln!(
                    text,
                    "{}.{} entry {:#x} code {:#x}",
                    interface.name, method.name, location.table_entry, location.code
                ),
                Err(reason) => writeln!(text, "{}.{} not located: {reason:?}", interface.name, method.name),
            };
        }
    }
    for (name, location) in &discovery.functions {
        let _ = match location {
            Ok(code) => writeln!(text, "{name} code {code:#x}"),
            Err(reason) => writeln!(text, "{name} not located: {reason:?}"),
        };
    }
    for names in &discovery.look_alikes {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let _ = writeln!(text, "one code, places known only as a set: {}", names.join(", "));
    }
    for (name, value) in &discovery.fields {
        let _ = match value {
            Ok(value) => writeln!(text, "field {name} = {value:#x}"),
            Err(reason) => writeln!(text, "field {name} not located: {reason:?}"),
        };
    }
    text
}

/// One line per instruction: its number and the operands a witness can name.
pub fn shape_text(shape: &FunctionShape) -> String {
    let mut text = String::new();
    for (instruction_index, instruction) in shape.instructions.iter().enumerate() {
        let _ = write!(text, "{instruction_index:4} at +{:#x}", instruction.rva - shape.entry);
        if let Some(displacement) = instruction.memory_displacement {
            let sign = if displacement < 0 { "-" } else { "" };
            let _ = write!(text, " displacement {sign}{:#x}", displacement.unsigned_abs());
        }
        if let Some(immediate) = instruction.immediate {
            let _ = write!(text, " immediate {immediate:#x}");
        }
        if let Some(multiple) = instruction.index_multiple {
            let _ = write!(text, " multiple {multiple}");
        }
        if let Some(data) = instruction.referenced_data {
            let _ = write!(text, " data {data:#x}");
        }
        if let Some(target) = instruction.direct_target {
            let _ = write!(text, " target {target:#x}");
        }
        text.push('\n');
    }
    text
}

/// The place a found function is held against: the known one, or for a function whose place is
/// known only as one of a set (`Discovery::look_alikes`) the place found, if the known build
/// has one of that set there.
fn place_expected(discovery: &Discovery, known: &KnownBuild, name: &str, known_place: Rva) -> Rva {
    let is_place_of = |other: &str, place: Rva| {
        known
            .functions
            .iter()
            .any(|(known_name, code)| known_name == other && *code == place)
    };
    discovery.agreed_place(name, known_place, is_place_of).unwrap_or(known_place)
}

pub fn compare(discovery: &Discovery, known: &KnownBuild) -> Comparison {
    let mut text = String::new();
    let mut wrong_count = 0;
    for known_interface in &known.interfaces {
        let mut tally = Tally::default();
        let found_interface = discovery.interface(&known_interface.name);
        for method in &known_interface.methods {
            let found = found_interface
                .and_then(|interface| interface.method(&method.name))
                .map(|location| location.clone().map(|location| location.code));
            text.extend(tally.count(&method.name, found.as_ref(), method.code));
        }
        text.push_str(&tally.summary(&format!("{} methods", known_interface.name)));
        wrong_count += tally.wrong;
    }
    let mut tally = Tally::default();
    for (name, code) in &known.functions {
        let expected = place_expected(discovery, known, name, *code);
        text.extend(tally.count(name, discovery.functions.get(name), expected));
    }
    text.push_str(&tally.summary("direct functions"));
    wrong_count += tally.wrong;
    let mut tally = Tally::default();
    for (name, value) in &known.fields {
        text.extend(tally.count(name, discovery.fields.get(name), *value));
    }
    text.push_str(&tally.summary("fields"));
    wrong_count += tally.wrong;
    let _ = writeln!(text, "total wrong: {wrong_count}");
    Comparison { text, wrong_count }
}
