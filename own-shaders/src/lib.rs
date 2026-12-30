//! Programs of the game written again by hand in Metal's language.
//!
//! Each stands for one program of the console and takes exactly what the translation of that
//! program takes: the same buffers at the same places, the same group of threads. So it can take
//! the translation's place and nothing else has to know. A program is named by the first 16
//! digits of the BLAKE3 of the console's container, the name other projects know it by too.
//!
//! None is used unless `GRAPHICS_LAYER_OWN_PROGRAMS` names it: the names by commas, or `all`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Compute,
}

#[derive(Debug)]
pub struct OwnProgram {
    container: &'static str,
    stage: Stage,
    /// Metal's library with the one function [`ENTRY`].
    pub library: &'static [u8],
}

/// What the function of every own program is called.
pub const ENTRY: &str = "program";

static PROGRAMS: &[OwnProgram] = include!(concat!(env!("OUT_DIR"), "/programs.rs"));

fn is_among(asked: &str, container: &str) -> bool {
    asked.split(',').any(|name| name.trim() == container || name.trim() == "all")
}

/// Our program for the console's program whose container has these first 16 digits, if it is
/// asked for.
pub fn in_place_of(container: &str, stage: Stage) -> Option<&'static OwnProgram> {
    let asked = std::env::var("GRAPHICS_LAYER_OWN_PROGRAMS").ok()?;
    PROGRAMS.iter().find(|program| program.container == container && program.stage == stage && is_among(&asked, container))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_program_is_a_library_under_the_name_of_one_container() {
        for program in PROGRAMS {
            assert!(program.library.starts_with(b"MTLB"), "{}", program.container);
            assert_eq!(program.container.len(), 16);
            assert!(program.container.bytes().all(|digit| digit.is_ascii_hexdigit() && !digit.is_ascii_uppercase()));
        }
    }

    #[test]
    fn a_program_is_asked_for_by_its_name_or_with_all() {
        assert!(is_among("0123456789abcdef", "0123456789abcdef"));
        assert!(is_among("aa, 0123456789abcdef", "0123456789abcdef"));
        assert!(is_among("all", "0123456789abcdef"));
        assert!(!is_among("", "0123456789abcdef"));
        assert!(!is_among("0123456789abcdee", "0123456789abcdef"));
    }
}
