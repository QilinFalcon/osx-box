//! The trainer menu's folder in the run folder: a copy of what the user built, so that the
//! game writes nothing beside the original, and the file the menu draws into.
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

/// A page of words, then two pictures of 3840x2160 (`metal4_overlay.h`).
const PICTURE_BYTE_COUNT: u64 = 4096 + 2 * 3840 * 2160 * 4;

pub struct Trainer {
    pub folder: PathBuf,
}

impl Trainer {
    /// `built` names its newest library in the file `current`.
    pub fn copy(built: &Path, run: &Path) -> Result<Self, Box<dyn Error>> {
        let folder = run.join("trainer");
        fs::create_dir_all(&folder)?;
        let newest = fs::read_to_string(built.join("current")).map_err(|why| format!("trainer = {}: {why}", built.display()))?;
        fs::copy(built.join(newest.trim()), folder.join("menu.dll"))?;
        fs::copy(built.join("natives.bin"), folder.join("natives.bin"))?;
        let trainer = Self { folder };
        // Empty: nothing is shown until the menu draws.
        fs::File::create(trainer.picture())?.set_len(PICTURE_BYTE_COUNT)?;
        Ok(trainer)
    }

    pub fn picture(&self) -> PathBuf {
        self.folder.join("picture")
    }
}
