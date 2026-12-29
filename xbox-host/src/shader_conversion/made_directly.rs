//! The library of Metal's the translator makes by itself, without Microsoft's intermediate
//! language and Apple's converter. It lies in the translated container as a part of its own;
//! where the translator cannot make one, the part is missing and the converter has its turn.
use hayt_shader::emit::air;
use host_native::conversion::Converted;

/// The part: its name, the byte counts of the entry's name, of what is said of the program and
/// of the library, then the three.
pub fn library_in(container: &[u8]) -> Option<Converted> {
    let part = air::extract_hair_part(container)?.strip_prefix(&air::HAIR_MAGIC)?;
    let (counts, mut rest) = part.split_at_checked(3 * size_of::<u32>())?;
    let mut next = |place: usize| {
        let count = u32::from_le_bytes(counts[4 * place..][..4].try_into().ok()?);
        let (piece, behind) = rest.split_at_checked(count as usize)?;
        rest = behind;
        Some(piece.to_vec())
    };
    let (name, said, library) = (next(0)?, next(1)?, next(2)?);
    Some(Converted { library, name: String::from_utf8(name).ok()?, fetch: vec![], reflection: as_the_converter_says_it(&said)? })
}

/// Apple's converter says what a vertex program reads inside of `state`, the translator beside it.
fn as_the_converter_says_it(said: &[u8]) -> Option<String> {
    let mut said: serde_json::Value = serde_json::from_slice(said).ok()?;
    let inputs = said.get_mut("vertex_inputs").map(serde_json::Value::take);
    let state = said.as_object_mut()?.entry("state").or_insert_with(|| serde_json::json!({}));
    if let Some(inputs) = inputs {
        state.as_object_mut()?.insert("vertex_inputs".into(), inputs);
    }
    Some(said.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_said_of_a_program_has_the_converters_form() {
        let vertex = as_the_converter_says_it(br#"{"EntryPoint":"main","vertex_inputs":[{"index":1,"name":"position0"}]}"#).unwrap();
        assert_eq!(serde_json::from_str::<serde_json::Value>(&vertex).unwrap()["state"]["vertex_inputs"][0]["index"], 1);
        assert!(as_the_converter_says_it(br#"{"EntryPoint":"main"}"#).unwrap().contains(r#""state":{}"#));
        let compute = as_the_converter_says_it(br#"{"state":{"tg_size":[8,8,1]}}"#).unwrap();
        assert!(compute.contains("[8,8,1]"));
    }

    #[test]
    fn a_container_without_the_part_has_no_library() {
        assert!(library_in(b"DXBC").is_none());
        assert!(library_in(&[0; 64]).is_none());
    }
}
