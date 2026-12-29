//! Reads the addresses of the one build that was mapped by hand (`prototypes/first-layer/sga_abi.h`).
//! Used to write the description and to check what discovery finds; never by the layer itself.
use super::{KnownBuild, KnownInterface, KnownMethod};
use crate::image::Rva;
use crate::sga::ContextKind;
use crate::sga::interface::METHODS;

const FIELD_LINE_START: &str = "inline constexpr size_t ";
const HOOK_LINE_START: &str = "{\"";

/// The text of the answer key: one file, or several named with `:` between them, one after the other.
pub fn read(paths: &str) -> std::io::Result<String> {
    let mut text = String::new();
    for path in paths.split(':').filter(|path| !path.is_empty()) {
        text.push_str(&std::fs::read_to_string(path)?);
        text.push('\n');
    }
    Ok(text)
}

fn parse_hex(text: &str) -> Option<i64> {
    i64::from_str_radix(text.trim().trim_start_matches("0x"), 16).ok()
}

/// `/* 12 */ {0x05161CF0, 0x05161CF0, ...` gives the graphics and the async method.
fn parse_slot_line(line: &str) -> Option<(Rva, Rva)> {
    let after_comment = line.trim_start().strip_prefix("/*")?.split_once("*/")?.1;
    let mut values = after_comment.trim_start().strip_prefix('{')?.split(',');
    let graphics = parse_hex(values.next()?)?;
    let asynchronous = parse_hex(values.next()?)?;
    Some((Rva::try_from(graphics).ok()?, Rva::try_from(asynchronous).ok()?))
}

/// `{"clear", 0x050A5EB0, ...` gives a direct function.
fn parse_hook_line(line: &str) -> Option<(String, Rva)> {
    let (name, rest) = line.trim_start().strip_prefix(HOOK_LINE_START)?.split_once('"')?;
    let address = parse_hex(rest.trim_start_matches(',').split(',').next()?)?;
    Some((name.to_string(), Rva::try_from(address).ok()?))
}

/// `inline constexpr size_t list = 0x127C8;` gives a field of the graphics context.
fn parse_field_line(line: &str) -> Option<(String, i64)> {
    let (name, value) = line.trim_start().strip_prefix(FIELD_LINE_START)?.split_once('=')?;
    Some((name.trim().to_string(), parse_hex(value.trim_end_matches(';'))?))
}

pub fn parse(header_text: &str) -> Result<KnownBuild, String> {
    let slots: Vec<(Rva, Rva)> = header_text.lines().filter_map(parse_slot_line).collect();
    if slots.len() != METHODS.len() {
        return Err(format!(
            "the answer key has {} methods, the interface declares {}",
            slots.len(),
            METHODS.len()
        ));
    }
    let interface_of = |kind: ContextKind| KnownInterface {
        name: kind.interface_name().to_string(),
        methods: METHODS
            .iter()
            .zip(&slots)
            .map(|(method, slot)| KnownMethod {
                name: method.name.to_string(),
                code: if kind == ContextKind::Graphics { slot.0 } else { slot.1 },
            })
            .collect(),
    };
    Ok(KnownBuild {
        interfaces: ContextKind::ALL.map(interface_of).to_vec(),
        functions: header_text.lines().filter_map(parse_hook_line).collect(),
        fields: header_text.lines().filter_map(parse_field_line).collect(),
    })
}
