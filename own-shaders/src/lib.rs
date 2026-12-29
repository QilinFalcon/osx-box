//! Programs of the game written again by hand in Metal's language.
//!
//! Each stands for one program of the console and takes exactly what the translation of that
//! program takes: the same buffers at the same places, the same inputs and outputs. So it can
//! take the translation's place and nothing else has to know. A program is named by the first
//! 16 digits of the BLAKE3 of the console's container, the name other projects know it by too.
//!
//! `check/` holds, for each, a small program that draws or runs both over made-up views and
//! says where the results differ and what each costs.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Pixel,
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

/// Our program for the console's program whose container has these first 16 digits.
pub fn in_place_of(container: &str, stage: Stage) -> Option<&'static OwnProgram> {
    PROGRAMS.iter().find(|program| program.container == container && program.stage == stage)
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
            assert!(std::ptr::eq(in_place_of(program.container, program.stage).unwrap(), program));
        }
        assert!(in_place_of("0000000000000000", Stage::Pixel).is_none());
    }
}
