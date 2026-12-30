//! Compute programs made ready ahead of time: the same program as the shader translation gives,
//! with its buffers read in a way that was measured to be faster
//! (`tools/ready_made.js` makes them). They lie in the folder `GRAPHICS_LAYER_READY_MADE` names,
//! each under the digest of the very library it stands for: another translation of the same
//! program has another digest and is used as it comes.
//!
//! To make one, its original is needed: programs named in `wanted.txt` of the folder, one a
//! line, are written there as `<name>.<digest>.original`.
use graphics_layer_metal::pipeline_description::FunctionInALibrary;
use graphics_layer_metal::translated_pipeline::TranslatedProgram;
use graphics_layer_metal::fast_hash::{Map as HashMap, Set as HashSet};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const FOLDER: &str = "GRAPHICS_LAYER_READY_MADE";

#[derive(Debug, Default)]
pub(super) struct ReadyMade {
    folder: PathBuf,
    libraries: HashMap<u128, Vec<u8>>,
    wanted: HashSet<String>,
}

pub(super) fn of_this_run() -> &'static ReadyMade {
    static READY_MADE: OnceLock<ReadyMade> = OnceLock::new();
    READY_MADE.get_or_init(|| std::env::var_os(FOLDER).map(|folder| ReadyMade::in_the_folder(folder.as_ref())).unwrap_or_default())
}

/// FNV-1a of 128 bits.
fn digest(library: &[u8]) -> u128 {
    library.iter().fold(0x6c62_272e_07bb_0142_62b8_2175_6295_c58d, |digest, byte| {
        (digest ^ u128::from(*byte)).wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b)
    })
}

impl ReadyMade {
    fn in_the_folder(folder: &Path) -> Self {
        let libraries = std::fs::read_dir(folder)
            .into_iter()
            .flatten()
            .flatten()
            .filter_map(|file| {
                let path = file.path();
                let digest = path.file_name()?.to_str()?.strip_suffix(".metallib")?;
                Some((u128::from_str_radix(digest, 16).ok()?, std::fs::read(&path).ok()?))
            })
            .collect();
        let wanted = std::fs::read_to_string(folder.join("wanted.txt")).unwrap_or_default();
        Self {
            folder: folder.into(),
            libraries,
            wanted: wanted.lines().map(str::to_owned).collect(),
        }
    }

    /// The function to make the pipeline of `program` from.
    pub(super) fn function_of<'a>(&'a self, program: &'a TranslatedProgram) -> FunctionInALibrary<'a> {
        let translated = program.function.in_its_library();
        if self.libraries.is_empty() && self.wanted.is_empty() {
            return translated;
        }
        let digest = digest(translated.library);
        if self.wanted.contains(&*program.name) {
            let original = self.folder.join(format!("{}.{digest:032x}.original", program.name));
            // Only a help to whoever makes the next one: the game goes on without it.
            let _ = std::fs::write(original, translated.library);
        }
        match self.libraries.get(&digest) {
            Some(library) => FunctionInALibrary { library, ..translated },
            None => translated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::made_up::program;
    use super::*;

    #[test]
    fn a_ready_made_library_stands_for_the_very_bytes_it_was_made_from() {
        let folder = std::env::temp_dir().join(format!("seams-ready-made-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let mut clouds = program("clouds");
        clouds.function.library = b"as translated".to_vec();
        let name = format!("{:032x}", digest(b"as translated"));
        std::fs::write(folder.join(format!("{name}.metallib")), b"faster").unwrap();
        std::fs::write(folder.join("wanted.txt"), "clouds\n").unwrap();
        let ready_made = ReadyMade::in_the_folder(&folder);

        let function = ready_made.function_of(&clouds);
        assert_eq!((function.library, function.name), (&b"faster"[..], clouds.function.name.as_c_str()));
        assert_eq!(std::fs::read(folder.join(format!("clouds.{name}.original"))).unwrap(), b"as translated");
        clouds.function.library = b"translated anew".to_vec();
        assert_eq!(ready_made.function_of(&clouds).library, b"translated anew");
        assert_eq!(ReadyMade::default().function_of(&clouds).library, b"translated anew");
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_digest_is_the_one_the_maker_of_the_libraries_reckons() {
        assert_eq!(digest(b""), 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d);
        assert_eq!(digest(b"a"), 0xd228_cb69_6f1a_8caf_7891_2b70_4e4a_8964);
    }
}
