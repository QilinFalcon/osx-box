//! The user's own copy of the game: whether a folder holds its program, and whether that is the
//! version all this was made for. Another version is untried, not refused.
use crate::app::machine::said;
use crate::app::state::{Mark, Row};
use std::path::Path;

pub const PROGRAM: &str = "game_scarlett_master.exe";
/// The SHA-256 of the program of version 1.0.2.1, as `launcher/scripts/check.sh` has it.
const TRIED_PROGRAM: &str = "e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993";
const TRIED_VERSION: &str = "1.0.2.1";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Game {
    /// The folder has no program of the game.
    Absent,
    Tried,
    Untried,
}

impl Game {
    /// `sha256` is of the folder's program, where it has one.
    pub fn of(sha256: Option<&str>) -> Self {
        match sha256 {
            None => Self::Absent,
            Some(TRIED_PROGRAM) => Self::Tried,
            Some(_) => Self::Untried,
        }
    }

    pub fn in_words(self) -> Row {
        let (mark, says) = match self {
            Self::Absent => (Mark::Missing, format!("There is no {PROGRAM} in this folder. Choose the folder that holds it, with the .rpf files beside it.")),
            Self::Tried => (Mark::Ok, format!("Version {TRIED_VERSION}, the one this was made for.")),
            Self::Untried => (
                Mark::Warning,
                format!("This is not version {TRIED_VERSION}, the only one that was tried. It may not start. You can go on, or choose another folder."),
            ),
        };
        Row { name: "Your game", mark, says }
    }
}

/// The first word of what `shasum` says.
fn sum_said(said: &str) -> Option<&str> {
    said.split_whitespace().next().filter(|sum| sum.len() == 64)
}

/// Reads the program whole, which takes a moment.
pub fn looked_at(folder: &Path) -> Game {
    let program = folder.join(PROGRAM);
    let sum = program.to_str().filter(|_| program.is_file()).and_then(|program| said("/usr/bin/shasum", &["-a", "256", program]));
    Game::of(sum.as_deref().and_then(sum_said))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tried_version_is_known_by_its_sum_and_another_is_untried() {
        let said = "e95020b2fa4a721db3df59fdecf75621730ac559d8835252f6c3b658d5a08993  /Games/The Game/game_scarlett_master.exe";
        assert_eq!(Game::of(sum_said(said)), Game::Tried);
        let other = said.replacen("e9", "1f", 1);
        assert_eq!(Game::of(sum_said(&other)), Game::Untried);
        assert_eq!(Game::of(sum_said("shasum: no such file")), Game::Absent);
        assert_eq!(Game::of(None), Game::Absent);
    }

    #[test]
    fn each_finding_has_its_words() {
        assert_eq!(Game::Tried.in_words().says, "Version 1.0.2.1, the one this was made for.");
        assert_eq!(Game::Untried.in_words().mark, Mark::Warning);
        assert_eq!(Game::Absent.in_words().mark, Mark::Missing);
        assert!(Game::Absent.in_words().says.starts_with("There is no game_scarlett_master.exe in this folder."));
    }

    #[test]
    fn a_folder_without_the_program_has_no_game() {
        assert_eq!(looked_at(Path::new("/var/empty")), Game::Absent);
    }
}
